// SPDX-License-Identifier: GPL-3.0-or-later
//! Work in progress: bounded planar duplex processing for a future native filter.
//!
//! This module is deliberately not connected to the driver selector. No PipeWire
//! filter or server connection is created by this module yet.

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
