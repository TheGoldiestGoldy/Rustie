// SPDX-License-Identifier: GPL-3.0-or-later
// Arrangement audio tracks compile to one engine node each (maturity 1, stage 2).

#[cfg(test)]
mod track_node_tests {
    use super::*;
    use daw_core::time::PPQ;

    fn write_constant_wav(path: &std::path::Path, value: f32, frames: usize) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut wav = hound::WavWriter::create(path, spec).unwrap();
        for _ in 0..frames {
            wav.write_sample(value).unwrap();
        }
        wav.finalize().unwrap();
    }

    fn clip(id: u64, beat: i64, source: &std::path::Path) -> Clip {
        Clip {
            id,
            start: MusicalTime::from_ticks(beat * PPQ),
            duration: MusicalTime::from_ticks(PPQ),
            kind: ClipKind::Audio(AudioClip {
                source: source.to_path_buf(),
                warped: false,
                source_offset_frames: 0,
                gain: 1.0,
                fade_in_ms: 0,
                fade_out_ms: 0,
            }),
            scale_override: None,
            groove: None,
        }
    }

    #[test]
    fn hundreds_of_arrangement_clips_compile_to_one_node_per_track() {
        let dir = std::env::temp_dir().join(format!("rusty-track-nodes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("dc.wav");
        write_constant_wav(&wav, 0.25, 48_000);

        let mut studio = Studio::with_sample_rate(48_000);
        studio.view = View::Arrangement;
        studio.project = daw_core::Project::new("Many clips", daw_core::time::Tempo::default());
        let mut next = 100;
        for track_id in 1..=2_u64 {
            let mut track = Track::new(track_id, "Loops", TrackKind::Audio);
            // 150 one-beat clips per track on every other beat (300 in all,
            // where the old per-clip graph stopped at 48).
            for i in 0..150 {
                track.clips.push(clip(next, i * 2 + track_id as i64 - 1, &wav));
                next += 1;
            }
            studio.project.tracks.push(track);
        }
        studio.next_id = next;
        assert!(studio.project.prepare_session().is_ok());

        let mut graph = studio.compiled_graph_with_live(false).unwrap();
        for track_id in [1, 2] {
            assert!(graph.gain_of(Studio::track_audio_node(track_id).unwrap()).is_some());
        }
        assert!(
            graph.gain_of(Studio::clip_audio_node(100).unwrap()).is_none(),
            "clips no longer get their own nodes"
        );
        // 120 BPM at 48 kHz: one beat is 24 000 frames. Beat 0 is track 1,
        // beat 1 is track 2, beat 299 (the last clip) is track 2 again.
        for beat in [0_u64, 1, 150, 299] {
            let frame = beat * 24_000 + 1_000;
            graph.reset();
            let out = graph.render_frame(frame);
            assert!((out.left - 0.25).abs() < 1e-4, "beat {beat}: {}", out.left);
        }
        assert_eq!(graph.render_frame(300 * 24_000 + 10).left, 0.0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn project_limits_follow_the_new_caps() {
        let mut project = daw_core::Project::new("Caps", daw_core::time::Tempo::default());
        let mut track = Track::new(1, "A", TrackKind::Audio);
        let path = std::path::PathBuf::from("/nonexistent.wav");
        track.clips = (0..MAX_CLIPS as u64).map(|i| clip(10 + i, 0, &path)).collect();
        project.tracks.push(track);
        assert!(project.prepare_session().is_ok(), "{MAX_CLIPS} clips load");
        let id = 10 + MAX_CLIPS as u64;
        project.tracks[0].clips.push(clip(id, 0, &path));
        assert!(project.prepare_session().is_err(), "one more is refused");
        project.tracks[0].clips.pop();
        const { assert!(MAX_TRACKS > 48) };
    }
}
