// Non-realtime full arrangement mixdown through the playback engine
// (`daw_engine::render_offline`), streamed to a WAV on its own thread,
// without using an audio hardware output or changing user audio routing.
use std::sync::mpsc as export_mpsc;

/// Longest mix a 32-bit float stereo WAV can hold (its data size is a
/// 32-bit byte count): about 3 hours 6 minutes at 48 kHz.
const MAX_WAV_FRAMES: u64 = (u32::MAX as u64 - 44) / 8;

/// Render the Arrangement through the playback engine (same sequencer,
/// automation, controller lanes and output clamp as playing it) and stream
/// it to a 32-bit float WAV. The metronome is muted. Returns the peak.
fn render_mix_to_wav(
    mut graph: daw_engine::AudioGraph,
    schedule: &ArrangementSchedule,
    frames: u64,
    path: &Path,
    sample_rate: u32,
) -> Result<f32, String> {
    if frames == 0 {
        return Err("Nothing to export".into());
    }
    if frames > MAX_WAV_FRAMES {
        return Err(format!("A WAV file holds at most {} minutes at {sample_rate} Hz",
            MAX_WAV_FRAMES / u64::from(sample_rate) / 60));
    }
    graph.set_sequencer(ArrangementSequencer::new(schedule));
    let spec = hound::WavSpec { channels: 2, sample_rate, bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float };
    let mut wav = hound::WavWriter::create(path, spec)
        .map_err(|e| format!("Open mix export: {e}"))?;
    let metronome_off = [EngineCommand::SetGain { node: METRONOME_ID, gain: 0.0 }];
    let peak = daw_engine::render_offline(graph, frames, &metronome_off, |chunk| {
        chunk.iter().try_for_each(|sample| wav.write_sample(*sample))
            .map_err(|e| format!("Write mix: {e}"))
    })?;
    wav.finalize().map_err(|e| format!("Finish mix WAV: {e}"))?;
    Ok(peak)
}

impl Studio {
    fn start_mix_export(&mut self) {
        if self.export_job.is_some() || self.recorder.is_some() {
            self.error = Some("Finish recording or the current export first".into());
            return;
        }
        if self.project.tracks.iter().any(|track| {
            track.live_inserts.iter().any(|insert| insert.enabled)
        }) {
            self.error = Some("Arrangement export requires bypassing live plug-ins. Import printed audio first if the mix needs those parts.".into());
            return;
        }
        if let Some(instrument) = self.project.tracks.iter()
            .filter_map(|track| track.instrument.as_ref())
            .find(|instrument| {
                instrument.native_device().is_none()
                    && !self.soundfonts.contains_key(&instrument.bank)
            })
        {
            self.error = Some(format!("Arrangement export needs the assigned SoundFont bank: {}", instrument.bank));
            return;
        }
        let before = self.view;
        self.view = View::Arrangement;
        // Live subprocesses require realtime pacing; offline bounce must
        // never consume mis-timed plugin blocks.
        let compiled = self.compiled_graph_with_live(false);
        let schedule = self.compiled_arrangement_schedule();
        self.view = before;
        let Some(graph) = self.apply_error(compiled) else { return };
        let length = ((self.max_project_seconds().max(0.2) + 0.5)
            * self.sample_rate as f64).ceil() as u64;
        if length > MAX_WAV_FRAMES {
            self.error = Some(format!("Export is limited to {} minutes (the WAV size limit)",
                MAX_WAV_FRAMES / u64::from(self.sample_rate) / 60));
            return;
        }
        let directory = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
            .join("Music/Rusty Exports");
        if let Err(e) = fs::create_dir_all(&directory) {
            self.error = Some(format!("Export folder: {e}")); return;
        }
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_millis());
        let path = directory.join(format!("Mix-{timestamp}.wav"));
        let (tx, rx) = export_mpsc::channel();
        self.export_job = Some(rx);
        self.status = "Exporting full arrangement to stereo 32-bit float WAV…".into();
        let sample_rate = self.sample_rate;
        std::thread::spawn(move || {
            let result = render_mix_to_wav(graph, &schedule, length, &path, sample_rate)
                .map(|peak| (path.clone(), peak));
            if result.is_err() { let _ = fs::remove_file(path); }
            let _ = tx.send(result);
        });
    }

    fn poll_mix_export(&mut self) {
        if let Some(result) = self.export_job.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.export_job = None;
            match result {
                Ok((path, peak)) => {
                    self.status = format!("Mix exported: {} (peak {:.3})", path.display(), peak);
                    self.error = None;
                }
                Err(error) => {
                    self.error = Some(error);
                    self.status = "Mix export failed".into();
                }
            }
        }
    }
}

#[cfg(test)]
mod export_tests {
    use super::*;

    fn write_test_wav(path: &Path, channels: u16, frame: &[f32]) {
        let mut wav = hound::WavWriter::create(
            path,
            hound::WavSpec {
                channels,
                sample_rate: 48_000,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .unwrap();
        for _ in 0..512 {
            for &sample in frame {
                wav.write_sample(sample).unwrap();
            }
        }
        wav.finalize().unwrap();
    }

    #[test]
    fn reopened_take_keeps_routing_and_gain_independent_through_track_and_master() {
        let dir = std::env::temp_dir().join(format!("rusty-take-routing-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let stereo_take = dir.join("Stereo take.wav");
        let mono_take = dir.join("Mono take.wav");
        let stereo_import = dir.join("Stereo import.wav");
        let saved = dir.join("Routing.slate.json");
        let export = dir.join("Mix.wav");

        let sample = 0.03125;
        write_test_wav(&stereo_take, 2, &[sample, -0.001]);
        write_test_wav(&mono_take, 1, &[sample]);
        write_test_wav(&stereo_import, 2, &[0.25, -0.5]);

        let mut studio = Studio::with_sample_rate(48_000);
        studio.view = View::Arrangement;
        studio.project = Project::new("Track routing", Tempo::default());
        studio.selected_track = None;
        studio.import_audio(stereo_import.clone());
        let imported_id = studio.selected_track.unwrap();
        studio.project.track_mut(imported_id).unwrap().record_input_channels =
            daw_core::RecordInputChannels::Mono2;

        let take_id = studio.next_id;
        let take_clip_id = take_id + 1;
        let group_id = take_id + 2;
        let mut take = Track::new(take_id, "Record", TrackKind::Audio);
        take.solo = true;
        take.group_id = Some(group_id);
        take.clips.push(Clip {
            id: take_clip_id,
            start: MusicalTime::from_ticks(PPQ),
            duration: MusicalTime::from_ticks(PPQ),
            kind: ClipKind::Audio(AudioClip {
                source: stereo_take,
                warped: false,
                source_offset_frames: 0,
                gain: 1.0,
                fade_in_ms: 0,
                fade_out_ms: 0,
            }),
            scale_override: None,
            groove: None,
        });
        studio.project.tracks.push(take);
        studio.project.tracks.push(Track::new(group_id, "Vocals bus", TrackKind::Group));

        let content = serde_json::to_vec(&studio.project).unwrap();
        atomic_save_project(&saved, &content).unwrap();
        studio.load_project_path(saved.clone());
        assert!(studio.error.is_none(), "{:?}", studio.error);

        let start = studio.tick_to_frame(PPQ);
        let mut stereo = studio.compiled_graph().unwrap();
        assert_eq!(stereo.render_frame(0), StereoFrame::ZERO);
        assert_eq!(stereo.render_frame(start - 1), StereoFrame::ZERO);
        let original = stereo.render_frame(start);
        assert_eq!((original.left, original.right), (sample, -0.001));

        let take = studio.project.track_mut(take_id).unwrap();
        take.record_input_channels = daw_core::RecordInputChannels::Mono1;
        let ClipKind::Audio(audio) = &mut take.clips[0].kind else {
            panic!("recorded clip is audio");
        };
        audio.source = mono_take.clone();
        atomic_save_project(&saved, &serde_json::to_vec(&studio.project).unwrap()).unwrap();
        studio.load_project_path(saved);
        assert!(studio.error.is_none(), "{:?}", studio.error);

        let mut mono = studio.compiled_graph().unwrap();
        let centered = mono.render_frame(start);
        assert_eq!(
            (centered.left, centered.right),
            (original.left, original.left)
        );

        studio.project.track_mut(take_id).unwrap().pan = 1.0;
        let mut panned_graph = studio.compiled_graph().unwrap();
        let panned = panned_graph.render_frame(start);
        assert_eq!((panned.left, panned.right), (0.0, sample));
        panned_graph.set_pan(Studio::track_audio_node(take_id).unwrap(), -1.0);
        let panned = panned_graph.render_frame(start + 1);
        assert_eq!((panned.left, panned.right), (sample, 0.0));
        studio.project.track_mut(take_id).unwrap().pan = 0.0;

        studio.project.track_mut(group_id).unwrap().volume = 0.5;
        let mut group_mix = studio.compiled_graph().unwrap();
        let grouped = group_mix.render_frame(start);
        assert_eq!((grouped.left, grouped.right), (sample * 0.5, sample * 0.5));
        studio.project.track_mut(group_id).unwrap().volume = 1.0;

        // Change level only after confirming channel routing at unity.
        let gain = 2.0;
        let take = studio.project.track_mut(take_id).unwrap();
        let ClipKind::Audio(audio) = &mut take.clips[0].kind else {
            panic!("recorded clip is audio");
        };
        audio.gain = gain;
        let mut louder = studio.compiled_graph().unwrap();
        let boosted = louder.render_frame(start);
        assert_eq!((boosted.left, boosted.right), (sample * gain, sample * gain));

        let peak = render_mix_to_wav(
            studio.compiled_graph_with_live(false).unwrap(),
            &ArrangementSchedule::default(),
            start + 512,
            &export,
            48_000,
        )
        .unwrap();
        assert_eq!(peak, sample * gain);
        let mut rendered = hound::WavReader::open(&export).unwrap();
        let mut samples = rendered.samples::<f32>().skip((start * 2) as usize);
        assert_eq!(samples.next().unwrap().unwrap(), boosted.left);
        assert_eq!(samples.next().unwrap().unwrap(), boosted.right);
        let mut raw_take = hound::WavReader::open(mono_take).unwrap();
        assert_eq!(raw_take.samples::<f32>().next().unwrap().unwrap(), sample);

        studio.project.track_mut(take_id).unwrap().solo = false;
        studio.project.track_mut(imported_id).unwrap().solo = true;
        let mut imported = studio.compiled_graph().unwrap();
        let original_stereo = imported.render_frame(0);
        assert_eq!((original_stereo.left, original_stereo.right), (0.25, -0.5));
        assert_eq!(imported.render_frame(start), StereoFrame::ZERO);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn offline_mix_wav_contains_real_midi_notes_and_silence_outside_notes() {
        let mut builder = GraphBuilder::new(48_000);
        builder.add_node(NodeSpec::midi(500_001)).add_node(NodeSpec::master(MASTER_ID));
        builder.route(500_001, MASTER_ID, 1.0);
        let graph = builder.build().unwrap();
        let events = [(480_u64, EngineCommand::NoteOn { node: 500_001, note: 69, velocity: 100 }),
            (2500, EngineCommand::NoteOff { node: 500_001, note: 69 })];
        let file = std::env::temp_dir().join(format!("rustie-export-test-{}.wav",std::process::id()));
        let schedule = ArrangementSchedule::new(events.to_vec(), Vec::new());
        let peak = render_mix_to_wav(graph, &schedule, 3000, &file, 48_000).unwrap();
        assert!(peak > 0.01);
        let mut wav = hound::WavReader::open(&file).unwrap();
        let samples = wav.samples::<f32>().collect::<Result<Vec<_>, _>>().unwrap();
        assert_eq!(samples.len(), 6000);
        assert!(samples[..960].iter().all(|v| *v == 0.0));
        assert!(samples[960..5000].iter().any(|v| v.abs() > 0.01));
        assert!(samples[5000..].iter().all(|v| *v == 0.0));
        let _ = fs::remove_file(file);
    }

    /// One sustained MIDI note per beat for two bars, with a volume lane
    /// that fades to silence over the first bar and a pan lane that sweeps
    /// hard left to hard right.
    fn automated_studio() -> (Studio, u64) {
        let mut studio = Studio::with_sample_rate(48_000);
        studio.view = View::Arrangement;
        studio.project.tracks.retain(|track| track.kind != TrackKind::Midi);
        studio.project.metronome_enabled = true; // export must still be silent of it
        let mut track = Track::new(91, "PAD", TrackKind::Midi);
        track.clips.push(Clip {
            id: 92,
            start: MusicalTime::ZERO,
            duration: MusicalTime::from_ticks(8 * PPQ),
            kind: ClipKind::Midi(MidiClip {
                notes: (0..8).map(|beat| MidiNote {
                    pitch: 57,
                    start: MusicalTime::from_ticks(beat * PPQ),
                    duration: MusicalTime::from_ticks(PPQ - PPQ / 8),
                    velocity: 110,
                    muted: false,
                }).collect(),
                ..Default::default()
            }),
            scale_override: None,
            groove: None,
        });
        let mut volume = AutomationLane::new(AutomationTarget::Volume);
        volume.set_point(MusicalTime::ZERO, 1.0);
        volume.set_point(MusicalTime::from_ticks(4 * PPQ), 0.0);
        let mut pan = AutomationLane::new(AutomationTarget::Pan);
        pan.set_point(MusicalTime::ZERO, -1.0);
        pan.set_point(MusicalTime::from_ticks(4 * PPQ), 1.0);
        track.automation.push(volume);
        track.automation.push(pan);
        studio.project.tracks.push(track);
        let end = studio.tick_to_frame(8 * PPQ);
        (studio, end)
    }

    #[test]
    fn export_matches_playback_with_delay_filter_lfo_and_limiter() {
        let (mut studio, frames) = automated_studio();
        let track = studio.project.track_mut(91).unwrap();
        track.automation.clear();
        let mut filter = BuiltinEffect::new(BuiltinEffectKind::Filter);
        filter.beat.cutoff_hz = 1_200.0;
        filter.beat.resonance = 0.6;
        filter.beat.lfo_depth = 0.6;
        filter.beat.lfo_sync = daw_core::LfoSync::L8;
        let mut delay = BuiltinEffect::new(BuiltinEffectKind::Delay);
        delay.beat.ping_pong = true;
        let mut limiter = BuiltinEffect::new(BuiltinEffectKind::Limiter);
        limiter.beat.limiter_gain_db = 12.0;
        track.effects = vec![filter, delay, BuiltinEffect::new(BuiltinEffectKind::Saturator), limiter];
        let file = std::env::temp_dir()
            .join(format!("rustie-export-beatfx-{}.wav", std::process::id()));
        let schedule = studio.compiled_arrangement_schedule();
        let graph = studio.compiled_graph_with_live(false).unwrap();
        render_mix_to_wav(graph, &schedule, frames, &file, 48_000).unwrap();
        let exported: Vec<f32> = hound::WavReader::open(&file).unwrap()
            .into_samples::<f32>().map(Result::unwrap).collect();
        let _ = fs::remove_file(&file);

        let mut graph = studio.compiled_graph_with_live(false).unwrap();
        graph.set_sequencer(ArrangementSequencer::new(&schedule));
        let (mut controller, mut engine) = daw_engine::create_engine(graph);
        controller.immediate(EngineCommand::SetGain { node: METRONOME_ID, gain: 0.0 }).unwrap();
        controller.seek_arrangement(0, 1).unwrap();
        controller.immediate(EngineCommand::Play).unwrap();
        let mut played = Vec::new();
        let mut buffer = vec![0.0_f32; 441 * 2];
        while played.len() < exported.len() {
            engine.process_interleaved(&mut buffer, 2);
            played.extend_from_slice(&buffer);
        }
        played.truncate(exported.len());
        assert!(exported.iter().any(|s| s.abs() > 0.05), "audible");
        let first = exported.iter().zip(&played).position(|(a, b)| a != b);
        assert_eq!(first, None, "export and playback differ");
        // The limiter (+12 dB in) holds its -0.3 dB ceiling in the export.
        let ceiling = 10_f32.powf(-0.3 / 20.0);
        assert!(exported.iter().all(|s| s.abs() <= ceiling + 1e-6));
    }

    #[test]
    fn export_is_sample_identical_to_playback_and_carries_automation() {
        let (mut studio, frames) = automated_studio();
        let file = std::env::temp_dir()
            .join(format!("rustie-export-parity-{}.wav", std::process::id()));
        let schedule = studio.compiled_arrangement_schedule();
        let graph = studio.compiled_graph_with_live(false).unwrap();
        render_mix_to_wav(graph, &schedule, frames, &file, 48_000).unwrap();
        let exported: Vec<f32> = hound::WavReader::open(&file).unwrap()
            .into_samples::<f32>().map(Result::unwrap).collect();
        let _ = fs::remove_file(&file);

        // Playback: the same graph and sequencer driven by device-sized callbacks.
        let mut graph = studio.compiled_graph_with_live(false).unwrap();
        graph.set_sequencer(ArrangementSequencer::new(&schedule));
        let (mut controller, mut engine) = daw_engine::create_engine(graph);
        controller.immediate(EngineCommand::SetGain { node: METRONOME_ID, gain: 0.0 }).unwrap();
        controller.seek_arrangement(0, 1).unwrap();
        controller.immediate(EngineCommand::Play).unwrap();
        let mut played = Vec::new();
        let mut buffer = vec![0.0_f32; 441 * 2];
        while played.len() < exported.len() {
            engine.process_interleaved(&mut buffer, 2);
            played.extend_from_slice(&buffer);
        }
        played.truncate(exported.len());
        assert_eq!(exported.len() as u64, frames * 2);
        let first = exported.iter().zip(&played).position(|(a, b)| a != b);
        assert_eq!(first, None, "export and playback differ");

        // Automation is in the export: the pan sweep starts hard left, and
        // the fade leaves the second bar silent although notes still play.
        let beat = (frames / 8) as usize;
        let energy = |range: std::ops::Range<usize>, channel: usize| -> f32 {
            exported[range.start * 2..range.end * 2].iter().skip(channel).step_by(2)
                .map(|s| s * s).sum()
        };
        assert!(energy(0..beat / 2, 0) > 0.0);
        assert!(energy(0..beat / 2, 1) < energy(0..beat / 2, 0) * 0.05, "starts left");
        assert!(energy(5 * beat..8 * beat, 0) + energy(5 * beat..8 * beat, 1) < 1e-6,
            "faded out");
    }
}
