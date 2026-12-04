// SPDX-License-Identifier: GPL-3.0-or-later
//! Experimental native duplex filter and bounded planar processing.
//!
//! This module is deliberately not connected to the driver selector. The native
//! entry point still requires private routing and callback safety validation.

use std::sync::Arc;

use crate::{
    AudioGraph, Controller, RenderEngine, StereoFrame, create_engine, driver::StartupTiming,
    monitor::RecordingMonitor,
};

/// Maximum quantum accepted by the provisional duplex adapter.
pub const MAX_DUPLEX_FRAMES: usize = 2048;

/// Owns the preallocated adaptation buffer and the render state on the audio thread.
pub struct DuplexProcessor {
    render: RenderEngine,
    interleaved: Box<[f32; MAX_DUPLEX_FRAMES * 2]>,
    capture: Arc<RecordingMonitor>,
    timing: Arc<StartupTiming>,
    first_callback: bool,
}

impl DuplexProcessor {
    /// Construction and allocation belong on the control thread.
    pub fn new(
        graph: AudioGraph,
        opened_ns: u64,
    ) -> (Self, Controller, Arc<RecordingMonitor>, Arc<StartupTiming>) {
        let (controller, render) = create_engine(graph);
        let capture = Arc::new(RecordingMonitor::new());
        let timing = Arc::new(StartupTiming::new(opened_ns));
        (
            Self {
                render,
                interleaved: Box::new([0.0; MAX_DUPLEX_FRAMES * 2]),
                capture: Arc::clone(&capture),
                timing: Arc::clone(&timing),
                first_callback: true,
            },
            controller,
            capture,
            timing,
        )
    }

    /// Processes a single synchronized quantum. Invalid or missing buffers are
    /// silenced in full and are never passed to the renderer or capture ring.
    /// The caller is responsible for validating the negotiated sample rate.
    pub fn process(
        &mut self,
        frames: usize,
        input: [Option<&[f32]>; 2],
        output: [Option<&mut [f32]>; 2],
        now_ns: u64,
    ) -> bool {
        self.timing.on_callback(&mut self.first_callback, now_ns);
        let [mut left_out, mut right_out] = output;
        if let Some(out) = left_out.as_deref_mut() {
            out.fill(0.0);
        }
        if let Some(out) = right_out.as_deref_mut() {
            out.fill(0.0);
        }
        let (Some(left_out), Some(right_out)) = (left_out, right_out) else {
            return false;
        };
        let [Some(left_in), Some(right_in)] = input else {
            return false;
        };
        if frames == 0
            || frames > MAX_DUPLEX_FRAMES
            || [
                left_in.len(),
                right_in.len(),
                left_out.len(),
                right_out.len(),
            ]
            .iter()
            .any(|&len| len != frames)
        {
            return false;
        }
        for (&left, &right) in left_in.iter().zip(right_in) {
            self.capture.write(StereoFrame { left, right });
        }
        let interleaved = &mut self.interleaved[..frames * 2];
        self.render.process_interleaved_at(interleaved, 2, now_ns);
        for ((left, right), frame) in left_out
            .iter_mut()
            .zip(right_out)
            .zip(interleaved.chunks_exact(2))
        {
            *left = frame[0];
            *right = frame[1];
        }
        true
    }
}

// The native binding below is an experimental control-thread entry point. It is
// deliberately not registered with the application's device selector.
mod native {
    use super::*;
    use pipewire::{core::CoreRc, properties::properties, spa, sys};
    use std::{
        cell::UnsafeCell,
        ffi::c_void,
        ptr,
        sync::atomic::{AtomicU64, Ordering},
    };

    struct CallbackData {
        realtime: UnsafeCell<NativeBufferProcessor>,
        ports: [*mut c_void; 4],
        rate: u32,
        quantum: AtomicU64,
        bad_rate: AtomicU64,
    }

    /// Preallocated processing used by the PipeWire callback.
    #[doc(hidden)]
    pub struct NativeBufferProcessor {
        processor: DuplexProcessor,
        input: Box<[[f32; MAX_DUPLEX_FRAMES]; 2]>,
        output: Box<[[f32; MAX_DUPLEX_FRAMES]; 2]>,
    }

    impl NativeBufferProcessor {
        #[doc(hidden)]
        pub fn new(
            graph: AudioGraph,
            opened_ns: u64,
        ) -> (Self, Controller, Arc<RecordingMonitor>, Arc<StartupTiming>) {
            let (processor, controller, capture, timing) = DuplexProcessor::new(graph, opened_ns);
            (
                Self {
                    processor,
                    input: Box::new([[0.0; MAX_DUPLEX_FRAMES]; 2]),
                    output: Box::new([[0.0; MAX_DUPLEX_FRAMES]; 2]),
                },
                controller,
                capture,
                timing,
            )
        }

        /// Process server-owned planar buffers without creating references to them.
        ///
        /// # Safety
        /// Every non-null buffer must be valid for `size` aligned f32 samples;
        /// output buffers must be writable and server memory may alias other ports.
        /// No other thread may access this processor during the call.
        #[doc(hidden)]
        pub unsafe fn process_buffers(
            &mut self,
            buffers: [*mut f32; 4],
            size: usize,
            rate_ok: bool,
            now: u64,
        ) {
            self.processor
                .timing
                .on_callback(&mut self.processor.first_callback, now);
            let byte_count = size.checked_mul(std::mem::size_of::<f32>());
            let output_ranges_disjoint = byte_count
                .and_then(|len| {
                    let a = buffers[2] as usize;
                    let b = buffers[3] as usize;
                    Some(a.checked_add(len)? <= b || b.checked_add(len)? <= a)
                })
                .unwrap_or(false);
            let usable = rate_ok
                && size <= MAX_DUPLEX_FRAMES
                && buffers.iter().all(|p| !p.is_null())
                && output_ranges_disjoint;
            if usable {
                for (channel, &source) in buffers[..2].iter().enumerate() {
                    // SAFETY: a non-null DSP buffer contains the requested samples.
                    // Scratch storage is disjoint from all server-owned buffers.
                    unsafe {
                        ptr::copy_nonoverlapping(source, self.input[channel].as_mut_ptr(), size)
                    };
                }
                let [left_in, right_in] = &*self.input;
                let [left_out, right_out] = &mut *self.output;
                self.processor.process(
                    size,
                    [Some(&left_in[..size]), Some(&right_in[..size])],
                    [Some(&mut left_out[..size]), Some(&mut right_out[..size])],
                    now,
                );
            }
            for (channel, &dest) in buffers[2..].iter().enumerate() {
                if !dest.is_null() {
                    // SAFETY: PipeWire supplied space for `frames` samples. Copying
                    // sequentially from separate scratch avoids Rust references to
                    // server buffers which might overlap either inputs or outputs.
                    unsafe {
                        if usable {
                            ptr::copy_nonoverlapping(self.output[channel].as_ptr(), dest, size);
                        } else {
                            ptr::write_bytes(dest, 0, size);
                        }
                    }
                }
            }
        }
    }

    unsafe extern "C" fn process(data: *mut c_void, position: *mut spa::sys::spa_io_position) {
        if data.is_null() || position.is_null() {
            return;
        }
        // SAFETY: PipeWire serializes process calls for this filter; its owner
        // retains the boxed userdata until after the filter is destroyed.
        let state = unsafe { &*data.cast::<CallbackData>() };
        // SAFETY: PipeWire serializes this filter's processing callbacks; no
        // control-thread code accesses the contents of this UnsafeCell.
        let rt = unsafe { &mut *state.realtime.get() };
        // SAFETY: PipeWire provides a valid clock snapshot for this callback.
        let clock = unsafe { &(*position).clock };
        let now = crate::health::monotonic_ns();
        rt.processor
            .timing
            .on_callback(&mut rt.processor.first_callback, now);
        state.quantum.store(clock.duration, Ordering::Relaxed);
        let Ok(frames) = u32::try_from(clock.duration) else {
            return;
        };
        if frames == 0 {
            return;
        }
        let mut buffers = [ptr::null_mut::<f32>(); 4];
        for (port, buffer) in state.ports.iter().zip(&mut buffers) {
            // SAFETY: all ports belong to the live filter, and PipeWire permits
            // this RT-safe call while its process event is running.
            *buffer = unsafe { sys::pw_filter_get_dsp_buffer(*port, frames).cast() };
        }
        let size = frames as usize;
        let rate_ok = u64::from(clock.rate.num) * u64::from(state.rate)
            == u64::from(clock.rate.denom)
            && clock.rate.num != 0;
        if !rate_ok {
            state.bad_rate.store(1, Ordering::Relaxed);
        }
        // SAFETY: PipeWire supplied each non-null buffer for this cycle. The
        // RT state is exclusively owned by this callback.
        unsafe { rt.process_buffers(buffers, size, rate_ok, now) };
    }

    static EVENTS: sys::pw_filter_events = sys::pw_filter_events {
        version: sys::PW_VERSION_FILTER_EVENTS,
        destroy: None,
        state_changed: None,
        io_changed: None,
        param_changed: None,
        add_buffer: None,
        remove_buffer: None,
        process: Some(process),
        drained: None,
        command: None,
    };

    struct RawFilter(*mut sys::pw_filter);
    impl Drop for RawFilter {
        fn drop(&mut self) {
            // SAFETY: this wrapper owns the live filter. All userdata and the
            // listener remain alive until its destructor has returned.
            unsafe { sys::pw_filter_destroy(self.0) }
        }
    }

    /// Experimental filter, kept on the PipeWire control-loop thread.
    /// Callers must iterate the owning loop and impose their own deadlines.
    pub struct NativeDuplex {
        filter: RawFilter,
        data: Box<CallbackData>,
        _listener: Box<spa::sys::spa_hook>,
        _core: CoreRc,
    }

    impl NativeDuplex {
        /// The supplied core must be connected to the explicitly selected remote.
        pub fn open(
            core: CoreRc,
            graph: AudioGraph,
            frames: u32,
            fixed: bool,
        ) -> Result<(Self, Controller, Arc<RecordingMonitor>, Arc<StartupTiming>), String> {
            let rate = graph.sample_rate();
            if frames == 0 || frames as usize > MAX_DUPLEX_FRAMES || rate == 0 {
                return Err("invalid requested rate or quantum".into());
            }
            let (processor, controller, capture, timing) =
                NativeBufferProcessor::new(graph, crate::health::monotonic_ns());
            let mut data = Box::new(CallbackData {
                realtime: UnsafeCell::new(processor),
                ports: [ptr::null_mut(); 4],
                rate,
                quantum: AtomicU64::new(0),
                bad_rate: AtomicU64::new(0),
            });
            let latency = format!("{frames}/{rate}");
            let mut props = properties! { "node.name" => "Rusty", "media.role" => "Production", "node.latency" => latency.as_str(), "node.always-process" => "true" };
            if fixed {
                let requested = frames.to_string();
                props.insert("node.lock-quantum", "true");
                props.insert("node.force-quantum", requested.as_str());
            }
            // SAFETY: the core is live, and ownership of props passes to PipeWire.
            let filter = unsafe {
                sys::pw_filter_new(core.as_raw_ptr(), c"Rusty".as_ptr(), props.into_raw())
            };
            if filter.is_null() {
                return Err("filter creation failed".into());
            }
            let filter = RawFilter(filter);
            for (index, (direction, name)) in [
                (sys::PW_DIRECTION_INPUT, "in_1"),
                (sys::PW_DIRECTION_INPUT, "in_2"),
                (sys::PW_DIRECTION_OUTPUT, "out_FL"),
                (sys::PW_DIRECTION_OUTPUT, "out_FR"),
            ]
            .into_iter()
            .enumerate()
            {
                let props =
                    properties! { "format.dsp" => "32 bit float mono audio", "port.name" => name };
                // SAFETY: filter is live and inactive; properties transfer to PipeWire.
                let port = unsafe {
                    sys::pw_filter_add_port(
                        filter.0,
                        direction,
                        sys::pw_filter_port_flags_PW_FILTER_PORT_FLAG_MAP_BUFFERS,
                        16,
                        props.into_raw(),
                        ptr::null_mut(),
                        0,
                    )
                };
                if port.is_null() {
                    return Err(format!("port creation failed: {name}"));
                }
                data.ports[index] = port;
            }
            // SAFETY: the C hook is plain storage initialized by add_listener.
            let mut listener: Box<spa::sys::spa_hook> = Box::new(unsafe { std::mem::zeroed() });
            // SAFETY: the boxed hook and userdata have stable addresses and
            // outlive the filter, as does the static event table.
            unsafe {
                sys::pw_filter_add_listener(
                    filter.0,
                    &mut *listener,
                    &EVENTS,
                    ptr::from_mut(&mut *data).cast(),
                )
            };
            let native = Self {
                filter,
                data,
                _listener: listener,
                _core: core,
            };
            // SAFETY: filter, ports and callback userdata are fully initialized.
            let result = unsafe {
                sys::pw_filter_connect(
                    native.filter.0,
                    sys::pw_filter_flags_PW_FILTER_FLAG_RT_PROCESS,
                    ptr::null_mut(),
                    0,
                )
            };
            if result < 0 {
                return Err(format!("filter connect failed: {result}"));
            }
            Ok((native, controller, capture, timing))
        }
        /// Last callback quantum, or zero while waiting.
        pub fn quantum(&self) -> u64 {
            self.data.quantum.load(Ordering::Relaxed)
        }
        /// A mismatched graph clock was observed and output was silenced.
        pub fn incompatible_rate(&self) -> bool {
            self.data.bad_rate.load(Ordering::Relaxed) != 0
        }
        /// Current PipeWire filter state, queried on the owning control thread.
        pub fn state(&self) -> i32 {
            // SAFETY: the live filter is queried only on its owning loop thread.
            unsafe { sys::pw_filter_get_state(self.filter.0, ptr::null_mut()) }
        }
        /// PipeWire node ID, or its invalid sentinel while pending.
        pub fn node_id(&self) -> u32 {
            // SAFETY: the filter is live on its owning loop thread.
            unsafe { sys::pw_filter_get_node_id(self.filter.0) }
        }
    }
}

pub use native::{NativeBufferProcessor, NativeDuplex};
