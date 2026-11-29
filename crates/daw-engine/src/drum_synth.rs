//! Factory drum voices synthesized in memory, so the DRUM RACK can ship kits
//! with no sample files and no sample licensing.
//!
//! Contract used by the DRUM RACK (keep these signatures stable):
//! - [`factory_kits`] lists kits; each names up to 16 voices with their MIDI
//!   notes (GM drum map where it applies).
//! - [`render_factory_voice`] renders one voice to a stereo one-shot at the
//!   project sample rate. It allocates and must run off the audio thread.
//!
//! The built-in instruments work may replace the kits and voice bodies freely
//! as long as the two functions keep these signatures.

use crate::graph::StereoFrame;

/// A factory kit: a name plus `(voice name, MIDI note)` pairs in pad order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FactoryKit {
    pub name: &'static str,
    pub voices: &'static [(&'static str, u8)],
}

const INIT_KIT: FactoryKit = FactoryKit {
    name: "Init Kit",
    voices: &[
        ("Kick", 36),
        ("Rim", 37),
        ("Snare", 38),
        ("Clap", 39),
        ("Closed Hat", 42),
        ("Open Hat", 46),
    ],
};

const KITS: &[FactoryKit] = &[INIT_KIT];

/// Every factory kit, in Library order.
pub fn factory_kits() -> &'static [FactoryKit] {
    KITS
}

/// Render one factory voice. Returns `None` for an unknown kit or voice.
pub fn render_factory_voice(kit: &str, voice: &str, sample_rate: u32) -> Option<Vec<StereoFrame>> {
    let kit = KITS.iter().find(|candidate| candidate.name == kit)?;
    kit.voices.iter().find(|(name, _)| *name == voice)?;
    if sample_rate == 0 {
        return None;
    }
    let rate = sample_rate as f32;
    let seconds = |s: f32| (s * rate) as usize;
    let mut noise = Noise(0x2545_F491);
    let mono: Vec<f32> = match voice {
        "Kick" => (0..seconds(0.45))
            .scan(0.0_f32, |phase, i| {
                let t = i as f32 / rate;
                let freq = 45.0 + 110.0 * (-t * 28.0).exp();
                *phase += std::f32::consts::TAU * freq / rate;
                Some(phase.sin() * (-t * 7.0).exp() * 0.9)
            })
            .collect(),
        "Snare" => (0..seconds(0.25))
            .map(|i| {
                let t = i as f32 / rate;
                let body = (std::f32::consts::TAU * 185.0 * t).sin() * (-t * 30.0).exp();
                body * 0.4 + noise.next() * (-t * 18.0).exp() * 0.5
            })
            .collect(),
        "Rim" => (0..seconds(0.06))
            .map(|i| {
                let t = i as f32 / rate;
                (std::f32::consts::TAU * 1700.0 * t).sin() * (-t * 90.0).exp() * 0.6
            })
            .collect(),
        "Clap" => (0..seconds(0.3))
            .map(|i| {
                let t = i as f32 / rate;
                let burst = [0.0_f32, 0.011, 0.022]
                    .iter()
                    .map(|start| {
                        if t >= *start {
                            (-(t - start) * 160.0).exp()
                        } else {
                            0.0
                        }
                    })
                    .sum::<f32>();
                noise.next() * (burst + (-t * 14.0).exp() * 0.4) * 0.45
            })
            .collect(),
        "Closed Hat" | "Open Hat" => {
            let decay = if voice == "Open Hat" { 6.0 } else { 45.0 };
            let mut last = 0.0;
            (0..seconds(if voice == "Open Hat" { 0.6 } else { 0.12 }))
                .map(|i| {
                    let t = i as f32 / rate;
                    let n = noise.next();
                    // First-difference high-pass keeps the hat bright.
                    let bright = n - last;
                    last = n;
                    bright * (-t * decay).exp() * 0.35
                })
                .collect()
        }
        _ => return None,
    };
    Some(
        mono.into_iter()
            .map(|sample| StereoFrame {
                left: sample,
                right: sample,
            })
            .collect(),
    )
}

/// Small deterministic noise source so factory voices render identically.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_factory_voice_renders_finite_audible_audio() {
        for kit in factory_kits() {
            assert!(kit.voices.len() <= 16, "{}", kit.name);
            for (voice, note) in kit.voices {
                assert!(*note <= 127);
                let frames = render_factory_voice(kit.name, voice, 48_000).unwrap();
                assert!(!frames.is_empty(), "{voice}");
                let peak = frames
                    .iter()
                    .map(|f| f.left.abs().max(f.right.abs()))
                    .fold(0.0_f32, f32::max);
                assert!(peak > 0.05 && peak <= 1.0, "{voice} peak {peak}");
                assert!(frames.iter().all(|f| f.left.is_finite()));
            }
        }
        assert!(render_factory_voice("Init Kit", "Cowbell", 48_000).is_none());
        assert!(render_factory_voice("Nope", "Kick", 48_000).is_none());
    }
}
