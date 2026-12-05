// SPDX-License-Identifier: GPL-3.0-or-later
//! Private-server regressions for duplex routing, startup and teardown.
#![cfg(feature = "native-pipewire")]

use daw_engine::{EngineCommand, GraphBuilder, NodeSpec, Source, driver_pipewire::NativeDuplex};
use pipewire::{context::ContextRc, main_loop::MainLoopRc, properties::properties, spa, sys};
use std::{
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

#[cfg(feature = "rt-guard")]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

fn check_filter_buffer_health(filter: &NativeDuplex) {
    assert!(!filter.invalid_output(), "invalid PipeWire output mapping");
    #[cfg(feature = "rt-guard")]
    assert!(
        !filter.allocation_violation(),
        "allocation or deallocation in the PipeWire process trampoline"
    );
}

struct Daemon(Child, std::path::PathBuf);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

fn open_once(
    remote: &Path,
    rate: u32,
    frames: u32,
    fixed: bool,
) -> Result<(u64, Duration), String> {
    let event_loop = MainLoopRc::new(None).map_err(|e| e.to_string())?;
    let mut builder = GraphBuilder::new(rate);
    builder.add_node(NodeSpec::master(1));
    let graph = builder.build().map_err(|e| format!("{e:?}"))?;
    let (filter, _controller, _capture, timing) =
        NativeDuplex::open(event_loop.clone(), remote, graph, frames, fixed)?;
    let stop = event_loop.clone();
    let timer = event_loop.loop_().add_timer(move |_| stop.quit());
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        timer
            .update_timer(Some(Duration::from_millis(5)), None)
            .into_result()
            .map_err(|e| e.to_string())?;
        event_loop.run();
        if filter.startup_error() {
            return Err("PipeWire filter entered an asynchronous startup error".into());
        }
        if filter.callback_observed() {
            if filter.incompatible_rate() {
                return Err("incompatible graph rate".into());
            }
            let first = timing.elapsed().ok_or("missing callback timestamp")?;
            if fixed && filter.quantum() != u64::from(frames) {
                return Err(format!(
                    "fixed quantum negotiated as {} frames",
                    filter.quantum()
                ));
            }
            check_filter_buffer_health(&filter);
            return Ok((filter.quantum(), first));
        }
    }
    Err("no callback before deadline".into())
}

fn private_daemon(label: &str, client_node_module: &str, clock: &str) -> (Daemon, PathBuf) {
    let path = std::env::temp_dir().join(format!("rusty-25b-{}-{label}", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let config = path.join("pipewire.conf");
    let config_text = r#"
context.properties = { core.daemon = true core.name = rusty-private-pipewire support.dbus = false default.clock.rate = 48000 CLOCK_PROPERTIES }
context.spa-libs = { support.* = support/libspa-support }
context.modules = [ { name = libpipewire-module-protocol-native } { name = libpipewire-module-access } { name = libpipewire-module-spa-node-factory } CLIENT_NODE { name = libpipewire-module-link-factory } ]
context.objects = [ { factory = spa-node-factory args = { factory.name = support.node.driver node.name = Dummy-Driver node.group = pipewire.dummy priority.driver = 200000 } } ]
"#;
    std::fs::write(
        &config,
        config_text
            .replace("CLIENT_NODE", client_node_module)
            .replace("CLOCK_PROPERTIES", clock),
    )
    .unwrap();
    let child = Command::new("pipewire")
        .arg("-c")
        .arg(&config)
        .env("XDG_RUNTIME_DIR", &path)
        .env("PIPEWIRE_RUNTIME_DIR", &path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let daemon = Daemon(child, path.clone());
    let socket = path.join("rusty-private-pipewire");
    let deadline = Instant::now() + Duration::from_secs(3);
    while !socket.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(socket.exists(), "private PipeWire socket did not appear");
    (daemon, socket)
}

fn check_rejected_startup() {
    // The core accepts clients, but cannot create the exported client node.
    let (_daemon, socket) = private_daemon("reject", "", "default.clock.quantum = 256");
    let fd_count = || std::fs::read_dir("/proc/self/fd").unwrap().count();
    let before = fd_count();
    for _ in 0..3 {
        let event_loop = MainLoopRc::new(None).unwrap();
        let mut builder = GraphBuilder::new(48_000);
        builder.add_node(NodeSpec::master(1));
        let (filter, _controller, _capture, timing) = NativeDuplex::open(
            event_loop.clone(),
            &socket,
            builder.build().unwrap(),
            128,
            true,
        )
        .expect("connected remote must accept the initial asynchronous open");
        let stop = event_loop.clone();
        let timer = event_loop.loop_().add_timer(move |_| stop.quit());
        let deadline = Instant::now() + Duration::from_secs(2);
        while !filter.startup_error() && Instant::now() < deadline {
            timer
                .update_timer(Some(Duration::from_millis(5)), None)
                .into_result()
                .unwrap();
            event_loop.run();
        }
        assert!(filter.startup_error(), "no asynchronous filter rejection");
        assert!(!filter.callback_observed());
        assert_eq!(filter.quantum(), 0);
        check_filter_buffer_health(&filter);
        drop(filter);
        assert!(timing.elapsed().is_none());
    }
    let after = fd_count();
    assert_eq!(after, before);
    println!("connected startup rejection: 3 opens, zero callbacks, FDs {before} -> {after}");
}

fn wait_for_child(mut child: Child, label: &str, timeout: Duration, mut tick: impl FnMut()) {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "{label} exited with {status}");
            return;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{label} deadline");
        }
        tick();
    }
}

fn check_oversized_quantum() {
    let (_daemon, remote) = private_daemon(
        "oversized",
        "{ name = libpipewire-module-client-node }",
        "default.clock.quantum = 4096 default.clock.min-quantum = 4096 default.clock.max-quantum = 4096 default.clock.quantum-limit = 8192",
    );
    let event_loop = MainLoopRc::new(None).unwrap();
    let context = ContextRc::new(&event_loop, None).unwrap();
    let fd = UnixStream::connect(&remote).unwrap().into();
    let core = context.connect_fd_rc(fd, None).unwrap();
    let sink = SignalFilter::new(&core, false);
    let mut builder = GraphBuilder::new(48_000);
    builder.add_node(NodeSpec::master(1));
    let (filter, _controller, _capture, _timing) = NativeDuplex::open(
        event_loop.clone(),
        &remote,
        builder.build().unwrap(),
        256,
        false,
    )
    .unwrap();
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
    while (!filter.callback_observed() || filter.node_id() == u32::MAX) && Instant::now() < deadline
    {
        tick();
    }
    assert_eq!(filter.quantum(), 4096, "oversized quantum negotiation");
    let link = Command::new("pw-link")
        .args(["Rusty:out_FL", "Rusty-test-sink:one"])
        .env("PIPEWIRE_REMOTE", &remote)
        .spawn()
        .unwrap();
    wait_for_child(link, "oversized fixture link", Duration::from_secs(2), tick);
    let link = Command::new("pw-link")
        .args(["Rusty:out_FR", "Rusty-test-sink:two"])
        .env("PIPEWIRE_REMOTE", &remote)
        .spawn()
        .unwrap();
    wait_for_child(link, "oversized fixture link", Duration::from_secs(2), tick);
    // SAFETY: the retained filter owns this userdata and only the atomics are read here.
    let sink_data = unsafe { &*sink.data };
    use std::sync::atomic::Ordering::Relaxed;
    let before = sink_data.oversized_callbacks.load(Relaxed);
    let deadline = Instant::now() + Duration::from_secs(8);
    while filter.unsupported_output_recycles() < 32 && Instant::now() < deadline {
        tick();
    }
    assert!(
        filter.unsupported_output_recycles() >= 32,
        "only {} unsupported output pairs were recycled; invalid_output={}, sink_callbacks={}, state={}",
        filter.unsupported_output_recycles(),
        filter.invalid_output(),
        sink_data.oversized_callbacks.load(Relaxed),
        filter.state()
    );
    assert!(sink_data.oversized_callbacks.load(Relaxed) >= before + 3);
    assert_eq!(sink_data.oversized_nonzero.load(Relaxed), 0);
    check_filter_buffer_health(&filter);
    println!(
        "oversized fixture: 4096-frame callbacks, {} output pairs recycled, no nonzero output reached the sink",
        filter.unsupported_output_recycles()
    );
}

#[test]
#[ignore = "starts private PipeWire daemons"]
fn private_filter_lifecycle() {
    const CHILD: &str = "RUSTY_PRIVATE_PIPEWIRE_FIXTURE_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let absent = std::env::temp_dir().join(format!("rusty-no-remote-{}", std::process::id()));
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "private_filter_lifecycle",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .env("PIPEWIRE_REMOTE", &absent)
            .spawn()
            .unwrap();
        assert!(
            child.wait().unwrap().success(),
            "private isolation fixture failed"
        );
        return;
    }
    pipewire::init();
    let (_daemon, socket) = private_daemon(
        "duplex",
        "{ name = libpipewire-module-client-node }",
        "default.clock.quantum = 256",
    );
    let path = socket.parent().unwrap();
    let inherited = PathBuf::from(std::env::var_os("PIPEWIRE_REMOTE").unwrap());
    assert!(!inherited.exists());
    let remote = socket.as_path();
    assert!(open_once(&path.join("missing"), 48_000, 128, true).is_err());
    let warmup = open_once(remote, 48_000, 256, false).expect("adaptive warm-up filter");
    assert_eq!(warmup.0, 256, "adaptive quantum on the private daemon");
    assert_eq!(
        open_once(remote, 44_100, 256, false).unwrap_err(),
        "incompatible graph rate"
    );
    println!(
        "private graph opened with an inherited nonexistent PIPEWIRE_REMOTE override and rejected a mismatched clock"
    );
    check_rejected_startup();
    check_oversized_quantum();
    {
        let event_loop = MainLoopRc::new(None).unwrap();
        let context = ContextRc::new(&event_loop, None).unwrap();
        let fd = UnixStream::connect(remote).unwrap().into();
        let core = context.connect_fd_rc(fd, None).unwrap();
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
        let (filter, mut controller, capture, timing) = NativeDuplex::open(
            event_loop.clone(),
            remote,
            builder.build().unwrap(),
            128,
            true,
        )
        .unwrap();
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
        while (filter.node_id() == u32::MAX || !filter.callback_observed())
            && !filter.startup_error()
            && Instant::now() < deadline
        {
            tick();
        }
        assert_ne!(
            filter.node_id(),
            u32::MAX,
            "filter node registration deadline"
        );
        assert!(
            !filter.startup_error(),
            "private duplex filter startup failed"
        );
        assert!(filter.callback_observed(), "first callback deadline");
        assert!(timing.elapsed().is_some(), "first callback timestamp");
        assert_eq!(filter.quantum(), 128, "fixed quantum negotiation");
        let dump_path = path.join("graph.json");
        let dump = Command::new("pw-dump")
            .arg("-N")
            .env("PIPEWIRE_REMOTE", remote)
            .stdout(std::fs::File::create(&dump_path).unwrap())
            .spawn()
            .expect("pw-dump available for private graph verification");
        wait_for_child(dump, "pw-dump", Duration::from_secs(2), tick);
        let dump: Vec<serde_json::Value> =
            serde_json::from_slice(&std::fs::read(dump_path).unwrap()).unwrap();
        let node = dump
            .iter()
            .find(|node| node["id"].as_u64() == Some(u64::from(filter.node_id())))
            .expect("Rusty node in the private graph");
        let props = &node["info"]["props"];
        assert_eq!(props["media.role"], "Production");
        assert_eq!(props["node.latency"], "128/48000");
        assert_eq!(props["node.lock-quantum"], true);
        assert_eq!(props["node.force-quantum"], 128);
        for (from, to) in [
            ("Rusty-test-source:one", "Rusty:in_1"),
            ("Rusty-test-source:two", "Rusty:in_2"),
            ("Rusty:out_FL", "Rusty-test-sink:one"),
            ("Rusty:out_FR", "Rusty-test-sink:two"),
        ] {
            let link = Command::new("pw-link")
                .arg(from)
                .arg(to)
                .env("PIPEWIRE_REMOTE", remote)
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            wait_for_child(
                link,
                &format!("link {from} -> {to}"),
                Duration::from_secs(2),
                tick,
            );
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while (capture.next_index() < 128
            || unsafe {
                (*sink.data)
                    .good_blocks
                    .load(std::sync::atomic::Ordering::Relaxed)
            } < 3)
            && Instant::now() < deadline
        {
            tick();
        }
        let mut cursor = 0;
        println!(
            "debug: quantum={} incompatible={} state={} timing={:?} index={} source/sink_blocks={}",
            filter.quantum(),
            filter.incompatible_rate(),
            filter.state(),
            timing.elapsed(),
            capture.next_index(),
            unsafe {
                (*sink.data)
                    .good_blocks
                    .load(std::sync::atomic::Ordering::Relaxed)
            }
        );
        let frame = capture.take(&mut cursor);
        assert_eq!((frame.left, frame.right), (0.125, -0.375));
        let blocks = unsafe {
            (*sink.data)
                .good_blocks
                .load(std::sync::atomic::Ordering::Relaxed)
        };
        assert!(blocks >= 3, "only {blocks} nonzero stereo output blocks");
        assert!(!filter.incompatible_rate());
        check_filter_buffer_health(&filter);
        println!("private duplex: distinct stereo captured; {blocks} nonzero stereo output blocks");
        drop(filter);
        drop(sink);
        drop(source);
    }
    let count = || std::fs::read_dir("/proc/self/fd").unwrap().count();
    let before = count();
    let mut measurements = Vec::new();
    for _ in 0..50 {
        measurements
            .push(open_once(remote, 48_000, 128, true).expect("filter callback before deadline"));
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
    oversized_callbacks: std::sync::atomic::AtomicU64,
    oversized_nonzero: std::sync::atomic::AtomicU64,
}

/// The caller must own the live, dequeued buffer until after the final sample access.
unsafe fn signal_samples(
    buffer: *mut sys::pw_buffer,
    bytes: u32,
    source: bool,
) -> Option<*mut f32> {
    // SAFETY: PipeWire keeps the descriptors live while the buffer is dequeued.
    let plane = unsafe {
        let buffer = (*buffer).buffer.as_ref()?;
        if buffer.n_datas != 1 {
            return None;
        }
        buffer.datas.as_ref().copied()?
    };
    if bytes == 0 || plane.data.is_null() || plane.maxsize < bytes {
        return None;
    }
    // SAFETY: the chunk belongs to the dequeued plane. Copy it for inspection.
    let chunk = unsafe { plane.chunk.as_ref().copied()? };
    let offset = if source {
        0
    } else {
        let invalid = spa::sys::SPA_CHUNK_FLAG_CORRUPTED | spa::sys::SPA_CHUNK_FLAG_EMPTY;
        if chunk.size < bytes
            || chunk.stride != size_of::<f32>() as i32
            || chunk.flags as u32 & invalid != 0
        {
            return None;
        }
        chunk.offset % plane.maxsize
    };
    if bytes > plane.maxsize - offset {
        return None;
    }
    let samples = plane
        .data
        .cast::<u8>()
        .wrapping_add(offset as usize)
        .cast::<f32>();
    if !samples.is_aligned() {
        return None;
    }
    if source {
        // SAFETY: the source owns this writable chunk until queueing the buffer.
        unsafe {
            plane.chunk.write(spa::sys::spa_chunk {
                offset: 0,
                size: bytes,
                stride: size_of::<f32>() as i32,
                flags: 0,
            });
        }
    }
    Some(samples)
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
    if frames == 4096 && !data.source {
        for port in &data.ports {
            let port = port.load(Ordering::Relaxed);
            if !port.is_null() {
                // SAFETY: the callback owns the live input port and returns any buffer immediately.
                unsafe {
                    let buffer = sys::pw_filter_dequeue_buffer(port);
                    if !buffer.is_null() {
                        if let Some(samples) =
                            signal_samples(buffer, 4096 * size_of::<f32>() as u32, false)
                            && (0..4096).any(|i| samples.add(i).read() != 0.0)
                        {
                            data.oversized_nonzero.fetch_add(1, Ordering::Relaxed);
                        }
                        sys::pw_filter_queue_buffer(port, buffer);
                    }
                }
            }
        }
        data.oversized_callbacks.fetch_add(1, Ordering::Relaxed);
    }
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
        // SAFETY: this callback owns the port buffer until it queues it below.
        let buffer = unsafe { pipewire::sys::pw_filter_dequeue_buffer(port) };
        if buffer.is_null() {
            matched = false;
            continue;
        }
        let bytes = (frames as usize * size_of::<f32>()) as u32;
        // SAFETY: the buffer stays dequeued until after the sample accesses below.
        if let Some(samples) = unsafe { signal_samples(buffer, bytes, data.source) } {
            for i in 0..frames as usize {
                // SAFETY: the returned plane covers the full aligned span.
                unsafe {
                    if data.source {
                        samples.add(i).write(level);
                    } else {
                        matched &= samples.add(i).read().abs() > 0.00001;
                    }
                }
            }
        } else {
            matched = false;
        }
        // SAFETY: returns the buffer after its final sample access.
        unsafe { pipewire::sys::pw_filter_queue_buffer(port, buffer) };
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
    data: *mut SignalData,
    hook: *mut pipewire::spa::sys::spa_hook,
    _core: pipewire::core::CoreRc,
}
impl Drop for SignalFilter {
    fn drop(&mut self) {
        // SAFETY: destruction quiesces callbacks before registered raw storage
        // is reclaimed at the exact addresses used during listener registration.
        unsafe {
            pipewire::sys::pw_filter_destroy(self.raw);
            drop(Box::from_raw(self.data));
            drop(Box::from_raw(self.hook));
        }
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
        let data = Box::new(SignalData {
            source,
            ports: Default::default(),
            good_blocks: Default::default(),
            oversized_callbacks: Default::default(),
            oversized_nonzero: Default::default(),
        });
        // SAFETY: the C listener registration initializes this plain hook storage.
        let hook: Box<pipewire::spa::sys::spa_hook> = Box::new(unsafe { std::mem::zeroed() });
        let data = Box::into_raw(data);
        let hook = Box::into_raw(hook);
        // SAFETY: hook, userdata and static event table outlive the filter.
        unsafe { sys::pw_filter_add_listener(raw, hook, &SIGNAL_EVENTS, data.cast()) };
        let filter = Self {
            raw,
            data,
            hook,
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
            unsafe { (*filter.data).ports[i].store(port, Ordering::Relaxed) };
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
