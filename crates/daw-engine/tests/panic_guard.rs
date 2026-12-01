// SPDX-License-Identifier: GPL-3.0-or-later
//! A panic inside the render callback must not take the process down: the
//! stream outputs silence and the UI sees the flag.
use daw_engine::{
    EngineCommand, GraphBuilder, Instrument, NodeSpec, Source, StreamHealth, create_engine,
};
use std::sync::atomic::Ordering;

#[derive(Debug)]
struct Exploding;

impl Instrument for Exploding {
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(0.5);
        right.fill(0.5);
        panic!("test instrument blew up");
    }
    fn note_on(&mut self, _: u8, _: u8) {}
    fn note_off(&mut self, _: u8) {}
    fn pitch_bend(&mut self, _: u16) {}
    fn control_change(&mut self, _: u8, _: u8) {}
    fn program_change(&mut self, _: u8) {}
    fn all_notes_off(&mut self) {}
    fn reset(&mut self) {}
}

#[test]
fn a_panicking_instrument_leaves_the_process_alive_silent_and_flagged() {
    let mut node = NodeSpec::midi(1);
    node.source = Source::SoundFont {
        instrument: Box::new(Exploding),
    };
    let mut builder = GraphBuilder::new(48_000);
    builder.add_node(node).add_node(NodeSpec::master(2));
    builder.route(1, 2, 1.0);
    let (mut controller, mut engine) = create_engine(builder.build().unwrap());
    controller.immediate(EngineCommand::Play).unwrap();
    let health = StreamHealth::default();
    // Keep the default hook from printing the expected panic in test output.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut output = [1.0_f32; 256];
    health.guarded_process(&mut engine, &mut output, 2);
    std::panic::set_hook(previous);
    assert!(health.panicked.load(Ordering::Relaxed));
    assert!(output.iter().all(|sample| *sample == 0.0));
    // Later callbacks stay silent without calling into the engine again.
    let mut next = [1.0_f32; 256];
    health.guarded_process(&mut engine, &mut next, 2);
    assert!(next.iter().all(|sample| *sample == 0.0));
}
