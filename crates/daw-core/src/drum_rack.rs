//! Saved state for the native DRUM RACK and SAMPLER devices.
//!
//! These are data only. The audio engine turns them into realtime voices in
//! `daw-engine` and the UI edits them. Every field has a serde default so the
//! format can grow without breaking saved projects.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Sentinel `BuiltinInstrument::bank` for the 16-pad drum rack.
pub const DRUM_RACK_BANK: &str = "drum-rack";
/// Sentinel `BuiltinInstrument::bank` for the single-sample keyboard sampler.
pub const SAMPLER_BANK: &str = "sampler";

/// Number of pads in a drum rack (a 4 x 4 grid).
pub const DRUM_PADS: usize = 16;
/// MIDI note of pad 1 (C2 in Rusty's MIDI 60 = C4 naming; GM kick). Pads are chromatic.
pub const DRUM_FIRST_NOTE: u8 = 36;

/// Where a pad's or sampler's audio comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SampleRef {
    /// An audio file on disk, decoded off the audio thread.
    File { path: PathBuf },
    /// A voice synthesized in memory by `daw_engine::drum_synth` from a
    /// factory kit. No sample data is stored or bundled.
    Factory { kit: String, voice: String },
    /// A file inside an installed factory content pack, by pack id and the
    /// file's path relative to the pack folder. Resolved against the content
    /// root when loaded, so projects never store a machine-specific path.
    Content { pack: String, path: String },
}

impl SampleRef {
    pub fn label(&self) -> String {
        match self {
            Self::File { path } => path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string()),
            Self::Factory { voice, .. } => voice.clone(),
            Self::Content { path, .. } => std::path::Path::new(path)
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone()),
        }
    }

    /// The file this reference reads, if it is a file at all. Content refs
    /// resolve against the current content root.
    pub fn file_path(&self) -> Option<PathBuf> {
        match self {
            Self::File { path } => Some(path.clone()),
            Self::Factory { .. } => None,
            Self::Content { pack, path } => crate::content::resolve_content_path(pack, path),
        }
    }
}

fn unity() -> f32 {
    1.0
}

/// One drum pad.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrumPad {
    /// MIDI note that triggers this pad.
    pub note: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<SampleRef>,
    /// Linear gain, 0..=2.
    #[serde(default = "unity")]
    pub gain: f32,
    /// -1 (left) ..= 1 (right).
    #[serde(default)]
    pub pan: f32,
    /// Pitch in semitones, -24..=24.
    #[serde(default)]
    pub tune_st: f32,
    /// Amplitude decay time in seconds; 0 plays the whole sample.
    #[serde(default)]
    pub decay_s: f32,
    /// Pads sharing a choke group cut each other off (open/closed hats).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choke: Option<u8>,
    #[serde(default)]
    pub muted: bool,
}

impl DrumPad {
    pub fn empty(note: u8) -> Self {
        Self {
            note,
            sample: None,
            gain: 1.0,
            pan: 0.0,
            tune_st: 0.0,
            decay_s: 0.0,
            choke: None,
            muted: false,
        }
    }
}

/// Saved drum rack: 16 pads plus the factory kit it was loaded from, if any.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrumRackState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kit: Option<String>,
    pub pads: Vec<DrumPad>,
}

impl Default for DrumRackState {
    fn default() -> Self {
        Self {
            kit: None,
            pads: (0..DRUM_PADS)
                .map(|index| DrumPad::empty(DRUM_FIRST_NOTE + index as u8))
                .collect(),
        }
    }
}

impl DrumRackState {
    /// The pad a MIDI note triggers, if any.
    pub fn pad_for_note(&self, note: u8) -> Option<usize> {
        self.pads.iter().position(|pad| pad.note == note)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_rack_is_sixteen_chromatic_pads_from_c1() {
        let rack = DrumRackState::default();
        assert_eq!(rack.pads.len(), DRUM_PADS);
        assert_eq!(rack.pad_for_note(36), Some(0));
        assert_eq!(rack.pad_for_note(51), Some(15));
        assert_eq!(rack.pad_for_note(52), None);
    }

    #[test]
    fn pads_round_trip_with_file_and_factory_samples() {
        let mut rack = DrumRackState {
            kit: Some("Ember 808".into()),
            ..Default::default()
        };
        rack.pads[0].sample = Some(SampleRef::Factory {
            kit: "Ember 808".into(),
            voice: "Kick".into(),
        });
        rack.pads[1].sample = Some(SampleRef::File {
            path: "snare.wav".into(),
        });
        rack.pads[2].choke = Some(1);
        let text = serde_json::to_string(&rack).unwrap();
        assert_eq!(serde_json::from_str::<DrumRackState>(&text).unwrap(), rack);
        // Missing optional fields fall back to sensible defaults.
        let pad: DrumPad = serde_json::from_str(r#"{"note":40}"#).unwrap();
        assert_eq!(pad, DrumPad::empty(40));
    }
}
