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
