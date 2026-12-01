// SPDX-License-Identifier: GPL-3.0-or-later
//! Addressable parameters (live edits, later automation).
//!
//! Every value a knob can change while the song plays has a [`ParamId`]:
//! the track, the device on that track (an effect's stable `uid`, the
//! instrument, or the mixer) and an index within that device. Built-in
//! effects use one fixed layout for every kind ([`EffectParam`]), so the
//! engine's lock-free parameter bank and this list agree on indices.

use crate::model::{BuiltinEffect, BuiltinEffectKind, Track, TrackKind};

/// Device number of a track's instrument in a [`ParamId`].
pub const INSTRUMENT_DEVICE: u64 = 0;
/// Device number of a track's mixer strip (volume, pan) in a [`ParamId`].
pub const MIXER_DEVICE: u64 = u64::MAX;

/// One automatable parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ParamId {
    pub track: u64,
    /// Effect uid, [`INSTRUMENT_DEVICE`] or [`MIXER_DEVICE`].
    pub device: u64,
    pub index: u16,
}

/// Name, range and default of one parameter, for automation and display.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamInfo {
    pub id: ParamId,
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

/// Mixer parameter indices.
pub const MIXER_VOLUME: u16 = 0;
pub const MIXER_PAN: u16 = 1;

/// Cells in an effect's parameter bank. Indices 0..8 are the EQ band gains.
pub const EFFECT_PARAM_COUNT: usize = 20;

/// Fixed slots of a built-in effect's parameters (shared by every kind; a
/// kind uses the slots [`effect_params`] lists for it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum EffectParam {
    /// Band gain in dB; band `n` is index `n` (0..8).
    Gain0 = 0,
    Wet = 8,
    Decay = 9,
    Tone = 10,
    Threshold = 11,
    Ratio = 12,
    Attack = 13,
    Release = 14,
    Makeup = 15,
    KeyGain = 16,
    KeyHpf = 17,
    /// 1.0 monitors the filtered key.
    KeyListen = 18,
}

impl EffectParam {
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// `(index, name, min, max)` of each parameter a kind exposes.
pub fn effect_params(kind: BuiltinEffectKind) -> &'static [(u16, &'static str, f32, f32)] {
    match kind {
        BuiltinEffectKind::Eq3 => &[
            (0, "Low", -24.0, 24.0),
            (1, "Mid", -24.0, 24.0),
            (2, "High", -24.0, 24.0),
        ],
        BuiltinEffectKind::Eq8 => &[
            (0, "45 Hz", -24.0, 24.0),
            (1, "90 Hz", -24.0, 24.0),
            (2, "180 Hz", -24.0, 24.0),
            (3, "350 Hz", -24.0, 24.0),
            (4, "700 Hz", -24.0, 24.0),
            (5, "1.4 kHz", -24.0, 24.0),
            (6, "3.2 kHz", -24.0, 24.0),
            (7, "9.5 kHz", -24.0, 24.0),
        ],
        BuiltinEffectKind::VocalReverb | BuiltinEffectKind::GuitarReverb => &[
            (8, "Mix", 0.0, 1.0),
            (9, "Decay", 0.2, 8.0),
            (10, "Damp", 0.0, 1.0),
        ],
        BuiltinEffectKind::Compressor => &[
            (11, "Threshold", -60.0, 0.0),
            (12, "Ratio", 1.0, 20.0),
            (13, "Attack", 0.1, 200.0),
            (14, "Release", 5.0, 2000.0),
            (15, "Makeup", 0.0, 24.0),
            (16, "Key gain", -24.0, 24.0),
            (17, "Key HPF", 0.0, 500.0),
            (18, "Listen", 0.0, 1.0),
        ],
    }
}

impl BuiltinEffect {
    /// Every live parameter in the fixed [`EffectParam`] layout.
    pub fn param_values(&self) -> [f32; EFFECT_PARAM_COUNT] {
        let mut values = [0.0; EFFECT_PARAM_COUNT];
        values[..8].copy_from_slice(&self.gains_db);
        values[EffectParam::Wet.index()] = self.wet;
        values[EffectParam::Decay.index()] = self.decay_s;
        values[EffectParam::Tone.index()] = self.tone;
        values[EffectParam::Threshold.index()] = self.threshold_db;
        values[EffectParam::Ratio.index()] = self.ratio;
        values[EffectParam::Attack.index()] = self.attack_ms;
        values[EffectParam::Release.index()] = self.release_ms;
        values[EffectParam::Makeup.index()] = self.makeup_db;
        if let Some(key) = &self.sidechain {
            values[EffectParam::KeyGain.index()] = key.key_gain_db;
            values[EffectParam::KeyHpf.index()] = key.hpf_hz;
            values[EffectParam::KeyListen.index()] = if key.listen { 1.0 } else { 0.0 };
        }
        values
    }

    /// What about this effect needs a graph rebuild when it changes: kind,
    /// identity, bypass and the sidechain source. Everything else is live.
    pub fn structure(&self) -> (u64, BuiltinEffectKind, bool, Option<u64>) {
        (
            self.uid,
            self.kind,
            self.enabled,
            self.sidechain.as_ref().map(|key| key.source_track),
        )
    }

    /// A copy with every live parameter at its default: two effects whose
    /// `without_live_params` are equal differ only in knob positions.
    pub fn without_live_params(&self) -> Self {
        let defaults = Self::new(self.kind);
        Self {
            uid: self.uid,
            kind: self.kind,
            enabled: self.enabled,
            sidechain: self
                .sidechain
                .as_ref()
                .map(|key| crate::SidechainConfig::new(key.source_track)),
            ..defaults
        }
    }
}

/// Every automatable parameter of `track`, mixer first, then the
/// instrument, then each effect in chain order.
pub fn track_params(track: &Track) -> Vec<ParamInfo> {
    let id = |device, index| ParamId {
        track: track.id,
        device,
        index,
    };
    let mut params = vec![
        ParamInfo {
            id: id(MIXER_DEVICE, MIXER_VOLUME),
            name: "Volume".into(),
            min: 0.0,
            max: 2.0,
            default: 1.0,
        },
        ParamInfo {
            id: id(MIXER_DEVICE, MIXER_PAN),
            name: "Pan".into(),
            min: -1.0,
            max: 1.0,
            default: 0.0,
        },
    ];
    if track.kind == TrackKind::Midi
        && let Some(instrument) = &track.instrument
    {
        // Native devices store normalized 0..=1 values; names live with the
        // engine's device specs.
        let count = instrument
            .native_params
            .as_ref()
            .map(Vec::len)
            .or(instrument.lnf1_params.map(|values| values.len()))
            .unwrap_or(0);
        let device = instrument
            .native_device()
            .map_or(instrument.bank.as_str(), |info| info.name);
        params.extend((0..count).map(|index| ParamInfo {
            id: id(INSTRUMENT_DEVICE, index as u16),
            name: format!("{device} {}", index + 1),
            min: 0.0,
            max: 1.0,
            default: 0.5,
        }));
    }
    for effect in &track.effects {
        let defaults = BuiltinEffect::new(effect.kind).param_values();
        params.extend(
            effect_params(effect.kind)
                .iter()
                .map(|&(index, name, min, max)| ParamInfo {
                    id: id(effect.uid, index),
                    name: format!("{} {name}", effect.kind.label()),
                    min,
                    max,
                    default: defaults[index as usize],
                }),
        );
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_param_reads_its_own_field_and_defaults_are_in_range() {
        for kind in [
            BuiltinEffectKind::Eq3,
            BuiltinEffectKind::Eq8,
            BuiltinEffectKind::VocalReverb,
            BuiltinEffectKind::GuitarReverb,
            BuiltinEffectKind::Compressor,
        ] {
            let effect = BuiltinEffect::new(kind);
            let values = effect.param_values();
            for &(index, _, min, max) in effect_params(kind) {
                let value = values[index as usize];
                assert!((min..=max).contains(&value), "{kind:?} {index} = {value}");
            }
        }
        let mut comp = BuiltinEffect::new(BuiltinEffectKind::Compressor);
        comp.makeup_db = 7.0;
        comp.sidechain = Some(crate::SidechainConfig {
            source_track: 4,
            hpf_hz: 120.0,
            listen: true,
            key_gain_db: -3.0,
        });
        let values = comp.param_values();
        assert_eq!(values[EffectParam::Makeup.index()], 7.0);
        assert_eq!(values[EffectParam::KeyHpf.index()], 120.0);
        assert_eq!(values[EffectParam::KeyListen.index()], 1.0);
        assert_eq!(values[EffectParam::KeyGain.index()], -3.0);
    }

    #[test]
    fn structure_ignores_knobs_but_not_identity_bypass_or_key_source() {
        let mut a = BuiltinEffect::new(BuiltinEffectKind::Compressor);
        a.sidechain = Some(crate::SidechainConfig::new(3));
        let mut b = a.clone();
        b.threshold_db = -40.0;
        b.sidechain.as_mut().unwrap().hpf_hz = 200.0;
        assert_eq!(a.structure(), b.structure());
        assert_eq!(a.without_live_params(), b.without_live_params());
        b.sidechain = Some(crate::SidechainConfig::new(5));
        assert_ne!(a.structure(), b.structure());
        b = a.clone();
        b.enabled = false;
        assert_ne!(a.without_live_params(), b.without_live_params());
    }

    #[test]
    fn track_params_lists_mixer_and_each_effect_by_uid() {
        let mut track = Track::new(9, "Pad", TrackKind::Midi);
        track
            .effects
            .push(BuiltinEffect::new(BuiltinEffectKind::Eq3));
        track
            .effects
            .push(BuiltinEffect::new(BuiltinEffectKind::VocalReverb));
        let params = track_params(&track);
        assert_eq!(params.len(), 2 + 3 + 3);
        assert_eq!(params[0].id.device, MIXER_DEVICE);
        assert_eq!(params[2].id.device, track.effects[0].uid);
        assert_eq!(params[5].id.device, track.effects[1].uid);
        assert_eq!(params[5].id.index, EffectParam::Wet as u16);
        assert!(
            params
                .iter()
                .all(|p| p.min <= p.default && p.default <= p.max)
        );
    }

    #[test]
    fn fresh_uids_are_unique_and_load_repairs_missing_and_duplicate_ids() {
        let a = BuiltinEffect::new(BuiltinEffectKind::Eq3);
        let b = BuiltinEffect::new(BuiltinEffectKind::Eq3);
        assert_ne!(a.uid, 0);
        assert_ne!(a.uid, b.uid);
        let mut project = crate::Project::new("Uids", crate::Tempo::default());
        let mut track = Track::new(1, "A", TrackKind::Audio);
        let mut old = BuiltinEffect::new(BuiltinEffectKind::Eq8);
        old.uid = 0;
        track.effects = vec![old, a.clone(), a.clone()];
        project.tracks.push(track);
        assert!(project.ensure_effect_uids());
        let uids: Vec<u64> = project.tracks[0].effects.iter().map(|e| e.uid).collect();
        assert!(uids.iter().all(|&uid| uid != 0));
        assert_eq!(uids[1], a.uid, "a unique id is kept");
        assert_ne!(uids[2], uids[1]);
        assert!(!project.ensure_effect_uids(), "idempotent");

        // An old file without uids loads with fresh ones.
        let mut json = serde_json::to_value(&project).unwrap();
        for effect in json["tracks"][0]["effects"].as_array_mut().unwrap() {
            effect.as_object_mut().unwrap().remove("uid");
        }
        let loaded =
            crate::load_project_bytes(serde_json::to_string(&json).unwrap().as_bytes()).unwrap();
        let uids: Vec<u64> = loaded.project.tracks[0]
            .effects
            .iter()
            .map(|e| e.uid)
            .collect();
        assert!(uids.iter().all(|&uid| uid != 0));
        assert_ne!(uids[0], uids[1]);
    }
}
