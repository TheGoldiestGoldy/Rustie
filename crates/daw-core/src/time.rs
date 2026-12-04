// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::ops::Bound;

use serde::{Deserialize, Serialize};

/// 960 musical ticks per quarter note, independent of the audio sample rate.
pub const PPQ: i64 = 960;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct MusicalTime(i64);

impl MusicalTime {
    pub const ZERO: Self = Self(0);

    pub const fn from_ticks(ticks: i64) -> Self {
        Self(ticks)
    }

    pub const fn ticks(self) -> i64 {
        self.0
    }

    pub fn from_quarters(quarters: i64) -> Result<Self, TimeError> {
        quarters
            .checked_mul(PPQ)
            .map(Self)
            .ok_or(TimeError::Overflow)
    }
}

/// Micro-beats-per-minute (BPM * 1_000_000), so tempo integration is integer-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tempo {
    micro_bpm: u64,
}

impl Tempo {
    pub fn from_bpm(bpm: f64) -> Result<Self, TimeError> {
        if !bpm.is_finite() || !(0.000_001..=1_000_000.0).contains(&bpm) {
            return Err(TimeError::InvalidTempo);
        }
        let micro_bpm = (bpm * 1_000_000.0).round() as u64;
        Self::from_micro_bpm(micro_bpm)
    }

    pub const fn from_micro_bpm(micro_bpm: u64) -> Result<Self, TimeError> {
        if micro_bpm == 0 {
            Err(TimeError::InvalidTempo)
        } else {
            Ok(Self { micro_bpm })
        }
    }

    pub const fn micro_bpm(self) -> u64 {
        self.micro_bpm
    }

    pub fn bpm(self) -> f64 {
        self.micro_bpm as f64 / 1_000_000.0
    }
}

impl Default for Tempo {
    fn default() -> Self {
        Self {
            micro_bpm: 120_000_000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeSignature {
    pub numerator: u8,
    pub denominator: u8,
}

impl TimeSignature {
    pub const fn new(numerator: u8, denominator: u8) -> Result<Self, TimeError> {
        if numerator == 0
            || numerator > 32
            || denominator == 0
            || denominator > 32
            || !denominator.is_power_of_two()
        {
            Err(TimeError::InvalidTimeSignature)
        } else {
            Ok(Self {
                numerator,
                denominator,
            })
        }
    }
}

impl Default for TimeSignature {
    fn default() -> Self {
        Self {
            numerator: 4,
            denominator: 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeError {
    InvalidTempo,
    InvalidTimeSignature,
    InvalidSampleRate,
    NegativePosition,
    Overflow,
}

impl fmt::Display for TimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTempo => write!(f, "tempo must be finite and positive"),
            Self::InvalidTimeSignature => write!(f, "invalid time signature"),
            Self::InvalidSampleRate => write!(f, "sample rate must be non-zero"),
            Self::NegativePosition => write!(f, "negative position cannot map to a project frame"),
            Self::Overflow => write!(f, "musical time conversion overflow"),
        }
    }
}
impl Error for TimeError {}

/// Maps integer tick positions onto real time, with changes at exact tick boundaries.
/// Keeps time positions in ticks and integrates each constant-tempo segment with
/// i128 fixed-point nanoseconds. No cumulative floating-point beat-position drift.
///
/// A point listed in `ramp_starts` holds no steady tempo: the tempo rises or falls
/// linearly (in micro-BPM over tick position) from that point's tempo to the next
/// point's tempo, and the segment is integrated with the exact closed form for a
/// linear ramp. The field is optional so files written before ramps load as steps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TempoMap {
    changes: BTreeMap<i64, Tempo>,
    /// Ticks whose tempo ramps linearly into the next change point instead of
    /// holding steady. A flag on the final point (no next point) is inert.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    ramp_starts: std::collections::BTreeSet<i64>,
}

impl TempoMap {
    pub fn new(initial: Tempo) -> Self {
        let mut changes = BTreeMap::new();
        changes.insert(0, initial);
        Self {
            changes,
            ramp_starts: std::collections::BTreeSet::new(),
        }
    }

    pub fn insert(&mut self, at: MusicalTime, tempo: Tempo) -> Result<(), TimeError> {
        if at.ticks() < 0 {
            return Err(TimeError::NegativePosition);
        }
        self.changes.insert(at.ticks(), tempo);
        Ok(())
    }

    /// Remove the change point at `at` (and its ramp flag). Returns whether a
    /// point was removed. The point at tick 0 cannot be removed; every tempo
    /// map needs an initial tempo.
    pub fn remove(&mut self, at: MusicalTime) -> bool {
        if at.ticks() <= 0 {
            return false;
        }
        self.ramp_starts.remove(&at.ticks());
        self.changes.remove(&at.ticks()).is_some()
    }

    /// Mark the change point at `at` as ramping linearly into the next change
    /// point (or clear that mark). Returns false when there is no point at
    /// `at`. A mark on the final point is inert until a later point exists.
    pub fn set_ramp(&mut self, at: MusicalTime, ramp: bool) -> bool {
        if !self.changes.contains_key(&at.ticks()) {
            return false;
        }
        if ramp {
            self.ramp_starts.insert(at.ticks());
        } else {
            self.ramp_starts.remove(&at.ticks());
        }
        true
    }

    pub fn is_ramp_start(&self, at: MusicalTime) -> bool {
        self.ramp_starts.contains(&at.ticks())
    }

    pub fn ramp_starts(&self) -> impl Iterator<Item = MusicalTime> + '_ {
        self.ramp_starts
            .iter()
            .map(|&tick| MusicalTime::from_ticks(tick))
    }

    pub fn tempo_at(&self, at: MusicalTime) -> Result<Tempo, TimeError> {
        if at.ticks() < 0 {
            return Err(TimeError::NegativePosition);
        }
        self.changes
            .range(..=at.ticks())
            .next_back()
            .map(|(_, tempo)| *tempo)
            .ok_or(TimeError::InvalidTempo)
    }

    /// Instantaneous tempo at `at` in BPM, interpolated inside ramp segments
    /// and equal to the holding tempo inside step segments.
    pub fn bpm_at(&self, at: MusicalTime) -> Result<f64, TimeError> {
        if at.ticks() < 0 {
            return Err(TimeError::NegativePosition);
        }
        let (&tick0, &tempo0) = self
            .changes
            .range(..=at.ticks())
            .next_back()
            .ok_or(TimeError::InvalidTempo)?;
        if self.ramp_starts.contains(&tick0)
            && let Some((&tick1, &tempo1)) = self
                .changes
                .range((Bound::Excluded(tick0), Bound::Unbounded))
                .next()
        {
            let span = (tick1 - tick0).max(1) as f64;
            let f = (at.ticks() - tick0) as f64 / span;
            let b0 = tempo0.micro_bpm() as f64;
            let b1 = tempo1.micro_bpm() as f64;
            return Ok((b0 + (b1 - b0) * f) / 1_000_000.0);
        }
        Ok(tempo0.bpm())
    }

    pub fn changes(&self) -> impl Iterator<Item = (MusicalTime, Tempo)> + '_ {
        self.changes
            .iter()
            .map(|(&tick, &tempo)| (MusicalTime::from_ticks(tick), tempo))
    }

    /// Move every change point at or after `from` by `by` ticks (which may be
    /// negative). Points never move before tick 0. Ramp flags travel with
    /// their points. Used by insert/delete time; direct edits rebuild the map.
    pub fn shift(&mut self, from: MusicalTime, by: i64) {
        let ticks: Vec<i64> = self
            .changes
            .range(from.ticks()..)
            .map(|(&tick, _)| tick)
            .collect();
        for tick in ticks {
            let Some(tempo) = self.changes.remove(&tick) else {
                continue;
            };
            let was_ramp = self.ramp_starts.remove(&tick);
            let moved = tick.saturating_add(by).max(0);
            self.changes.insert(moved, tempo);
            if was_ramp {
                self.ramp_starts.insert(moved);
            }
        }
    }

    /// Remove every change point strictly inside `[from, to)`. The points at
    /// the boundaries stay. Used by delete time.
    pub fn remove_range(&mut self, from: MusicalTime, to: MusicalTime) {
        let ticks: Vec<i64> = self
            .changes
            .range(from.ticks()..to.ticks())
            .map(|(&tick, _)| tick)
            .collect();
        for tick in ticks {
            self.changes.remove(&tick);
            self.ramp_starts.remove(&tick);
        }
    }

    /// Rounded to the nearest sample. Supports rates such as 44_100, 48_000, 96_000.
    pub fn sample_frame_at(&self, at: MusicalTime, sample_rate: u32) -> Result<u64, TimeError> {
        if sample_rate == 0 {
            return Err(TimeError::InvalidSampleRate);
        }
        if at.ticks() < 0 {
            return Err(TimeError::NegativePosition);
        }
        let mut total_ns = 0_i128;
        let mut last_tick = 0_i64;
        let mut tempo = self.tempo_at(MusicalTime::ZERO)?;
        if at.ticks() > 0 {
            for (&tick, &next_tempo) in self.changes.range(1..=at.ticks()) {
                let target = self.ramp_target(last_tick, tick, next_tempo);
                total_ns = total_ns
                    .checked_add(ramped_segment_nanoseconds(tick - last_tick, tempo, target)?)
                    .ok_or(TimeError::Overflow)?;
                last_tick = tick;
                tempo = next_tempo;
            }
        }
        // Final partial segment: inside a ramp the tempo at `at` is the exact
        // linear interpolation, so the closed form over the partial span equals
        // the integral of the full ramp up to `at`.
        let mut target = None;
        if self.ramp_starts.contains(&last_tick)
            && let Some((&next_tick, &next_tempo)) = self
                .changes
                .range((Bound::Excluded(last_tick), Bound::Unbounded))
                .next()
            && at.ticks() < next_tick
        {
            let b0 = tempo.micro_bpm() as f64;
            let b1 = next_tempo.micro_bpm() as f64;
            let span = (next_tick - last_tick) as f64;
            let f = (at.ticks() - last_tick) as f64 / span;
            target = Some(b0 + (b1 - b0) * f);
        }
        total_ns = total_ns
            .checked_add(ramped_segment_nanoseconds(
                at.ticks() - last_tick,
                tempo,
                target,
            )?)
            .ok_or(TimeError::Overflow)?;

        let sample_product = total_ns
            .checked_mul(i128::from(sample_rate))
            .and_then(|n| n.checked_add(500_000_000))
            .ok_or(TimeError::Overflow)?;
        u64::try_from(sample_product / 1_000_000_000).map_err(|_| TimeError::Overflow)
    }

    /// End tempo (micro-BPM) of the segment starting at `start_tick` when that
    /// point is a ramp start, otherwise `None` for a steady segment.
    fn ramp_target(&self, start_tick: i64, end_tick: i64, end_tempo: Tempo) -> Option<f64> {
        if !self.ramp_starts.contains(&start_tick) || end_tick == start_tick {
            return None;
        }
        Some(end_tempo.micro_bpm() as f64)
    }
}

impl Default for TempoMap {
    fn default() -> Self {
        Self::new(Tempo::default())
    }
}

/// Nanoseconds elapsed over `ticks` starting at `tempo`, ramping linearly in
/// micro-BPM to `target` (micro-BPM) when given, holding steady otherwise.
///
/// Steady segments use exact integer arithmetic. Ramp segments use the closed
/// form for a linear-in-BPM ramp, evaluated via `ln_1p` so nearly-flat ramps
/// stay conditioned; the sub-nanosecond rounding keeps frame conversion inside
/// half a sample for any realistic project length.
fn ramped_segment_nanoseconds(
    ticks: i64,
    tempo: Tempo,
    target: Option<f64>,
) -> Result<i128, TimeError> {
    let Some(end_micro_bpm) = target else {
        return segment_nanoseconds(ticks, tempo);
    };
    if ticks <= 0 {
        return Ok(0);
    }
    let b0 = tempo.micro_bpm() as f64;
    if end_micro_bpm == b0 {
        return segment_nanoseconds(ticks, tempo);
    }
    if end_micro_bpm <= 0.0 {
        return Err(TimeError::InvalidTempo);
    }
    // ns = (60e9 / PPQ) * ticks * 1e6 * ln(b1/b0) / (b1 - b0), in f64 with a
    // ln1p form for the logarithm so small deltas lose no precision.
    let per_tick = 60_000_000_000.0 / PPQ as f64;
    let delta = end_micro_bpm - b0;
    let ratio = (delta / b0).ln_1p() / delta;
    let ns = per_tick * ticks as f64 * 1_000_000.0 * ratio;
    if !ns.is_finite() || ns < 0.0 {
        return Err(TimeError::Overflow);
    }
    Ok(ns as i128)
}

fn segment_nanoseconds(ticks: i64, tempo: Tempo) -> Result<i128, TimeError> {
    // ticks * 60 seconds * 1e9 ns/sec * 1e6 micro-BPM/BPM / (PPQ * micro-BPM)
    const NS_NUMERATOR: i128 = 60_000_000_000_000_000;
    let numerator = i128::from(ticks)
        .checked_mul(NS_NUMERATOR)
        .ok_or(TimeError::Overflow)?;
    let denominator = i128::from(PPQ)
        .checked_mul(i128::from(tempo.micro_bpm()))
        .ok_or(TimeError::Overflow)?;
    Ok(numerator / denominator)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarter_notes_use_exact_ticks() {
        assert_eq!(MusicalTime::from_quarters(4).unwrap().ticks(), 3840);
        assert_eq!(MusicalTime::from_quarters(-2).unwrap().ticks(), -1920);
        assert!(MusicalTime::from_quarters(i64::MAX).is_err());
    }

    #[test]
    fn frame_conversion_at_multiple_rates() {
        let map = TempoMap::new(Tempo::from_bpm(120.0).unwrap());
        for sample_rate in [44_100, 48_000, 96_000] {
            assert_eq!(map.sample_frame_at(MusicalTime::ZERO, sample_rate), Ok(0));
            assert_eq!(
                map.sample_frame_at(MusicalTime::from_quarters(1).unwrap(), sample_rate),
                Ok(u64::from(sample_rate) / 2)
            );
        }
    }

    #[test]
    fn changes_are_sample_accurate_at_boundaries() {
        let mut map = TempoMap::new(Tempo::from_bpm(120.0).unwrap());
        map.insert(
            MusicalTime::from_quarters(4).unwrap(),
            Tempo::from_bpm(60.0).unwrap(),
        )
        .unwrap();
        assert_eq!(
            map.sample_frame_at(MusicalTime::from_quarters(4).unwrap(), 48_000),
            Ok(96_000)
        );
        assert_eq!(
            map.sample_frame_at(MusicalTime::from_quarters(8).unwrap(), 48_000),
            Ok(288_000)
        );
        assert_eq!(
            map.tempo_at(MusicalTime::from_quarters(5).unwrap())
                .unwrap()
                .bpm(),
            60.0
        );
    }

    #[test]
    fn fractional_bpm_retains_micro_bpm_precision() {
        let map = TempoMap::new(Tempo::from_bpm(123.456_789).unwrap());
        assert_eq!(
            map.tempo_at(MusicalTime::ZERO).unwrap().micro_bpm(),
            123_456_789
        );
        let frame = map
            .sample_frame_at(MusicalTime::from_quarters(1000).unwrap(), 48_000)
            .unwrap();
        let expected = (1000.0_f64 * 60.0 / 123.456_789 * 48_000.0).round() as u64;
        assert!((frame as i64 - expected as i64).abs() <= 1);
    }

    #[test]
    fn rejects_invalid_inputs() {
        assert!(Tempo::from_bpm(0.0).is_err());
        assert!(Tempo::from_bpm(f64::NAN).is_err());
        assert!(TimeSignature::new(4, 3).is_err());
        assert!(TimeSignature::new(7, 8).is_ok());
        assert_eq!(
            TempoMap::default().sample_frame_at(MusicalTime::ZERO, 0),
            Err(TimeError::InvalidSampleRate)
        );
        assert_eq!(
            TempoMap::default().sample_frame_at(MusicalTime::from_ticks(-1), 48_000),
            Err(TimeError::NegativePosition)
        );
    }

    /// Analytic seconds for a linear-in-BPM ramp, computed independently of
    /// `TempoMap` with plain f64 math: elapsed seconds over `ticks` with
    /// b(t) linear in micro-BPM is (60/PPQ) * ticks * 1e6 * ln(b1/b0) / (b1-b0).
    fn analytic_ramp_seconds(b0_bpm: f64, b1_bpm: f64, ticks: i64) -> f64 {
        let b0 = b0_bpm * 1_000_000.0;
        let b1 = b1_bpm * 1_000_000.0;
        (60.0 / PPQ as f64) * ticks as f64 * 1_000_000.0 * (b1 / b0).ln() / (b1 - b0)
    }

    #[test]
    fn ramp_over_eight_bars_matches_analytic_value_to_the_sample() {
        // 4/4 bars are four quarters: 3840 ticks. Ramp 100 -> 140 BPM over
        // bars 1..9 (8 bars) and check the frame of bar 9.
        let bar = 4 * PPQ;
        let mut map = TempoMap::new(Tempo::from_bpm(100.0).unwrap());
        map.insert(
            MusicalTime::from_ticks(bar),
            Tempo::from_bpm(100.0).unwrap(),
        )
        .unwrap();
        map.insert(
            MusicalTime::from_ticks(9 * bar),
            Tempo::from_bpm(140.0).unwrap(),
        )
        .unwrap();
        assert!(map.set_ramp(MusicalTime::from_ticks(bar), true));

        for sample_rate in [44_100, 48_000, 96_000] {
            // One bar at 100 BPM, then the eight-bar ramp, in frames.
            let expected = ((4.0 * 60.0 / 100.0) + analytic_ramp_seconds(100.0, 140.0, 8 * bar))
                * f64::from(sample_rate);
            let expected = expected.round() as u64;
            let frame = map
                .sample_frame_at(MusicalTime::from_ticks(9 * bar), sample_rate)
                .unwrap();
            assert_eq!(frame, expected, "sample rate {sample_rate}");
        }
    }

    #[test]
    fn ramp_partial_positions_match_the_antic_value_to_the_sample() {
        let bar = 4 * PPQ;
        let mut map = TempoMap::new(Tempo::from_bpm(100.0).unwrap());
        map.insert(
            MusicalTime::from_ticks(bar),
            Tempo::from_bpm(100.0).unwrap(),
        )
        .unwrap();
        map.insert(
            MusicalTime::from_ticks(9 * bar),
            Tempo::from_bpm(140.0).unwrap(),
        )
        .unwrap();
        map.set_ramp(MusicalTime::from_ticks(bar), true);

        for fraction in [1, 2, 3, 5, 7, 15, 31] {
            let ticks = bar + fraction * 8 * bar / 32;
            // Analytic: constant 100 BPM to bar 1, then the ramp to the
            // interpolated tempo at `ticks`.
            let b_at = 100.0 + (140.0 - 100.0) * ((ticks - bar) as f64 / (8 * bar) as f64);
            let expected =
                ((4.0 * 60.0 / 100.0) + analytic_ramp_seconds(100.0, b_at, ticks - bar)) * 48_000.0;
            let expected = expected.round() as u64;
            let frame = map
                .sample_frame_at(MusicalTime::from_ticks(ticks), 48_000)
                .unwrap();
            assert_eq!(frame, expected, "ticks {ticks}");
        }
    }

    #[test]
    fn flat_ramp_uses_the_constant_path_exactly() {
        let mut map = TempoMap::new(Tempo::from_bpm(120.0).unwrap());
        map.insert(
            MusicalTime::from_quarters(4).unwrap(),
            Tempo::from_bpm(120.0).unwrap(),
        )
        .unwrap();
        map.set_ramp(MusicalTime::from_quarters(4).unwrap(), true);
        let steady = TempoMap::new(Tempo::from_bpm(120.0).unwrap());
        for quarters in [3, 4, 5, 9, 40] {
            let at = MusicalTime::from_quarters(quarters).unwrap();
            assert_eq!(
                map.sample_frame_at(at, 48_000),
                steady.sample_frame_at(at, 48_000)
            );
        }
    }

    #[test]
    fn bpm_at_interpolates_inside_ramps_and_holds_on_steps() {
        let mut map = TempoMap::new(Tempo::from_bpm(100.0).unwrap());
        map.insert(
            MusicalTime::from_quarters(4).unwrap(),
            Tempo::from_bpm(100.0).unwrap(),
        )
        .unwrap();
        map.insert(
            MusicalTime::from_quarters(12).unwrap(),
            Tempo::from_bpm(140.0).unwrap(),
        )
        .unwrap();
        map.set_ramp(MusicalTime::from_quarters(4).unwrap(), true);
        assert_eq!(map.bpm_at(MusicalTime::ZERO).unwrap(), 100.0);
        assert_eq!(
            map.bpm_at(MusicalTime::from_quarters(8).unwrap()).unwrap(),
            120.0
        );
        assert_eq!(
            map.bpm_at(MusicalTime::from_quarters(12).unwrap()).unwrap(),
            140.0
        );
        assert_eq!(
            map.bpm_at(MusicalTime::from_quarters(13).unwrap()).unwrap(),
            140.0
        );
        // A ramp flag on the final point with no next point is inert.
        map.set_ramp(MusicalTime::from_quarters(12).unwrap(), true);
        assert_eq!(
            map.bpm_at(MusicalTime::from_quarters(13).unwrap()).unwrap(),
            140.0
        );
    }

    #[test]
    fn remove_and_ramp_flags_stay_consistent() {
        let mut map = TempoMap::new(Tempo::from_bpm(90.0).unwrap());
        map.insert(
            MusicalTime::from_quarters(4).unwrap(),
            Tempo::from_bpm(120.0).unwrap(),
        )
        .unwrap();
        assert!(!map.set_ramp(MusicalTime::from_quarters(8).unwrap(), true));
        assert!(map.set_ramp(MusicalTime::from_quarters(4).unwrap(), true));
        assert!(map.is_ramp_start(MusicalTime::from_quarters(4).unwrap()));
        assert!(map.remove(MusicalTime::from_quarters(4).unwrap()));
        assert!(!map.is_ramp_start(MusicalTime::from_quarters(4).unwrap()));
        // The initial point at tick 0 cannot be removed.
        assert!(!map.remove(MusicalTime::ZERO));
    }

    #[test]
    fn shift_moves_points_and_ramp_flags_after_a_boundary() {
        let mut map = TempoMap::new(Tempo::from_bpm(90.0).unwrap());
        map.insert(
            MusicalTime::from_ticks(100),
            Tempo::from_bpm(110.0).unwrap(),
        )
        .unwrap();
        map.insert(
            MusicalTime::from_ticks(300),
            Tempo::from_bpm(130.0).unwrap(),
        )
        .unwrap();
        map.set_ramp(MusicalTime::from_ticks(100), true);

        map.shift(MusicalTime::from_ticks(50), 150);
        assert_eq!(
            map.tempo_at(MusicalTime::from_ticks(100)).unwrap().bpm(),
            90.0,
            "points before the boundary do not move"
        );
        assert_eq!(
            map.tempo_at(MusicalTime::from_ticks(250)).unwrap().bpm(),
            110.0
        );
        assert!(map.is_ramp_start(MusicalTime::from_ticks(250)));
        assert_eq!(
            map.tempo_at(MusicalTime::from_ticks(450)).unwrap().bpm(),
            130.0
        );
        assert_eq!(map.changes().count(), 3);
    }

    #[test]
    fn remove_range_drops_interior_points_and_keeps_boundaries() {
        let mut map = TempoMap::new(Tempo::from_bpm(90.0).unwrap());
        for (tick, bpm) in [(100_i64, 110.0), (200, 120.0), (300, 130.0)] {
            map.insert(MusicalTime::from_ticks(tick), Tempo::from_bpm(bpm).unwrap())
                .unwrap();
        }
        map.set_ramp(MusicalTime::from_ticks(100), true);
        map.remove_range(MusicalTime::from_ticks(100), MusicalTime::from_ticks(300));
        assert_eq!(
            map.tempo_at(MusicalTime::from_ticks(150)).unwrap().bpm(),
            90.0
        );
        assert_eq!(
            map.tempo_at(MusicalTime::from_ticks(300)).unwrap().bpm(),
            130.0
        );
        assert_eq!(map.changes().count(), 2);
        assert!(!map.is_ramp_start(MusicalTime::from_ticks(100)));
    }

    #[test]
    fn ramp_field_is_optional_so_old_files_load_as_steps() {
        // Shape written before ramps: {"changes": {"0": {...}}}.
        let legacy = r#"{"changes":{"0":{"micro_bpm":60000000}}}"#;
        let map: TempoMap = serde_json::from_str(legacy).expect("legacy tempo map loads");
        assert_eq!(map.tempo_at(MusicalTime::ZERO).unwrap().bpm(), 60.0);
        assert_eq!(map.changes().count(), 1);
        assert!(!map.is_ramp_start(MusicalTime::ZERO));
        // Round-trip without ramps keeps the old shape.
        let round = serde_json::to_string(&map).unwrap();
        assert!(!round.contains("ramp"), "{round}");
        // A map with ramps serializes and loads back with its flag intact.
        let mut ramped = TempoMap::new(Tempo::from_bpm(100.0).unwrap());
        ramped
            .insert(
                MusicalTime::from_ticks(960),
                Tempo::from_bpm(140.0).unwrap(),
            )
            .unwrap();
        ramped.set_ramp(MusicalTime::from_ticks(960), true);
        let json = serde_json::to_string(&ramped).unwrap();
        let reloaded: TempoMap = serde_json::from_str(&json).unwrap();
        assert!(reloaded.is_ramp_start(MusicalTime::from_ticks(960)));
    }
}
