// SPDX-License-Identifier: GPL-3.0-or-later
//! Timestamped live MIDI: events sent with a stamp play exactly one buffer
//! after their time, wherever in a buffer they arrive, without the UI.
use daw_engine::{
    AudioGraph, EngineCommand, GraphBuilder, LiveClock, NodeSpec, ScheduledCommand, TimedLiveMidi,
    create_engine, live_plugin::LiveMidiMessage,
};

const RATE: u32 = 48_000;
const BUFFER: usize = 256;
/// Clock time of engine frame 0 in these tests.
const BASE_NS: f64 = 3e9;

fn synth_graph() -> AudioGraph {
    let mut builder = GraphBuilder::new(RATE);
    builder
        .add_node(NodeSpec::midi(2))
        .add_node(NodeSpec::master(10))
        .route(2, 10, 1.0);
    builder.build().unwrap()
}

fn ns_at(frame: f64) -> u64 {
    (BASE_NS + frame * 1e9 / f64::from(RATE)) as u64
}

fn note(node: u32, message: LiveMidiMessage) -> EngineCommand {
    EngineCommand::LiveMidi {
        node,
        channel: 0,
        message,
    }
}

/// Notes stamped at these frames (on the clock), played while monitoring.
const STAMPS: [(f64, LiveMidiMessage); 6] = [
    (300.0, LiveMidiMessage::NoteOn(60, 100)),
    (777.4, LiveMidiMessage::NoteOn(64, 90)),
    (1_023.0, LiveMidiMessage::NoteOff(60)),
    (1_024.0, LiveMidiMessage::NoteOn(67, 80)),
    (2_000.6, LiveMidiMessage::NoteOff(64)),
    (2_561.0, LiveMidiMessage::NoteOff(67)),
];

#[test]
fn stamped_notes_play_one_buffer_after_their_time_on_the_exact_frame() {
    // Live path: the MIDI thread pushes each event as soon as it arrives
    // (between callbacks); nothing waits for a UI frame.
    let (mut controller, mut engine) = create_engine(synth_graph());
    controller
        .immediate(EngineCommand::SetMonitoring(true))
        .unwrap();
    let sender = controller.live_midi_sender();
    let mut live = Vec::new();
    let mut block = vec![0.0_f32; BUFFER * 2];
    for k in 0..16 {
        let start = (k * BUFFER) as f64;
        for &(frame, message) in &STAMPS {
            if frame >= start - BUFFER as f64 && frame < start {
                assert!(sender.send(TimedLiveMidi {
                    time_ns: ns_at(frame),
                    node: 2,
                    channel: 0,
                    message,
                }));
            }
        }
        engine.process_interleaved_at(&mut block, 2, ns_at(start));
        live.extend(block.chunks(2).map(|f| f[0]));
    }

    // Reference: the same events scheduled on frame (stamp + one buffer).
    let (mut controller, mut engine) = create_engine(synth_graph());
    controller
        .immediate(EngineCommand::SetMonitoring(true))
        .unwrap();
    for &(frame, message) in &STAMPS {
        controller
            .schedule(ScheduledCommand {
                at_engine_frame: frame.round() as u64 + BUFFER as u64,
                command: note(2, message),
            })
            .unwrap();
    }
    let mut reference = Vec::new();
    for _ in 0..16 {
        engine.process_interleaved(&mut block, 2);
        reference.extend(block.chunks(2).map(|f| f[0]));
    }
    assert!(reference.iter().any(|s| *s != 0.0), "the notes sound");
    let first = live.iter().zip(&reference).position(|(a, b)| a != b);
    assert_eq!(first, None, "first difference at frame {first:?}");
}

#[test]
fn a_recording_reads_the_project_frame_each_note_played_at() {
    let (mut controller, mut engine) = create_engine(synth_graph());
    controller.immediate(EngineCommand::Play).unwrap();
    let telemetry = std::sync::Arc::clone(controller.telemetry());
    assert!(telemetry.live_clock().is_none(), "no callback yet");
    let mut block = vec![0.0_f32; BUFFER * 2];
    for k in 0..8 {
        engine.process_interleaved_at(&mut block, 2, ns_at((k * BUFFER) as f64));
    }
    let clock = telemetry.live_clock().unwrap();
    assert!(clock.playing);
    // Played from project frame 0 at engine frame 0, so the project frame
    // is the stamp's frame plus one buffer, also for a note already played.
    assert_eq!(
        clock.project_frame_at(ns_at(1_500.0)),
        1_500 + BUFFER as u64
    );
    assert_eq!(
        clock.project_frame_at(ns_at(1_900.0)),
        1_900 + BUFFER as u64
    );
}

/// Standard deviation, in ms, of where events play relative to their stamp
/// plus a constant latency, for events at random times.
fn jitter_ms(errors: &[f64]) -> f64 {
    let mean = errors.iter().sum::<f64>() / errors.len() as f64;
    let var = errors.iter().map(|e| (e - mean).powi(2)).sum::<f64>() / errors.len() as f64;
    var.sqrt() / f64::from(RATE) * 1e3
}

#[test]
fn jitter_stays_below_a_tenth_of_a_millisecond_with_noisy_callbacks() {
    let period = BUFFER as f64;
    let mut seed = 99_u32;
    let mut random = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(seed >> 8) / f64::from(1 << 24)
    };
    let mut clock = LiveClock::new(RATE);
    let mut timed = Vec::new();
    let mut old_path = Vec::new();
    let mut next_ui_frame = 0.0;
    let ui_frame = f64::from(RATE) / 60.0;
    for k in 0..5_000_u64 {
        let start = k as f64 * period;
        // The callback wakes up to 1 ms early or late.
        let wake = start + (random() - 0.5) * 2.0 * f64::from(RATE) / 1e3;
        clock.update(ns_at(wake), k * BUFFER as u64, BUFFER);
        // One event at a random time during the previous buffer.
        let stamp = start - period + random() * period;
        let played = clock
            .frame_at(ns_at(stamp), BUFFER as u64)
            .max(k * BUFFER as u64);
        // Before: the UI picks it up on its next 60 Hz frame and the
        // engine applies it at the start of the next buffer after that.
        while next_ui_frame < stamp {
            next_ui_frame += ui_frame;
        }
        // Skip the first second while the clock settles.
        if k >= 200 {
            timed.push(played as f64 - stamp);
            old_path.push((next_ui_frame / period).ceil() * period - stamp);
        }
    }
    let after = jitter_ms(&timed);
    let before = jitter_ms(&old_path);
    println!("live MIDI jitter: before {before:.3} ms, after {after:.4} ms");
    assert!(after < 0.1, "{after}");
    assert!(before > 3.0, "{before}");
}
