// Slate Studio built-in effects. Independent DSP code, original UI and
// algorithms using conventional biquad/schroeder building blocks.
// No dependency on third-party plugin binaries or proprietary audio assets.
use daw_core::model::{BuiltinEffect, BuiltinEffectKind};

use crate::graph::StereoFrame;
use crate::live_plugin::{LiveMidiMessage, LivePluginEffect};

/// Most built-in inserts a rack holds; also the number of key slots.
pub const KEY_SLOTS: usize = 8;

/// Sidechain key signals arriving at one graph node for this frame.
/// Slot `i` feeds the compressor at position `i` of the track's effect list;
/// bit `i` of `connected` says the graph routes a key there at all.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeyInputs {
    pub frames: [StereoFrame; KEY_SLOTS],
    pub connected: u8,
}

impl KeyInputs {
    #[inline]
    pub fn is_connected(&self, slot: usize) -> bool {
        slot < KEY_SLOTS && self.connected & (1 << slot) != 0
    }
}

#[derive(Debug, Default)]
pub struct EffectRack {
    units: Vec<EffectUnit>,
}

impl EffectRack {
    pub fn prepare(specs: &[BuiltinEffect], sample_rate: u32) -> Self {
        let units = specs
            .iter()
            .take(KEY_SLOTS)
            .enumerate()
            .filter(|(_, spec)| spec.enabled)
            .map(|(slot, spec)| match spec.kind {
                BuiltinEffectKind::Eq3 => EffectUnit::Eq3(Eq3::new(spec, sample_rate)),
                BuiltinEffectKind::Eq8 => EffectUnit::Eq8(Eq8::new(spec, sample_rate)),
                BuiltinEffectKind::VocalReverb | BuiltinEffectKind::GuitarReverb => {
                    EffectUnit::Reverb(Reverb::new(spec, sample_rate))
                }
                BuiltinEffectKind::Compressor => {
                    let mut comp = Compressor::new(spec, sample_rate);
                    comp.key = spec
                        .sidechain
                        .as_ref()
                        .map(|config| KeyPath::new(slot, config, sample_rate));
                    EffectUnit::Compressor(Box::new(comp))
                }
            })
            .collect();
        Self { units }
    }

    /// Connect an already-created, isolated CLAP realtime bridge after the
    /// built-in effects. This never loads a plug-in on the audio callback.
    pub fn add_live(&mut self, effect: LivePluginEffect) {
        self.units.push(EffectUnit::Live(Box::new(effect)));
    }

    #[inline]
    pub fn process(&mut self, input: StereoFrame) -> StereoFrame {
        self.units
            .iter_mut()
            .fold(input, |frame, unit| unit.process(frame))
    }

    /// Like [`Self::process`], but a compressor with a sidechain config whose
    /// slot is connected detects from that key instead of its own input.
    /// Compressors without a key, or whose source is missing, self-key.
    #[inline]
    pub fn process_keyed(&mut self, input: StereoFrame, keys: &KeyInputs) -> StereoFrame {
        self.units.iter_mut().fold(input, |frame, unit| match unit {
            EffectUnit::Compressor(comp) => comp.process_keyed(frame, keys),
            other => other.process(frame),
        })
    }

    /// Effect-list positions of compressors that want an external key.
    /// The graph compiler routes a key into each of these slots.
    pub fn key_slots(&self) -> impl Iterator<Item = usize> + '_ {
        self.units.iter().filter_map(|unit| match unit {
            EffectUnit::Compressor(comp) => comp.key.as_ref().map(|key| key.slot),
            _ => None,
        })
    }

    /// Loudest key level (linear peak, after key gain and HPF) reaching a
    /// keyed compressor since the last call, then restart. Realtime-safe.
    pub fn take_key_level(&mut self) -> f32 {
        let mut loudest = 0.0_f32;
        for unit in &mut self.units {
            if let EffectUnit::Compressor(comp) = unit
                && let Some(key) = comp.key.as_mut()
            {
                loudest = loudest.max(key.peak);
                key.peak = 0.0;
            }
        }
        loudest
    }

    pub fn note_on(&mut self, note: u8, velocity: u8) {
        self.live_midi(0, LiveMidiMessage::NoteOn(note, velocity));
    }

    pub fn note_off(&mut self, note: u8) {
        self.live_midi(0, LiveMidiMessage::NoteOff(note));
    }

    pub fn all_notes_off(&mut self) {
        self.live_midi(0, LiveMidiMessage::Panic);
    }

    pub fn live_midi(&mut self, channel: u8, message: LiveMidiMessage) {
        for unit in &mut self.units {
            if let EffectUnit::Live(plugin) = unit {
                plugin.midi(channel, message);
            }
        }
    }

    pub fn reset(&mut self) {
        for unit in &mut self.units {
            unit.reset();
        }
    }

    /// Deepest compressor gain reduction (positive dB) since the last call,
    /// then restart the measurement. 0 when the rack has no compressor.
    /// Realtime-safe: reads and clears plain fields.
    pub fn take_gain_reduction_db(&mut self) -> f32 {
        let mut deepest = 0.0_f32;
        for unit in &mut self.units {
            if let EffectUnit::Compressor(comp) = unit {
                deepest = deepest.max(comp.peak_reduction_db);
                comp.peak_reduction_db = 0.0;
            }
        }
        deepest
    }

    pub fn has_compressor(&self) -> bool {
        self.units
            .iter()
            .any(|unit| matches!(unit, EffectUnit::Compressor(_)))
    }
}

#[derive(Debug)]
enum EffectUnit {
    Eq3(Eq3),
    Eq8(Eq8),
    Reverb(Reverb),
    Compressor(Box<Compressor>),
    Live(Box<LivePluginEffect>),
}

impl EffectUnit {
    fn process(&mut self, frame: StereoFrame) -> StereoFrame {
        match self {
            Self::Eq3(eq) => eq.process(frame),
            Self::Eq8(eq) => eq.process(frame),
            Self::Reverb(reverb) => reverb.process(frame),
            Self::Compressor(comp) => comp.process(frame),
            Self::Live(plugin) => plugin.process(frame),
        }
    }
    fn reset(&mut self) {
        match self {
            Self::Eq3(eq) => eq.reset(),
            Self::Eq8(eq) => eq.reset(),
            Self::Reverb(reverb) => reverb.reset(),
            Self::Compressor(comp) => comp.reset(),
            Self::Live(plugin) => plugin.reset(),
        }
    }
}

fn db_to_amp(db: f32) -> f32 {
    10_f32.powf(db.clamp(-24.0, 24.0) / 20.0)
}

#[derive(Debug)]
struct Eq3 {
    low: [f32; 2],
    high_lp: [f32; 2],
    a_low: f32,
    a_high: f32,
    gains: [f32; 3],
}
impl Eq3 {
    fn new(spec: &BuiltinEffect, rate: u32) -> Self {
        let alpha = |freq: f32| {
            (1.0 - (-std::f32::consts::TAU * freq / rate.max(1) as f32).exp()).clamp(0.0, 1.0)
        };
        Self {
            low: [0.0; 2],
            high_lp: [0.0; 2],
            a_low: alpha(230.0),
            a_high: alpha(3200.0),
            gains: [
                db_to_amp(spec.gains_db[0]),
                db_to_amp(spec.gains_db[1]),
                db_to_amp(spec.gains_db[2]),
            ],
        }
    }
    fn process(&mut self, frame: StereoFrame) -> StereoFrame {
        let mut x = [frame.left, frame.right];
        for (ch, sample) in x.iter_mut().enumerate() {
            let v = *sample;
            self.low[ch] += self.a_low * (v - self.low[ch]);
            self.high_lp[ch] += self.a_high * (v - self.high_lp[ch]);
            let low = self.low[ch];
            let high = v - self.high_lp[ch];
            let mid = v - low - high;
            *sample = low * self.gains[0] + mid * self.gains[1] + high * self.gains[2];
        }
        StereoFrame {
            left: x[0],
            right: x[1],
        }
    }
    fn reset(&mut self) {
        self.low = [0.0; 2];
        self.high_lp = [0.0; 2];
    }
}

#[derive(Clone, Copy, Debug)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: [f32; 2],
    z2: [f32; 2],
}
impl Biquad {
    /// RBJ parametric bell in transposed direct-form II.
    fn peaking(freq: f32, q: f32, db: f32, rate: u32) -> Self {
        let w = std::f32::consts::TAU * freq.min(rate as f32 * 0.45) / rate.max(1) as f32;
        let alpha = w.sin() / (2.0 * q.max(0.1));
        let a = 10_f32.powf(db.clamp(-24.0, 24.0) / 40.0);
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * w.cos()) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * w.cos()) / a0,
            a2: (1.0 - alpha / a) / a0,
            z1: [0.0; 2],
            z2: [0.0; 2],
        }
    }
    /// RBJ second-order high-pass (Butterworth Q) for the sidechain key.
    fn highpass(freq: f32, rate: u32) -> Self {
        let w = std::f32::consts::TAU * freq.min(rate as f32 * 0.45) / rate.max(1) as f32;
        let alpha = w.sin() / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let cos = w.cos();
        let a0 = 1.0 + alpha;
        Self {
            b0: (1.0 + cos) / 2.0 / a0,
            b1: -(1.0 + cos) / a0,
            b2: (1.0 + cos) / 2.0 / a0,
            a1: (-2.0 * cos) / a0,
            a2: (1.0 - alpha) / a0,
            z1: [0.0; 2],
            z2: [0.0; 2],
        }
    }

    #[inline]
    fn run(&mut self, input: f32, channel: usize) -> f32 {
        let output = self.b0 * input + self.z1[channel];
        self.z1[channel] = self.b1 * input - self.a1 * output + self.z2[channel];
        self.z2[channel] = self.b2 * input - self.a2 * output;
        // Protect downstream DSP against denormal slowdown.
        if self.z1[channel].abs() < 1e-20 {
            self.z1[channel] = 0.0;
        }
        if self.z2[channel].abs() < 1e-20 {
            self.z2[channel] = 0.0;
        }
        output
    }
    fn reset(&mut self) {
        self.z1 = [0.0; 2];
        self.z2 = [0.0; 2];
    }
}

pub const EQ8_HZ: [f32; 8] = [45.0, 90.0, 180.0, 350.0, 700.0, 1400.0, 3200.0, 9500.0];

/// Magnitude-response curve for the same eight biquad coefficients used by
/// the audio processor. Computed on the UI thread for drawing, never in DSP.
pub fn eq8_response_db(gains: &[f32; 8], frequency: f32, rate: u32) -> f32 {
    let w = std::f32::consts::TAU * frequency.min(rate as f32 * 0.45) / rate.max(1) as f32;
    let (s1, c1) = w.sin_cos();
    let (s2, c2) = (2.0 * w).sin_cos();
    let mut total = 0.0_f32;
    for (i, center) in EQ8_HZ.iter().enumerate() {
        if gains[i].abs() < 0.001 {
            continue;
        }
        let b = Biquad::peaking(*center, 1.1, gains[i], rate);
        let nr = b.b0 + b.b1 * c1 + b.b2 * c2;
        let ni = -b.b1 * s1 - b.b2 * s2;
        let dr = 1.0 + b.a1 * c1 + b.a2 * c2;
        let di = -b.a1 * s1 - b.a2 * s2;
        let energy = (nr * nr + ni * ni) / (dr * dr + di * di).max(1e-20);
        total += 10.0 * energy.max(1e-20).log10();
    }
    total.clamp(-96.0, 96.0)
}

#[derive(Debug)]
struct Eq8 {
    bands: [Biquad; 8],
}
impl Eq8 {
    fn new(spec: &BuiltinEffect, rate: u32) -> Self {
        Self {
            bands: std::array::from_fn(|i| Biquad::peaking(EQ8_HZ[i], 1.1, spec.gains_db[i], rate)),
        }
    }
    fn process(&mut self, frame: StereoFrame) -> StereoFrame {
        let mut left = frame.left;
        let mut right = frame.right;
        for band in &mut self.bands {
            left = band.run(left, 0);
            right = band.run(right, 1);
        }
        StereoFrame { left, right }
    }
    fn reset(&mut self) {
        for band in &mut self.bands {
            band.reset();
        }
    }
}

#[derive(Debug)]
struct Comb {
    buffer: Vec<f32>,
    cursor: usize,
    feedback: f32,
    damping: f32,
    filtered: f32,
}
impl Comb {
    fn new(delay_seconds: f32, rate: u32, decay_seconds: f32, damping: f32) -> Self {
        let samples = (delay_seconds * rate as f32).round().max(1.0) as usize;
        let feedback = 10.0_f32
            .powf(-3.0 * delay_seconds / decay_seconds.max(0.2))
            .clamp(0.0, 0.97);
        Self {
            buffer: vec![0.0; samples],
            cursor: 0,
            feedback,
            damping: damping.clamp(0.05, 0.95),
            filtered: 0.0,
        }
    }
    fn process(&mut self, input: f32) -> f32 {
        let out = self.buffer[self.cursor];
        self.filtered = out * (1.0 - self.damping) + self.filtered * self.damping;
        self.buffer[self.cursor] = input + self.filtered * self.feedback;
        self.cursor = (self.cursor + 1) % self.buffer.len();
        if self.filtered.abs() < 1e-20 {
            self.filtered = 0.0;
        }
        out
    }
    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.filtered = 0.0;
        self.cursor = 0;
    }
}

#[derive(Debug)]
struct Reverb {
    lines: [Comb; 8],
    wet: f32,
}
impl Reverb {
    fn new(spec: &BuiltinEffect, rate: u32) -> Self {
        let guitar = spec.kind == BuiltinEffectKind::GuitarReverb;
        let base = if guitar {
            [0.031, 0.037, 0.041, 0.044]
        } else {
            [0.029, 0.033, 0.039, 0.043]
        };
        let decay = spec.decay_s.clamp(0.2, 8.0);
        let damping = spec.tone.clamp(0.0, 1.0) * 0.75 + 0.1;
        Self {
            lines: std::array::from_fn(|i| {
                Comb::new(
                    base[i % 4] + if i >= 4 { 0.0017 } else { 0.0 },
                    rate,
                    decay,
                    damping,
                )
            }),
            wet: spec.wet.clamp(0.0, 1.0),
        }
    }
    fn process(&mut self, frame: StereoFrame) -> StereoFrame {
        let mut left = 0.0;
        let mut right = 0.0;
        for i in 0..4 {
            left += self.lines[i].process(frame.left);
            right += self.lines[i + 4].process(frame.right);
        }
        // Parallel filtered combs; normalize so a dense tail can't explode.
        let w = self.wet;
        StereoFrame {
            left: frame.left * (1.0 - w) + left * (w * 0.25),
            right: frame.right * (1.0 - w) + right * (w * 0.25),
        }
    }
    fn reset(&mut self) {
        for line in &mut self.lines {
            line.reset();
        }
    }
}

/// Static gain computer shared by the DSP and the UI's transfer-curve drawing.
/// Returns gain reduction in positive dB for an input level in dBFS, with a
/// 6 dB soft knee centred on the threshold.
pub fn compressor_reduction_db(input_db: f32, threshold_db: f32, ratio: f32) -> f32 {
    const KNEE_DB: f32 = 6.0;
    let slope = 1.0 - 1.0 / ratio.max(1.0);
    let over = input_db - threshold_db;
    if over <= -KNEE_DB / 2.0 {
        0.0
    } else if over >= KNEE_DB / 2.0 {
        over * slope
    } else {
        let x = over + KNEE_DB / 2.0;
        slope * x * x / (2.0 * KNEE_DB)
    }
}

/// Clamp compressor parameters to the ranges the device exposes.
pub fn compressor_settings(spec: &BuiltinEffect) -> (f32, f32, f32, f32, f32) {
    (
        finite_or(spec.threshold_db, -18.0).clamp(-60.0, 0.0),
        finite_or(spec.ratio, 4.0).clamp(1.0, 20.0),
        finite_or(spec.attack_ms, 10.0).clamp(0.1, 200.0),
        finite_or(spec.release_ms, 120.0).clamp(5.0, 2000.0),
        finite_or(spec.makeup_db, 0.0).clamp(0.0, 24.0),
    )
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

/// Feed-forward stereo-linked peak compressor. The detector follows the
/// louder channel so the stereo image does not shift under reduction.
#[derive(Debug)]
struct Compressor {
    threshold_db: f32,
    ratio: f32,
    attack: f32,
    release: f32,
    makeup: f32,
    /// Smoothed gain reduction in positive dB.
    reduction_db: f32,
    /// Deepest reduction since the meter last read it.
    peak_reduction_db: f32,
    /// External key path; `None` keeps the original self-keyed behaviour.
    key: Option<KeyPath>,
}

/// Peak hold long enough to bridge the gap between half-cycles of a ~33 Hz
/// kick fundamental, so the detector does not ripple on low keys.
const KEY_HOLD_MS: f32 = 15.0;
/// Fall of the held key level once the hold expires (time constant).
const KEY_FALL_MS: f32 = 30.0;

/// Sidechain key conditioning and level detection for one compressor:
/// key gain -> optional 12 dB/oct high-pass -> stereo-linked rectifier ->
/// peak hold with a branching one-pole fall. The compressor's own
/// attack/release ballistics then smooth the gain, as on the self key.
#[derive(Debug)]
struct KeyPath {
    slot: usize,
    gain: f32,
    hpf: Option<Biquad>,
    listen: bool,
    hold_samples: u32,
    hold_left: u32,
    fall: f32,
    held: f32,
    /// Loudest conditioned key since the meter last read it.
    peak: f32,
}

impl KeyPath {
    fn new(slot: usize, config: &daw_core::SidechainConfig, rate: u32) -> Self {
        let rate_f = rate.max(1) as f32;
        let hpf_hz = finite_or(config.hpf_hz, 0.0);
        Self {
            slot,
            gain: 10_f32.powf(finite_or(config.key_gain_db, 0.0).clamp(-24.0, 24.0) / 20.0),
            hpf: (hpf_hz >= 1.0).then(|| Biquad::highpass(hpf_hz.clamp(30.0, 500.0), rate)),
            listen: config.listen,
            hold_samples: (KEY_HOLD_MS * 0.001 * rate_f).round() as u32,
            hold_left: 0,
            fall: (-1.0 / (KEY_FALL_MS * 0.001 * rate_f)).exp(),
            held: 0.0,
            peak: 0.0,
        }
    }

    /// Condition one key frame; returns it (for LISTEN) and its detector level.
    #[inline]
    fn condition(&mut self, key: StereoFrame) -> (StereoFrame, f32) {
        let mut key = key.scaled(self.gain);
        if let Some(hpf) = self.hpf.as_mut() {
            key = StereoFrame {
                left: hpf.run(key.left, 0),
                right: hpf.run(key.right, 1),
            };
        }
        let level = key.left.abs().max(key.right.abs());
        let level = if level.is_finite() { level } else { 0.0 };
        self.peak = self.peak.max(level);
        if level >= self.held {
            self.held = level;
            self.hold_left = self.hold_samples;
        } else if self.hold_left > 0 {
            self.hold_left -= 1;
        } else {
            // Branching follower (rise instantly, fall exponentially).
            self.held = level + (self.held - level) * self.fall;
            if self.held < 1e-9 {
                self.held = 0.0;
            }
        }
        (key, self.held)
    }

    fn reset(&mut self) {
        if let Some(hpf) = self.hpf.as_mut() {
            hpf.reset();
        }
        self.hold_left = 0;
        self.held = 0.0;
        self.peak = 0.0;
    }
}

impl Compressor {
    fn new(spec: &BuiltinEffect, rate: u32) -> Self {
        let (threshold_db, ratio, attack_ms, release_ms, makeup_db) = compressor_settings(spec);
        let coefficient = |ms: f32| {
            (-1.0 / (ms * 0.001 * rate.max(1) as f32))
                .exp()
                .clamp(0.0, 0.999_999)
        };
        Self {
            threshold_db,
            ratio,
            attack: coefficient(attack_ms),
            release: coefficient(release_ms),
            makeup: 10_f32.powf(makeup_db / 20.0),
            reduction_db: 0.0,
            peak_reduction_db: 0.0,
            key: None,
        }
    }

    #[inline]
    fn process(&mut self, frame: StereoFrame) -> StereoFrame {
        let level = frame.left.abs().max(frame.right.abs());
        self.apply(frame, level)
    }

    #[inline]
    fn process_keyed(&mut self, frame: StereoFrame, keys: &KeyInputs) -> StereoFrame {
        let Some(key) = self.key.as_mut() else {
            return self.process(frame);
        };
        if !keys.is_connected(key.slot) {
            // Source track missing or not routable: behave as a plain COMP.
            return self.process(frame);
        }
        let (conditioned, level) = key.condition(keys.frames[key.slot]);
        let listen = key.listen;
        let out = self.apply(frame, level);
        if listen { conditioned } else { out }
    }

    /// Gain computer and ballistics for one detector level (linear peak).
    #[inline]
    fn apply(&mut self, frame: StereoFrame, level: f32) -> StereoFrame {
        let input_db = if level > 1e-6 {
            20.0 * level.log10()
        } else {
            -120.0
        };
        let target = compressor_reduction_db(input_db, self.threshold_db, self.ratio);
        let coefficient = if target > self.reduction_db {
            self.attack
        } else {
            self.release
        };
        self.reduction_db = target + (self.reduction_db - target) * coefficient;
        if self.reduction_db < 1e-6 {
            self.reduction_db = 0.0;
        }
        self.peak_reduction_db = self.peak_reduction_db.max(self.reduction_db);
        let gain = if self.reduction_db > 0.0 {
            10_f32.powf(-self.reduction_db / 20.0) * self.makeup
        } else {
            self.makeup
        };
        frame.scaled(gain)
    }

    fn reset(&mut self) {
        self.reduction_db = 0.0;
        self.peak_reduction_db = 0.0;
        if let Some(key) = self.key.as_mut() {
            key.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spec(kind: BuiltinEffectKind) -> BuiltinEffect {
        BuiltinEffect::new(kind)
    }
    #[test]
    fn eq_flat_is_transparent_and_bass_gain_is_real() {
        for kind in [BuiltinEffectKind::Eq3, BuiltinEffectKind::Eq8] {
            let mut flat = EffectRack::prepare(&[spec(kind)], 48_000);
            for i in 0..200 {
                let x = ((i as f32) * 0.1).sin() * 0.3;
                let y = flat.process(StereoFrame { left: x, right: -x });
                assert!((y.left - x).abs() < 0.0001, "flat response {kind:?} at {i}");
            }
            let mut boosted = spec(kind);
            boosted.gains_db[0] = 12.0;
            let mut rack = EffectRack::prepare(&[boosted], 48_000);
            let mut sum = 0.0;
            let mut original = 0.0;
            for i in 0..10_000 {
                let x = (std::f32::consts::TAU * 55.0 * i as f32 / 48_000.0).sin() * 0.1;
                if i > 3000 {
                    original += x * x;
                }
                let y = rack.process(StereoFrame { left: x, right: x }).left;
                if i > 3000 {
                    sum += y * y;
                }
            }
            assert!(
                sum > original * 1.1,
                "boost must change actual audio {kind:?}"
            );
        }
    }
    #[test]
    fn eq8_displayed_response_matches_the_real_filter_center_gain() {
        let mut db = [0.0_f32; 8];
        assert!(eq8_response_db(&db, 700.0, 48_000).abs() < 0.0001);
        db[4] = 12.0;
        assert!((eq8_response_db(&db, 700.0, 48_000) - 12.0).abs() < 0.05);
        db[4] = -9.5;
        assert!((eq8_response_db(&db, 700.0, 48_000) + 9.5).abs() < 0.05);
    }

    fn sine_rms(rack: &mut EffectRack, amplitude: f32, frames: usize) -> f32 {
        let mut sum = 0.0;
        let mut counted = 0;
        for i in 0..frames {
            let x = (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin() * amplitude;
            let y = rack.process(StereoFrame { left: x, right: x }).left;
            if i > frames / 2 {
                sum += y * y;
                counted += 1;
            }
        }
        (sum / counted as f32).sqrt()
    }

    #[test]
    fn compressor_reduces_loud_signal_by_the_ratio_and_meters_it() {
        let mut settings = spec(BuiltinEffectKind::Compressor);
        settings.threshold_db = -20.0;
        settings.ratio = 4.0;
        settings.attack_ms = 1.0;
        settings.release_ms = 50.0;
        let mut rack = EffectRack::prepare(&[settings.clone()], 48_000);
        assert!(rack.has_compressor());
        // A 0 dBFS peak sine is 20 dB over: 4:1 leaves 5 dB over, so ~15 dB GR.
        let out = sine_rms(&mut rack, 1.0, 48_000);
        let input_rms = 1.0 / 2_f32.sqrt();
        let reduction = 20.0 * (input_rms / out).log10();
        assert!(
            (12.0..17.0).contains(&reduction),
            "expected about 15 dB of reduction, got {reduction}"
        );
        let metered = rack.take_gain_reduction_db();
        assert!((14.0..16.0).contains(&metered), "meter read {metered}");
        assert_eq!(rack.take_gain_reduction_db(), 0.0, "meter restarts");

        // Quiet material below the knee passes untouched.
        let mut quiet = EffectRack::prepare(&[settings.clone()], 48_000);
        let out = sine_rms(&mut quiet, 0.01, 20_000);
        assert!((out - 0.01 / 2_f32.sqrt()).abs() < 1e-4);
        assert_eq!(quiet.take_gain_reduction_db(), 0.0);

        // Makeup gain is applied after reduction.
        settings.makeup_db = 6.0;
        let mut made_up = EffectRack::prepare(&[settings], 48_000);
        let out = sine_rms(&mut made_up, 0.01, 20_000);
        assert!((out / (0.01 / 2_f32.sqrt()) - 10_f32.powf(6.0 / 20.0)).abs() < 0.01);
    }

    #[test]
    fn compressor_gain_computer_has_a_soft_knee_and_rejects_bad_settings() {
        assert_eq!(compressor_reduction_db(-40.0, -20.0, 4.0), 0.0);
        assert!((compressor_reduction_db(0.0, -20.0, 4.0) - 15.0).abs() < 1e-4);
        let at_threshold = compressor_reduction_db(-20.0, -20.0, 4.0);
        assert!(at_threshold > 0.0 && at_threshold < 1.0);
        assert_eq!(compressor_reduction_db(0.0, -20.0, 1.0), 0.0);
        let mut broken = spec(BuiltinEffectKind::Compressor);
        broken.ratio = f32::NAN;
        broken.attack_ms = -5.0;
        broken.threshold_db = f32::INFINITY;
        let (threshold, ratio, attack, _, _) = compressor_settings(&broken);
        assert_eq!((threshold, ratio), (-18.0, 4.0));
        assert!(attack > 0.0);
        let mut rack = EffectRack::prepare(&[broken], 48_000);
        for _ in 0..1000 {
            assert!(
                rack.process(StereoFrame {
                    left: 0.9,
                    right: -0.9
                })
                .left
                .is_finite()
            );
        }
    }

    fn keyed_comp(config: daw_core::SidechainConfig) -> BuiltinEffect {
        let mut comp = spec(BuiltinEffectKind::Compressor);
        comp.threshold_db = -30.0;
        comp.ratio = 8.0;
        comp.attack_ms = 1.0;
        comp.release_ms = 80.0;
        comp.sidechain = Some(config);
        comp
    }

    fn sine(freq: f32, i: usize, amp: f32) -> f32 {
        (std::f32::consts::TAU * freq * i as f32 / 48_000.0).sin() * amp
    }

    fn connected(frame: StereoFrame) -> KeyInputs {
        let mut keys = KeyInputs::default();
        keys.frames[0] = frame;
        keys.connected = 1;
        keys
    }

    #[test]
    fn external_key_ducks_a_quiet_pad_that_would_not_self_compress() {
        let config = daw_core::SidechainConfig::new(7);
        let mut rack = EffectRack::prepare(&[keyed_comp(config)], 48_000);
        assert_eq!(rack.key_slots().collect::<Vec<_>>(), vec![0]);
        let mut ducked = 0.0;
        let mut dry = 0.0;
        for i in 0..24_000 {
            let pad = sine(330.0, i, 0.02);
            let key = sine(55.0, i, 0.9);
            let out = rack.process_keyed(
                StereoFrame {
                    left: pad,
                    right: pad,
                },
                &connected(StereoFrame {
                    left: key,
                    right: key,
                }),
            );
            if i > 12_000 {
                ducked += out.left * out.left;
                dry += pad * pad;
            }
        }
        let reduction_db = 10.0 * (dry / ducked).log10();
        assert!(reduction_db > 20.0, "pad ducked by only {reduction_db} dB");
        assert!(rack.take_key_level() > 0.8);
        assert!(rack.take_gain_reduction_db() > 20.0);
        assert_eq!(rack.take_key_level(), 0.0, "key meter restarts");
    }

    #[test]
    fn unkeyed_and_disconnected_compressors_are_bit_identical_to_the_self_key() {
        let mut plain = spec(BuiltinEffectKind::Compressor);
        plain.threshold_db = -24.0;
        let mut keyed = plain.clone();
        keyed.sidechain = Some(daw_core::SidechainConfig {
            source_track: 3,
            hpf_hz: 200.0,
            listen: true,
            key_gain_db: 12.0,
        });
        let mut reference = EffectRack::prepare(&[plain.clone()], 48_000);
        let mut via_keyed_path = EffectRack::prepare(&[plain], 48_000);
        let mut missing_source = EffectRack::prepare(&[keyed], 48_000);
        let loud_key = StereoFrame {
            left: 1.0,
            right: 1.0,
        };
        let mut disconnected = connected(loud_key);
        disconnected.connected = 0;
        for i in 0..20_000 {
            let x = sine(110.0, i, 0.8);
            let frame = StereoFrame {
                left: x,
                right: -x * 0.5,
            };
            let expected = reference.process(frame);
            // A COMP without a key config ignores whatever key arrives.
            assert_eq!(
                via_keyed_path.process_keyed(frame, &connected(loud_key)),
                expected
            );
            // A key config whose source is missing falls back to the self key.
            assert_eq!(missing_source.process_keyed(frame, &disconnected), expected);
        }
    }

    #[test]
    fn listen_monitors_the_filtered_key_and_hpf_removes_low_key_energy() {
        let mut config = daw_core::SidechainConfig::new(1);
        config.listen = true;
        let mut rack = EffectRack::prepare(&[keyed_comp(config.clone())], 48_000);
        let out = rack.process_keyed(
            StereoFrame {
                left: 0.1,
                right: 0.1,
            },
            &connected(StereoFrame {
                left: 0.4,
                right: -0.3,
            }),
        );
        assert_eq!(
            out,
            StereoFrame {
                left: 0.4,
                right: -0.3
            }
        );

        // A 40 Hz key through a 500 Hz high-pass barely reaches the detector.
        let ducking = |hpf_hz: f32| {
            let mut config = daw_core::SidechainConfig::new(1);
            config.hpf_hz = hpf_hz;
            let mut rack = EffectRack::prepare(&[keyed_comp(config)], 48_000);
            for i in 0..24_000 {
                let key = sine(40.0, i, 0.5);
                rack.process_keyed(
                    StereoFrame {
                        left: 0.01,
                        right: 0.01,
                    },
                    &connected(StereoFrame {
                        left: key,
                        right: key,
                    }),
                );
            }
            rack.take_gain_reduction_db()
        };
        let open = ducking(0.0);
        let filtered = ducking(500.0);
        assert!(open > 15.0, "open key {open}");
        assert!(filtered < open - 12.0, "HPF left {filtered} dB of {open}");

        // Key gain lifts a quiet key over the threshold.
        let mut quiet = daw_core::SidechainConfig::new(1);
        quiet.key_gain_db = 0.0;
        let mut boosted = quiet.clone();
        boosted.key_gain_db = 18.0;
        let reduction = |config: daw_core::SidechainConfig| {
            let mut rack = EffectRack::prepare(&[keyed_comp(config)], 48_000);
            for _ in 0..4_800 {
                rack.process_keyed(
                    StereoFrame::ZERO,
                    &connected(StereoFrame {
                        left: 0.03,
                        right: 0.03,
                    }),
                );
            }
            rack.take_gain_reduction_db()
        };
        assert!(reduction(boosted) > reduction(quiet) + 10.0);
    }

    #[test]
    fn low_frequency_key_gives_smooth_gain_without_ripple() {
        // A steady 45 Hz kick-like key: once settled, gain reduction must hold
        // still between half-cycles instead of pumping at the key frequency.
        let mut rack =
            EffectRack::prepare(&[keyed_comp(daw_core::SidechainConfig::new(1))], 48_000);
        let mut gains = Vec::new();
        for i in 0..48_000 {
            let key = sine(45.0, i, 0.8);
            let out = rack.process_keyed(
                StereoFrame {
                    left: 0.01,
                    right: 0.01,
                },
                &connected(StereoFrame {
                    left: key,
                    right: key,
                }),
            );
            if i > 24_000 {
                gains.push(20.0 * (out.left / 0.01).log10());
            }
        }
        let max = gains.iter().copied().fold(f32::MIN, f32::max);
        let min = gains.iter().copied().fold(f32::MAX, f32::min);
        assert!(max < -15.0, "should be ducking, gain {max} dB");
        assert!(max - min < 0.05, "gain ripple {} dB", max - min);

        // When the key stops, gain recovers monotonically (no steps or bounce).
        let mut previous = f32::MIN;
        for _ in 0..48_000 {
            let out = rack.process_keyed(
                StereoFrame {
                    left: 0.01,
                    right: 0.01,
                },
                &connected(StereoFrame::ZERO),
            );
            assert!(
                out.left >= previous - 1e-7,
                "gain fell back while releasing"
            );
            assert!(
                out.left - previous.max(0.0) < 0.0005 || previous == f32::MIN,
                "step in release"
            );
            previous = out.left;
        }
        assert!(
            (previous - 0.01).abs() < 1e-4,
            "fully released to {previous}"
        );
    }

    #[test]
    fn reverb_has_wet_tail_and_reset_clears_it() {
        let mut rack = EffectRack::prepare(&[spec(BuiltinEffectKind::VocalReverb)], 48_000);
        let first = rack.process(StereoFrame {
            left: 1.0,
            right: 1.0,
        });
        assert!(first.left < 1.0);
        let mut tail = false;
        for _ in 0..6000 {
            let x = rack.process(StereoFrame::ZERO);
            if x.left.abs() > 0.00001 {
                tail = true;
            }
            assert!(x.left.is_finite());
        }
        assert!(tail);
        rack.reset();
        for _ in 0..1000 {
            assert_eq!(rack.process(StereoFrame::ZERO), StereoFrame::ZERO);
        }
    }
}
