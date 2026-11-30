//! Saved state for the native MULTI-SAMPLER device, which plays an SFZ
//! multisample instrument (usually one from a factory content pack).
//!
//! Data only; `daw-engine` parses the SFZ, decodes its samples off the audio
//! thread and builds realtime voices. Every field has a serde default.

use serde::{Deserialize, Serialize};

use crate::drum_rack::SampleRef;

/// Sentinel `BuiltinInstrument::bank` for the multisampler.
pub const MULTISAMPLER_BANK: &str = "multi-sampler";

fn one() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MultiSamplerState {
    /// The SFZ file (a `SampleRef::Content` or `SampleRef::File`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sfz: Option<SampleRef>,
    /// Display name, e.g. "Meta Piano".
    #[serde(default)]
    pub name: String,
    /// Output gain, linear 0..=2.
    #[serde(default = "one")]
    pub gain: f32,
    /// Transpose in semitones, -24..=24.
    #[serde(default)]
    pub tune_st: f32,
    /// Multiplies every region's release time, 0.1..=4.
    #[serde(default = "one")]
    pub release_scale: f32,
    /// Scales the instrument's own velocity response, 0..=1.
    #[serde(default = "one")]
    pub velocity_sens: f32,
}

impl Default for MultiSamplerState {
    fn default() -> Self {
        Self {
            sfz: None,
            name: String::new(),
            gain: 1.0,
            tune_st: 0.0,
            release_scale: 1.0,
            velocity_sens: 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multisampler_round_trips_and_defaults() {
        let state = MultiSamplerState {
            sfz: Some(SampleRef::Content {
                pack: "meta-piano".into(),
                path: "meta-piano.sfz".into(),
            }),
            name: "Meta Piano".into(),
            ..Default::default()
        };
        let text = serde_json::to_string(&state).unwrap();
        assert!(text.contains("\"type\":\"content\""));
        assert_eq!(
            serde_json::from_str::<MultiSamplerState>(&text).unwrap(),
            state
        );
        assert_eq!(
            serde_json::from_str::<MultiSamplerState>("{}").unwrap(),
            MultiSamplerState::default()
        );
    }
}
