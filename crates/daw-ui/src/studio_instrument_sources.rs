// One factory for every built-in instrument source on a MIDI track node.
//
// Native devices are listed in `daw_core::NATIVE_DEVICES` and selected by the
// sentinel `BuiltinInstrument::bank`. A new native device adds one match arm in
// `InstrumentSources::build` (plus, if it needs shared UI-side state such as a
// parameter handle or a decoded sample cache, one borrowed field below).
// SoundFont presets fall through to the shared rustysynth path. Everything here
// runs on the UI thread while the graph is compiled, never on the audio thread.

/// The parts of `Studio` an instrument source may read or update. Built from
/// disjoint field borrows so graph compilation can keep iterating the project's
/// tracks while sources are created.
struct InstrumentSources<'a> {
    sample_rate: u32,
    soundfonts: &'a HashMap<String, SoundFontBank>,
    instrument_tones: &'a HashMap<u64, SoundFontTone>,
    lnf1_handles: &'a mut HashMap<u64, Lnf1ParamHandle>,
    native_handles: &'a mut HashMap<u64, daw_engine::NativeParamHandle>,
    soundfont_handles: &'a mut HashMap<u32, SoundFontHandle>,
    soundfont_error: &'a mut Option<String>,
    /// Decoded or synthesized DRUM RACK / SAMPLER audio, loaded off-thread.
    native_samples: &'a mut NativeSampleCache,
    drum_rack_handles: &'a mut HashMap<u64, DrumRackHandle>,
    sampler_handles: &'a mut HashMap<u64, SamplerHandle>,
    multi_samples: &'a mut MultiSampleCache,
    multi_handles: &'a mut HashMap<u64, MultiSamplerHandle>,
}

impl InstrumentSources<'_> {
    /// Build the sound source for one MIDI node of track `track_id`, or `None`
    /// to keep the node's default (the legacy sine voice). `node_id` is the
    /// graph node the source will live in. `enable_live` controls nonblocking
    /// sample loading and SoundFont UI handles; `share_native_handles` keeps
    /// Realtime and plug-in-Disabled graphs connected to native device knobs,
    /// while Offline export gets a private parameter snapshot.
    fn build(
        &mut self,
        track_id: u64,
        instrument: &BuiltinInstrument,
        node_id: u32,
        enable_live: bool,
        share_native_handles: bool,
    ) -> Option<Source> {
        if let Some(device) = instrument.native_device() {
            return match device.bank {
                daw_core::LNF1_BANK => {
                    let params = instrument
                        .lnf1_params
                        .map(daw_engine::Lnf1Params::from_values)
                        .unwrap_or_default();
                    let handle = if share_native_handles {
                        self.lnf1_handles
                            .entry(track_id)
                            .or_insert_with(|| Lnf1ParamStore::new(params))
                            .clone()
                    } else {
                        Lnf1ParamStore::new(params)
                    };
                    handle.set_params(params);
                    Some(Source::SoundFont {
                        instrument: Box::new(Lnf1Instrument::with_param_store(
                            self.sample_rate,
                            handle,
                        )),
                    })
                }
                // PNO-1, EPN-1, SYN-1 and FM-1 (studio_native_devices.rs).
                bank if daw_engine::NativeKind::from_bank(bank).is_some() => {
                    let kind = daw_engine::NativeKind::from_bank(bank)?;
                    let values = native_values_for(instrument, kind);
                    let handle = if share_native_handles {
                        self.native_handles
                            .entry(track_id)
                            .or_insert_with(|| NativeParamStore::new(&values))
                            .clone()
                    } else {
                        NativeParamStore::new(&values)
                    };
                    handle.set_values(&values);
                    Some(Source::SoundFont {
                        instrument: daw_engine::build_native_instrument(
                            kind,
                            self.sample_rate,
                            handle,
                        ),
                    })
                }
                daw_core::DRUM_RACK_BANK => {
                    let fallback = daw_core::DrumRackState::default();
                    let state = instrument.drum_rack.as_ref().unwrap_or(&fallback);
                    let params = daw_engine::DrumRackParams::from_state(state);
                    let handle = if share_native_handles {
                        self.drum_rack_handles
                            .entry(track_id)
                            .or_insert_with(|| DrumRackShared::new(params))
                            .clone()
                    } else {
                        DrumRackShared::new(params)
                    };
                    handle.set_params(params);
                    // Live graphs never wait for a decode: a pad whose sample
                    // is still loading stays silent until the load finishes and
                    // triggers a rebuild. Offline renders wait for every pad.
                    self.native_samples.set_rate(self.sample_rate);
                    let samples = core::array::from_fn(|index| {
                        let sample = state.pads.get(index)?.sample.as_ref()?;
                        self.native_samples.frames(sample, !enable_live)
                    });
                    Some(Source::SoundFont {
                        instrument: Box::new(DrumRackInstrument::new(
                            self.sample_rate,
                            samples,
                            handle,
                        )),
                    })
                }
                daw_core::MULTISAMPLER_BANK => build_multisampler_source(
                    self.multi_samples,
                    self.multi_handles,
                    self.sample_rate,
                    track_id,
                    instrument.multisampler.as_ref()?,
                    !enable_live,
                    share_native_handles,
                ),
                daw_core::SAMPLER_BANK => {
                    let fallback = daw_core::SamplerState::default();
                    let state = instrument.sampler.as_ref().unwrap_or(&fallback);
                    let params = daw_engine::SamplerParams::from_state(state);
                    let handle = if share_native_handles {
                        self.sampler_handles
                            .entry(track_id)
                            .or_insert_with(|| SamplerShared::new(params))
                            .clone()
                    } else {
                        SamplerShared::new(params)
                    };
                    handle.set_params(params);
                    self.native_samples.set_rate(self.sample_rate);
                    let sample = state
                        .sample
                        .as_ref()
                        .and_then(|sample| self.native_samples.frames(sample, !enable_live));
                    Some(Source::SoundFont {
                        instrument: Box::new(SamplerInstrument::new(
                            self.sample_rate,
                            sample,
                            handle,
                        )),
                    })
                }
                // A device registered in daw-core without a source yet keeps
                // the default voice rather than failing the whole graph.
                _ => None,
            };
        }
        let bank = self.soundfonts.get(&instrument.bank)?.clone();
        let preset = instrument.resolve();
        let tone = self
            .instrument_tones
            .get(&track_id)
            .copied()
            .unwrap_or_default();
        match build_synth_with_tone(
            &bank,
            self.sample_rate,
            preset.channel,
            preset.program,
            tone,
        ) {
            Ok(synth) => {
                let (instrument, handle) = SoundFontInstrument::with_synth(synth, preset.channel);
                if enable_live {
                    self.soundfont_handles.insert(node_id, handle);
                }
                Some(Source::SoundFont {
                    instrument: Box::new(instrument),
                })
            }
            Err(err) => {
                *self.soundfont_error = Some(err);
                None
            }
        }
    }
}

#[cfg(test)]
mod native_handle_isolation_tests {
    use super::*;

    #[test]
    fn offline_graph_keeps_the_playing_native_parameter_handle_isolated() {
        let mut studio = Studio::with_sample_rate(48_000);
        let track_id = studio
            .project
            .tracks
            .iter()
            .find(|track| track.kind == TrackKind::Midi)
            .unwrap()
            .id;
        studio.selected_track = Some(track_id);
        studio.assign_native_device(BuiltinKind::Piano, 0);
        let _playing = studio.compiled_graph().unwrap();
        let live = Arc::clone(&studio.native_handles[&track_id]);
        let before = live.get(0);

        let saved = studio
            .project
            .track_mut(track_id)
            .unwrap()
            .instrument
            .as_mut()
            .unwrap()
            .native_params
            .as_mut()
            .unwrap();
        saved[0] = if before < 0.5 { 0.9 } else { 0.1 };

        let _offline = studio
            .compiled_graph_with_plugins(PluginGraphMode::Offline)
            .unwrap();
        assert!(
            Arc::ptr_eq(&live, &studio.native_handles[&track_id]),
            "offline compile must not replace the live UI handle"
        );
        assert_eq!(
            live.get(0),
            before,
            "offline compile must not write project values into the playing instrument"
        );
    }
}
