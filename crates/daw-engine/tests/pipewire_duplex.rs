// SPDX-License-Identifier: GPL-3.0-or-later
//! Private-server lifecycle probe; it does not yet verify duplex routing.
#![cfg(feature = "native-pipewire")]

use daw_engine::{EngineCommand, GraphBuilder, NodeSpec, Source, driver_pipewire::NativeDuplex};
use pipewire::{context::ContextRc, main_loop::MainLoopRc, properties::properties};
use std::{
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Daemon(Child, std::path::PathBuf);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

fn open_once(remote: &str) -> Result<(u64, Duration), String> {
    let event_loop = MainLoopRc::new(None).map_err(|e| e.to_string())?;
    let context = ContextRc::new(&event_loop, None).map_err(|e| e.to_string())?;
    let core = context
        .connect_rc(Some(properties! { "remote.name" => remote }))
        .map_err(|e| e.to_string())?;
    let mut builder = GraphBuilder::new(48_000);
    builder.add_node(NodeSpec::master(1));
    let graph = builder.build().map_err(|e| format!("{e:?}"))?;
    let (filter, _controller, _capture, timing) = NativeDuplex::open(core, graph, 128, false)?;
    let stop = event_loop.clone();
    let timer = event_loop.loop_().add_timer(move |_| stop.quit());
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        timer
            .update_timer(Some(Duration::from_millis(5)), None)
            .into_result()
            .map_err(|e| e.to_string())?;
        event_loop.run();
        if filter.incompatible_rate() {
            return Err("incompatible graph rate".into());
        }
        if let Some(first) = timing.elapsed() {
            return Ok((filter.quantum(), first));
        }
    }
    Err("no callback before deadline".into())
}

#[test]
#[ignore = "starts a private PipeWire server; routing signal checks remain to be implemented"]
fn private_filter_lifecycle() {
    pipewire::init();
    let path = std::env::temp_dir().join(format!("rusty-25b-{}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let config = path.join("pipewire.conf");
    std::fs::write(&config, r#"
context.properties = { core.daemon = true core.name = rusty-private-pipewire support.dbus = false default.clock.rate = 48000 default.clock.quantum = 128 }
context.spa-libs = { support.* = support/libspa-support }
context.modules = [ { name = libpipewire-module-protocol-native } { name = libpipewire-module-access } { name = libpipewire-module-spa-node-factory } { name = libpipewire-module-client-node } { name = libpipewire-module-link-factory } ]
context.objects = [ { factory = spa-node-factory args = { factory.name = support.node.driver node.name = Dummy-Driver node.group = pipewire.dummy priority.driver = 200000 } } ]
"#).unwrap();
    let child = Command::new("pipewire")
        .arg("-c")
        .arg(&config)
        .env("XDG_RUNTIME_DIR", &path)
        .env("PIPEWIRE_RUNTIME_DIR", &path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _daemon = Daemon(child, path.clone());
    let socket = path.join("rusty-private-pipewire");
    let deadline = Instant::now() + Duration::from_secs(3);
    while !socket.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(socket.exists(), "private PipeWire socket did not appear");
    let remote = socket.to_str().unwrap();
    assert!(open_once(path.join("missing").to_str().unwrap()).is_err());
    let warmup = open_once(remote).expect("warm-up filter");
    {
        let event_loop = MainLoopRc::new(None).unwrap();
        let context = ContextRc::new(&event_loop, None).unwrap();
        let core = context
            .connect_rc(Some(properties! { "remote.name" => remote }))
            .unwrap();
        let source = SignalFilter::new(&core, true);
        let sink = SignalFilter::new(&core, false);
        let mut builder = GraphBuilder::new(48_000);
        builder
            .add_node(NodeSpec::audio(
                1,
                Source::Tone {
                    frequency_hz: 440.0,
                    phase: 0.0,
                },
            ))
            .add_node(NodeSpec::master(2));
        builder.route(1, 2, 1.0);
        let (filter, mut controller, capture, _) =
            NativeDuplex::open(core, builder.build().unwrap(), 128, false).unwrap();
        controller.immediate(EngineCommand::Play).unwrap();
        let stop = event_loop.clone();
        let timer = event_loop.loop_().add_timer(move |_| stop.quit());
        let tick = || {
            timer
                .update_timer(Some(Duration::from_millis(5)), None)
                .into_result()
                .unwrap();
            event_loop.run();
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        while filter.node_id() == u32::MAX && Instant::now() < deadline {
            tick();
        }
        assert_ne!(
            filter.node_id(),
            u32::MAX,
            "filter node registration deadline"
        );
        for (from, to) in [
            ("Rusty-test-source:one", "Rusty:in_1"),
            ("Rusty-test-source:two", "Rusty:in_2"),
            ("Rusty:out_FL", "Rusty-test-sink:one"),
            ("Rusty:out_FR", "Rusty-test-sink:two"),
        ] {
            let mut link = Command::new("pw-link")
                .arg(from)
                .arg(to)
                .env("PIPEWIRE_REMOTE", remote)
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(2);
            while link.try_wait().unwrap().is_none() && Instant::now() < deadline {
                tick();
            }
            if link.try_wait().unwrap().is_none() {
                let _ = link.kill();
                panic!("link deadline: {from} -> {to}");
            }
            let output = link.wait_with_output().unwrap();
            assert!(
                output.status.success(),
                "link {from} -> {to}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while (capture.next_index() < 128
            || sink
                .data
                .good_blocks
                .load(std::sync::atomic::Ordering::Relaxed)
                < 3)
            && Instant::now() < deadline
        {
            tick();
        }
        let mut cursor = 0;
        let frame = capture.take(&mut cursor);
        assert_eq!((frame.left, frame.right), (0.125, -0.375));
        let blocks = sink
            .data
            .good_blocks
            .load(std::sync::atomic::Ordering::Relaxed);
        assert!(blocks >= 3, "only {blocks} nonzero stereo output blocks");
        assert!(!filter.incompatible_rate());
        println!("private duplex: distinct stereo captured; {blocks} nonzero stereo output blocks");
        drop(filter);
        drop(sink);
        drop(source);
    }
    let count = || std::fs::read_dir("/proc/self/fd").unwrap().count();
    let before = count();
    let mut measurements = Vec::new();
    for _ in 0..50 {
        measurements.push(open_once(remote).expect("filter callback before deadline"));
    }
    let after = count();
    measurements.sort_by_key(|x| x.1);
    println!(
        "warm-up {warmup:?}; 50 filters: quantum {}..{}; first callback median {:?}, max {:?}; FDs {before} -> {after}",
        measurements.iter().map(|x| x.0).min().unwrap(),
        measurements.iter().map(|x| x.0).max().unwrap(),
        measurements[25].1,
        measurements[49].1
    );
    assert_eq!(before, after);
}

// Private test nodes used to drive and inspect the Rusty filter. Their callbacks
// touch only their own ports and atomics; no host devices are involved.
struct SignalData {
    source: bool,
    ports: [std::sync::atomic::AtomicPtr<std::ffi::c_void>; 2],
    good_blocks: std::sync::atomic::AtomicU64,
}

unsafe extern "C" fn signal_process(
    data: *mut std::ffi::c_void,
    pos: *mut pipewire::spa::sys::spa_io_position,
) {
    use std::sync::atomic::Ordering;
    if data.is_null() || pos.is_null() {
        return;
    }
    // SAFETY: the owner retains userdata for the lifetime of the filter.
    let data = unsafe { &*data.cast::<SignalData>() };
    // SAFETY: PipeWire supplies this clock snapshot for the current callback.
    let frames = unsafe { (*pos).clock.duration };
    if frames == 0 || frames > 2048 {
        return;
    }
    let mut matched = true;
    for (channel, level) in [0.125_f32, -0.375].into_iter().enumerate() {
        let port = data.ports[channel].load(Ordering::Relaxed);
        if port.is_null() {
            matched = false;
            continue;
        }
        // SAFETY: the port belongs to the live filter, and this is its callback.
        let samples =
            unsafe { pipewire::sys::pw_filter_get_dsp_buffer(port, frames as u32).cast::<f32>() };
        if samples.is_null() {
            matched = false;
            continue;
        }
        for i in 0..frames as usize {
            // SAFETY: the returned DSP buffer has the requested sample count.
            unsafe {
                if data.source {
                    samples.add(i).write(level);
                } else {
                    matched &= samples.add(i).read().abs() > 0.00001;
                }
            }
        }
    }
    if matched {
        data.good_blocks.fetch_add(1, Ordering::Relaxed);
    }
}

static SIGNAL_EVENTS: pipewire::sys::pw_filter_events = pipewire::sys::pw_filter_events {
    version: pipewire::sys::PW_VERSION_FILTER_EVENTS,
    destroy: None,
    state_changed: None,
    io_changed: None,
    param_changed: None,
    add_buffer: None,
    remove_buffer: None,
    process: Some(signal_process),
    drained: None,
    command: None,
};

struct SignalFilter {
    raw: *mut pipewire::sys::pw_filter,
    data: Box<SignalData>,
    _hook: Box<pipewire::spa::sys::spa_hook>,
    _core: pipewire::core::CoreRc,
}
impl Drop for SignalFilter {
    fn drop(&mut self) {
        // SAFETY: this wrapper owns the filter and retains its hook and data.
        unsafe { pipewire::sys::pw_filter_destroy(self.raw) }
    }
}
impl SignalFilter {
    fn new(core: &pipewire::core::CoreRc, source: bool) -> Self {
        use pipewire::sys;
        use std::{ptr, sync::atomic::Ordering};
        let name = if source {
            "Rusty-test-source"
        } else {
            "Rusty-test-sink"
        };
        let props = properties! { "node.name" => name, "node.always-process" => "true" };
        // SAFETY: core is live; ownership of properties passes to PipeWire.
        let raw = unsafe {
            sys::pw_filter_new(
                core.as_raw_ptr(),
                c"Rusty signal fixture".as_ptr(),
                props.into_raw(),
            )
        };
        assert!(!raw.is_null());
        let mut data = Box::new(SignalData {
            source,
            ports: Default::default(),
            good_blocks: Default::default(),
        });
        // SAFETY: the C listener registration initializes this plain hook storage.
        let mut hook: Box<pipewire::spa::sys::spa_hook> = Box::new(unsafe { std::mem::zeroed() });
        // SAFETY: hook, userdata and static event table outlive the filter.
        unsafe {
            sys::pw_filter_add_listener(
                raw,
                &mut *hook,
                &SIGNAL_EVENTS,
                ptr::from_mut(&mut *data).cast(),
            )
        };
        let filter = Self {
            raw,
            data,
            _hook: hook,
            _core: core.clone(),
        };
        for (i, name) in ["one", "two"].into_iter().enumerate() {
            let props =
                properties! { "format.dsp" => "32 bit float mono audio", "port.name" => name };
            // SAFETY: filter is inactive and owns the resulting port and properties.
            let port = unsafe {
                sys::pw_filter_add_port(
                    raw,
                    if source {
                        sys::PW_DIRECTION_OUTPUT
                    } else {
                        sys::PW_DIRECTION_INPUT
                    },
                    sys::pw_filter_port_flags_PW_FILTER_PORT_FLAG_MAP_BUFFERS,
                    16,
                    props.into_raw(),
                    ptr::null_mut(),
                    0,
                )
            };
            assert!(!port.is_null());
            filter.data.ports[i].store(port, Ordering::Relaxed);
        }
        // SAFETY: filter and ports have been initialized before activation.
        assert_eq!(
            unsafe {
                sys::pw_filter_connect(
                    raw,
                    sys::pw_filter_flags_PW_FILTER_FLAG_RT_PROCESS,
                    ptr::null_mut(),
                    0,
                )
            },
            0
        );
        filter
    }
}
