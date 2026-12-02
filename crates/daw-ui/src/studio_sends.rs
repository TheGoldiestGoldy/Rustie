// SPDX-License-Identifier: GPL-3.0-or-later

#[cfg(test)]
mod send_return_tests {
    use super::*;

    fn project_with_send(level: Option<f32>, volume: f32, through_group: bool) -> Project {
        let mut project = Project::new("Send test", Tempo::default());
        let mut source = Track::new(1, "Source", TrackKind::Midi);
        source.volume = volume;
        let mut return_track = Track::new(3, "A Return", TrackKind::Return);
        return_track.volume = 1.0;
        if through_group {
            source.group_id = Some(2);
            let mut group = Track::new(2, "Bus", TrackKind::Group);
            if let Some(level) = level {
                group.sends.push(daw_core::TrackSend::post_fader(3, level));
            }
            project.tracks = vec![group, source, return_track];
        } else {
            if let Some(level) = level {
                source.sends.push(daw_core::TrackSend::post_fader(3, level));
            }
            project.tracks = vec![source, return_track];
        }
        project
    }

    fn render_tone(project: Project, frames: usize) -> Vec<StereoFrame> {
        let mut studio = Studio::with_sample_rate(48_000);
        studio.project = project;
        let mut graph = studio.compiled_graph_with_live(false).unwrap();
        graph.note_on(Studio::track_midi_node(1).unwrap(), 60, 100);
        (0..frames)
            .map(|frame| graph.render_frame(frame as u64))
            .collect()
    }

    #[test]
    fn half_level_post_fader_send_adds_half_the_source_and_follows_fader() {
        let dry = render_tone(project_with_send(None, 0.4, false), 512);
        let sent = render_tone(project_with_send(Some(0.5), 0.4, false), 512);
        let quieter = render_tone(project_with_send(Some(0.5), 0.2, false), 512);
        for ((dry, sent), quieter) in dry.iter().zip(&sent).zip(&quieter).skip(1) {
            assert!((sent.left - dry.left * 1.5).abs() < 1e-6);
            assert!((sent.right - dry.right * 1.5).abs() < 1e-6);
            assert!((quieter.left - sent.left * 0.5).abs() < 1e-6);
            assert!((quieter.right - sent.right * 0.5).abs() < 1e-6);
        }
    }

    #[test]
    fn group_output_renders_before_its_return_send() {
        let dry = render_tone(project_with_send(None, 0.25, true), 512);
        let sent = render_tone(project_with_send(Some(0.5), 0.25, true), 512);
        assert!(dry.iter().any(|frame| frame.left.abs() > 0.01));
        for (dry, sent) in dry.iter().zip(&sent).skip(1) {
            assert!((sent.left - dry.left * 1.5).abs() < 1e-6);
            assert!((sent.right - dry.right * 1.5).abs() < 1e-6);
        }
    }

    #[test]
    fn native_master_limiter_holds_a_hot_track_below_its_ceiling() {
        let mut project = project_with_send(None, 4.0, false);
        let mut limiter = BuiltinEffect::new(BuiltinEffectKind::Limiter);
        limiter.beat.limiter_gain_db = 24.0;
        limiter.beat.ceiling_db = -6.0;
        project.master.effects.push(limiter);
        let rendered = render_tone(project, 8_000);
        let peak = rendered
            .iter()
            .map(|frame| frame.left.abs().max(frame.right.abs()))
            .fold(0.0, f32::max);
        let ceiling = 10_f32.powf(-6.0 / 20.0);
        assert!(peak > 0.2, "master output should remain audible: {peak}");
        assert!(peak <= ceiling + 1e-6, "{peak} exceeds {ceiling}");
    }

    #[test]
    fn reverb_return_keeps_rendering_after_the_source_stops() {
        let render_tail = |level| {
            let mut project = project_with_send(level, 0.3, false);
            let mut reverb = BuiltinEffect::new(BuiltinEffectKind::VocalReverb);
            reverb.wet = 1.0;
            reverb.decay_s = 1.5;
            project.tracks[1].effects.push(reverb);
            let mut studio = Studio::with_sample_rate(48_000);
            studio.project = project;
            let mut graph = studio.compiled_graph_with_live(false).unwrap();
            let node = Studio::track_midi_node(1).unwrap();
            graph.note_on(node, 60, 100);
            for frame in 0..4_800 {
                let _ = graph.render_frame(frame);
            }
            graph.note_off(node, 60);
            (4_800..28_800)
                .map(|frame| graph.render_frame(frame))
                .skip(9_600)
                .map(|frame| frame.left.abs().max(frame.right.abs()))
                .fold(0.0, f32::max)
        };
        let dry_tail = render_tail(None);
        let wet_tail = render_tail(Some(1.0));
        assert!(dry_tail < 1e-6, "source did not stop: {dry_tail}");
        assert!(wet_tail > 0.001, "return tail disappeared: {wet_tail}");
    }

    #[test]
    fn deleting_a_return_removes_every_send_to_it() {
        let mut studio = Studio::with_sample_rate(48_000);
        studio.project = project_with_send(Some(0.5), 0.4, false);
        studio.remove_track_confirmed(3);
        assert!(studio.project.tracks.iter().all(|track| track.sends.is_empty()));
    }

    #[test]
    fn export_matches_playback_with_a_return_and_master_chain() {
        let mut studio = Studio::with_sample_rate(48_000);
        studio.project = project_with_send(Some(0.35), 0.35, false);
        let source = studio.project.track_mut(1).unwrap();
        source.clips.push(Clip {
            id: 10,
            start: MusicalTime::ZERO,
            duration: MusicalTime::from_ticks(4 * PPQ),
            kind: ClipKind::Midi(MidiClip::new(vec![MidiNote {
                pitch: 60,
                start: MusicalTime::ZERO,
                duration: MusicalTime::from_ticks(2 * PPQ),
                velocity: 100,
                muted: false,
            }])),
            scale_override: None,
            groove: None,
        });
        let mut reverb = BuiltinEffect::new(BuiltinEffectKind::VocalReverb);
        reverb.wet = 1.0;
        reverb.decay_s = 1.0;
        studio.project.track_mut(3).unwrap().effects.push(reverb);
        let mut limiter = BuiltinEffect::new(BuiltinEffectKind::Limiter);
        limiter.beat.limiter_gain_db = 6.0;
        studio.project.master.effects.push(limiter);

        let frames = studio.tick_to_frame(4 * PPQ);
        let schedule = studio.compiled_arrangement_schedule();
        let file = std::env::temp_dir().join(format!(
            "rustie-send-export-parity-{}.wav",
            std::process::id()
        ));
        let graph = studio.compiled_graph_with_live(false).unwrap();
        render_mix_to_wav(graph, &schedule, frames, &file, 48_000).unwrap();
        let exported: Vec<f32> = hound::WavReader::open(&file)
            .unwrap()
            .into_samples::<f32>()
            .map(Result::unwrap)
            .collect();
        let _ = fs::remove_file(&file);

        let mut graph = studio.compiled_graph_with_live(false).unwrap();
        graph.set_sequencer(ArrangementSequencer::new(&schedule));
        let (mut controller, mut engine) = daw_engine::create_engine(graph);
        controller
            .immediate(EngineCommand::SetGain {
                node: METRONOME_ID,
                gain: 0.0,
            })
            .unwrap();
        controller.seek_arrangement(0, 1).unwrap();
        controller.immediate(EngineCommand::Play).unwrap();
        let mut played = Vec::new();
        let mut buffer = vec![0.0_f32; 257 * 2];
        while played.len() < exported.len() {
            engine.process_interleaved(&mut buffer, 2);
            played.extend_from_slice(&buffer);
        }
        played.truncate(exported.len());

        assert!(exported.iter().any(|sample| sample.abs() > 0.01));
        assert_eq!(exported, played);
    }
}
