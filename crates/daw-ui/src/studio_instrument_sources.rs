// SPDX-License-Identifier: GPL-3.0-or-later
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
    /// graph node the source will live in; `enable_live` is false for offline
    /// renders.
    fn build(
        &mut self,
        track_id: u64,
        instrument: &BuiltinInstrument,
        node_id: u32,
        enable_live: bool,
    ) -> Option<Source> {
        if let Some(device) = instrument.native_device() {
            return match device.bank {
                daw_core::LNF1_BANK => {
                    let params = instrument
                        .lnf1_params
                        .map(daw_engine::Lnf1Params::from_values)
                        .unwrap_or_default();
                    let handle = self
                        .lnf1_handles
                        .entry(track_id)
                        .or_insert_with(|| Lnf1ParamStore::new(params))
                        .clone();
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
                    let handle = self
                        .native_handles
                        .entry(track_id)
                        .or_insert_with(|| NativeParamStore::new(&values))
                        .clone();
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
                    let handle = self
                        .drum_rack_handles
                        .entry(track_id)
                        .or_insert_with(|| DrumRackShared::new(params))
                        .clone();
                    handle.set_params(params);
                    // Live graphs never wait for a decode: a pad whose sample
                    // is still loading stays silent until the load finishes and
                    // triggers a rebuild. Offline renders wait for every pad.
                    self.native_samples.set_rate(self.sample_rate);
                    let samples = core::array::from_fn(|index| {
                        let pad = state.pads.get(index)?;
                        let frames = self
                            .native_samples
                            .frames(pad.sample.as_ref()?, !enable_live)?;
                        Some(pad_region_frames(frames, pad.region, self.sample_rate))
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
                ),
                daw_core::SAMPLER_BANK => {
                    let fallback = daw_core::SamplerState::default();
                    let state = instrument.sampler.as_ref().unwrap_or(&fallback);
                    let params = daw_engine::SamplerParams::from_state(state);
                    let handle = self
                        .sampler_handles
                        .entry(track_id)
                        .or_insert_with(|| SamplerShared::new(params))
                        .clone();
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
mod instrument_source_isolation_tests {
    use super::*;

    fn studio_with(instrument: BuiltinInstrument) -> Studio {
        let mut studio = Studio::with_sample_rate(48_000);
        studio.project.tracks[0].instrument = Some(instrument);
        studio
    }

    #[test]
    fn offline_graphs_do_not_share_or_reset_live_native_handles() {
        let mut lnf = studio_with(BuiltinInstrument::lnf1(*daw_engine::Lnf1Params::default().values()));
        let _live = lnf.compiled_graph_with_live(true).unwrap();
        let handle = lnf.lnf1_handles[&1].clone();
        let before = std::sync::Arc::strong_count(&handle);
        let _offline = lnf.compiled_graph_with_live(false).unwrap();
        assert_eq!(std::sync::Arc::strong_count(&handle), before);

        let kind = daw_engine::NativeKind::Piano;
        let mut native = studio_with(BuiltinInstrument::native(kind.bank(), "mda Piano", kind.default_values()));
        let _live = native.compiled_graph_with_live(true).unwrap();
        let handle = native.native_handles[&1].clone();
        let mut values = kind.default_values();
        values[0] = 0.123;
        handle.set_values(&values);
        let before = std::sync::Arc::strong_count(&handle);
        let _offline = native.compiled_graph_with_live(false).unwrap();
        assert_eq!(std::sync::Arc::strong_count(&handle), before);
        assert_eq!(handle.get(0), 0.123);

        let mut sampler = studio_with(BuiltinInstrument::sampler(SamplerState::default()));
        let _live = sampler.compiled_graph_with_live(true).unwrap();
        let handle = sampler.sampler_handles[&1].clone();
        let mut params = handle.params();
        params.gain = 0.123;
        handle.set_params(params);
        let before = std::sync::Arc::strong_count(&handle);
        let _offline = sampler.compiled_graph_with_live(false).unwrap();
        assert_eq!(std::sync::Arc::strong_count(&handle), before);
        assert_eq!(handle.params().gain, 0.123);

        let mut drum = studio_with(BuiltinInstrument::drum_rack(daw_core::DrumRackState::default()));
        let _live = drum.compiled_graph_with_live(true).unwrap();
        let handle = drum.drum_rack_handles[&1].clone();
        let mut params = handle.params();
        params.pads[0].gain = 0.123;
        handle.set_params(params);
        let before = std::sync::Arc::strong_count(&handle);
        let _offline = drum.compiled_graph_with_live(false).unwrap();
        assert_eq!(std::sync::Arc::strong_count(&handle), before);
        assert_eq!(handle.params().pads[0].gain, 0.123);
    }

    #[test]
    fn offline_multisampler_does_not_share_the_live_handle() {
        let sfz = SampleRef::File { path: "isolated-fixture.sfz".into() };
        let state = MultiSamplerState { sfz: Some(sfz.clone()), ..Default::default() };
        let mut studio = studio_with(BuiltinInstrument::multisampler(state));
        studio.multi_samples.slots.insert(sfz, MultiSlot::Ready(std::sync::Arc::new(MultiSampleSet::default())));
        let _live = studio.compiled_graph_with_live(true).unwrap();
        let handle = studio.multi_handles[&1].clone();
        let before = std::sync::Arc::strong_count(&handle);
        let _offline = studio.compiled_graph_with_live(false).unwrap();
        assert_eq!(std::sync::Arc::strong_count(&handle), before);
    }
}
