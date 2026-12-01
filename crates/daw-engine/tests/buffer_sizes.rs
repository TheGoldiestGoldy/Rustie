// SPDX-License-Identifier: GPL-3.0-or-later
//! The engine renders the same audio whatever the callback size.
use daw_engine::{EngineCommand, GraphBuilder, NodeSpec, Source, StereoFrame, create_engine};

fn render(buffer_frames: usize, total_frames: usize) -> Vec<f32> {
    let mut builder = GraphBuilder::new(48_000);
    let samples: Vec<StereoFrame> = (0..20_000)
        .map(|n| StereoFrame {
            left: ((n as f32) * 0.013).sin() * 0.4,
            right: ((n as f32) * 0.021).cos() * 0.3,
        })
        .collect();
    builder
        .add_node(NodeSpec::audio(
            1,
            Source::Tone {
                frequency_hz: 440.0,
                phase: 0.0,
            },
        ))
        .add_node(NodeSpec::audio(
            2,
            Source::Samples {
                frames: samples.into(),
                start_frame: 300,
            },
        ))
        .add_node(NodeSpec::master(9));
    builder.route(1, 9, 0.3).route(2, 9, 0.7);
    let (mut controller, mut engine) = create_engine(builder.build().unwrap());
    controller.immediate(EngineCommand::Play).unwrap();
    let mut out = Vec::with_capacity(total_frames * 2);
    let mut block = vec![0.0_f32; buffer_frames * 2];
    while out.len() < total_frames * 2 {
        engine.process_interleaved(&mut block, 2);
        out.extend_from_slice(&block);
    }
    out.truncate(total_frames * 2);
    out
}

#[test]
fn output_is_identical_at_every_offered_buffer_size() {
    let total = 2048 * 6;
    let golden = render(128, total);
    assert!(golden.iter().any(|s| s.abs() > 0.1));
    for size in [32, 64, 256, 512, 1024, 2048] {
        assert_eq!(render(size, total), golden, "buffer {size}");
    }
}
