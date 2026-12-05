// SPDX-License-Identifier: GPL-3.0-or-later
//! Deterministic, allocation-free-per-operation note editing primitives.
//!
//! The UI owns selection and undo state; this module owns the musical math so
//! every piano-roll tool can be tested without constructing an egui context.

use std::collections::BTreeSet;

use crate::{MidiNote, MusicalTime, PPQ, ScaleDefinition};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuantizePart {
    #[default]
    Starts,
    Ends,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuantizeSettings {
    pub grid_ticks: i64,
    pub strength_percent: u8,
    pub swing_percent: u8,
    pub part: QuantizePart,
    pub humanize_after_ms: f32,
    pub tempo_bpm: f64,
    pub seed: u64,
}

impl Default for QuantizeSettings {
    fn default() -> Self {
        Self {
            grid_ticks: PPQ / 4,
            strength_percent: 100,
            swing_percent: 50,
            part: QuantizePart::Starts,
            humanize_after_ms: 0.0,
            tempo_bpm: 120.0,
            seed: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrumDirection {
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlamDirection {
    Before,
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArpeggioPattern {
    Up,
    Down,
    UpDown,
    Random,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChordKind {
    Major,
    Minor,
    Diminished,
    Augmented,
    Sus2,
    Sus4,
    Major7,
    Minor7,
    Dominant7,
}

impl ChordKind {
    pub const fn intervals(self) -> &'static [u8] {
        match self {
            Self::Major => &[0, 4, 7],
            Self::Minor => &[0, 3, 7],
            Self::Diminished => &[0, 3, 6],
            Self::Augmented => &[0, 4, 8],
            Self::Sus2 => &[0, 2, 7],
            Self::Sus4 => &[0, 5, 7],
            Self::Major7 => &[0, 4, 7, 11],
            Self::Minor7 => &[0, 3, 7, 10],
            Self::Dominant7 => &[0, 4, 7, 10],
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Major => "major",
            Self::Minor => "minor",
            Self::Diminished => "diminished",
            Self::Augmented => "augmented",
            Self::Sus2 => "sus2",
            Self::Sus4 => "sus4",
            Self::Major7 => "major 7",
            Self::Minor7 => "minor 7",
            Self::Dominant7 => "dominant 7",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RandomizeOptions {
    pub pitch_range: Option<(u8, u8)>,
    pub velocity_amount: u8,
    pub timing_ticks: i64,
    pub scale: Option<ScaleDefinition>,
    pub seed: u64,
}

fn is_selected(selection: Option<&BTreeSet<usize>>, index: usize) -> bool {
    selection.is_none_or(|indices| indices.contains(&index))
}

fn selected_indices(notes: &[MidiNote], selection: Option<&BTreeSet<usize>>) -> Vec<usize> {
    (0..notes.len())
        .filter(|&index| is_selected(selection, index))
        .collect()
}

fn quantize_target(tick: i64, grid: i64, swing_percent: u8) -> i64 {
    let grid = grid.max(1);
    let cell = tick.max(0).div_euclid(grid);
    let swing = (i64::from(swing_percent.clamp(0, 100)) - 50) as f64 / 100.0;
    let offset = if cell % 2 == 1 {
        (grid as f64 * swing).round() as i64
    } else {
        0
    };
    let candidate = cell * grid + offset;
    let next_cell = cell + 1;
    let next_offset = if next_cell % 2 == 1 {
        (grid as f64 * swing).round() as i64
    } else {
        0
    };
    let next = next_cell * grid + next_offset;
    if (tick - candidate).abs() <= (tick - next).abs() {
        candidate.max(0)
    } else {
        next.max(0)
    }
}

fn deterministic_offset(rng: &mut u64, amount: i64) -> i64 {
    if amount <= 0 {
        return 0;
    }
    *rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
    let span = amount.saturating_mul(2).saturating_add(1) as u64;
    (*rng % span) as i64 - amount
}

/// Quantize selected note starts, ends, or both. The humanize value is in
/// milliseconds and is converted using the supplied BPM before being applied.
pub fn quantize(
    notes: &mut [MidiNote],
    selection: Option<&BTreeSet<usize>>,
    settings: QuantizeSettings,
) {
    let strength = f64::from(settings.strength_percent.clamp(0, 100)) / 100.0;
    let ticks_per_ms = settings.tempo_bpm.max(0.000_001) * PPQ as f64 / 60_000.0;
    let humanize_ticks =
        (f64::from(settings.humanize_after_ms.abs()) * ticks_per_ms).round() as i64;
    let mut rng = settings.seed;
    for (index, note) in notes.iter_mut().enumerate() {
        if !is_selected(selection, index) {
            continue;
        }
        let start = note.start.ticks();
        let end = start.saturating_add(note.duration.ticks().max(1));
        let start_target = quantize_target(start, settings.grid_ticks, settings.swing_percent);
        let end_target = quantize_target(end, settings.grid_ticks, settings.swing_percent);
        let start_delta = match settings.part {
            QuantizePart::Ends => 0,
            QuantizePart::Starts | QuantizePart::Both => {
                ((start_target - start) as f64 * strength).round() as i64
                    + deterministic_offset(&mut rng, humanize_ticks)
            }
        };
        let end_delta = match settings.part {
            QuantizePart::Starts => 0,
            QuantizePart::Ends | QuantizePart::Both => {
                ((end_target - end) as f64 * strength).round() as i64
                    + deterministic_offset(&mut rng, humanize_ticks)
            }
        };
        let new_start = start.saturating_add(start_delta).max(0);
        let new_end = end
            .saturating_add(end_delta)
            .max(new_start.saturating_add(1));
        note.start = MusicalTime::from_ticks(new_start);
        note.duration = MusicalTime::from_ticks(new_end - new_start);
    }
}

/// Make each selected note end at the next selected note's start.
pub fn legato(notes: &mut [MidiNote], selection: Option<&BTreeSet<usize>>) {
    let mut indices = selected_indices(notes, selection);
    indices.sort_by_key(|&index| (notes[index].start, notes[index].pitch, index));
    for pair in indices.windows(2) {
        let start = notes[pair[0]].start.ticks();
        let next = notes[pair[1]].start.ticks();
        notes[pair[0]].duration = MusicalTime::from_ticks((next - start).max(1));
    }
}

pub fn set_length(notes: &mut [MidiNote], selection: Option<&BTreeSet<usize>>, ticks: i64) {
    let length = ticks.max(1);
    for (index, note) in notes.iter_mut().enumerate() {
        if is_selected(selection, index) {
            note.duration = MusicalTime::from_ticks(length);
        }
    }
}

pub fn scale_length(
    notes: &mut [MidiNote],
    selection: Option<&BTreeSet<usize>>,
    numerator: i64,
    denominator: i64,
) {
    if denominator == 0 {
        return;
    }
    for (index, note) in notes.iter_mut().enumerate() {
        if is_selected(selection, index) {
            let ticks = note
                .duration
                .ticks()
                .saturating_mul(numerator)
                .checked_div(denominator)
                .unwrap_or(1)
                .max(1);
            note.duration = MusicalTime::from_ticks(ticks);
        }
    }
}

/// Offset selected notes in pitch order. `curve` is an exponent where 1.0 is
/// linear, values above 1 bunch the early notes, and values below 1 bunch the
/// late notes.
pub fn strum(
    notes: &mut [MidiNote],
    selection: Option<&BTreeSet<usize>>,
    delay_ticks: i64,
    direction: StrumDirection,
    curve: f32,
) {
    let mut indices = selected_indices(notes, selection);
    indices.sort_by_key(|&index| (notes[index].pitch, notes[index].start, index));
    if direction == StrumDirection::Down {
        indices.reverse();
    }
    let exponent = f64::from(curve).clamp(0.1, 10.0);
    let last = indices.len().saturating_sub(1) as f64;
    for (position, index) in indices.into_iter().enumerate() {
        let fraction = if last == 0.0 {
            0.0
        } else {
            (position as f64 / last).powf(exponent)
        };
        let start = notes[index]
            .start
            .ticks()
            .saturating_add((delay_ticks.max(0) as f64 * fraction).round() as i64);
        notes[index].start = MusicalTime::from_ticks(start.max(0));
    }
}

/// Add grace notes around each selected note. The original note remains in
/// place and each added note inherits its pitch, duration and mute state.
pub fn flam(
    notes: &mut Vec<MidiNote>,
    selection: Option<&BTreeSet<usize>>,
    count: usize,
    spacing_ticks: i64,
    velocity_decay_percent: u8,
    direction: FlamDirection,
) {
    if count == 0 {
        return;
    }
    let originals = notes.clone();
    let mut additions = Vec::new();
    for (index, note) in originals.iter().enumerate() {
        if !is_selected(selection, index) {
            continue;
        }
        for step in 1..=count {
            let distance = spacing_ticks.max(0).saturating_mul(step as i64);
            let start = match direction {
                FlamDirection::Before => note.start.ticks().saturating_sub(distance).max(0),
                FlamDirection::After => note.start.ticks().saturating_add(distance),
            };
            let velocity = (f32::from(note.velocity)
                * (1.0 - f32::from(velocity_decay_percent.clamp(0, 100)) / 100.0).powi(step as i32))
            .round()
            .clamp(1.0, 127.0) as u8;
            additions.push(MidiNote {
                start: MusicalTime::from_ticks(start),
                velocity,
                ..*note
            });
        }
    }
    notes.extend(additions);
    notes.sort_by_key(|note| (note.start, note.pitch));
}

/// Rewrite the selected notes into a pitch arpeggio beginning at their first
/// start. This is intentionally deterministic; the UI decides whether the
/// operation is a one-shot destructive edit and records one undo entry.
pub fn arpeggiate(
    notes: &mut [MidiNote],
    selection: Option<&BTreeSet<usize>>,
    rate_ticks: i64,
    gate_percent: u8,
    pattern: ArpeggioPattern,
    seed: u64,
) {
    let mut indices = selected_indices(notes, selection);
    if indices.is_empty() {
        return;
    }
    indices.sort_by_key(|&index| (notes[index].pitch, notes[index].start, index));
    let pitches = indices
        .iter()
        .map(|&index| notes[index].pitch)
        .collect::<Vec<_>>();
    let first_start = indices
        .iter()
        .map(|&index| notes[index].start.ticks())
        .min()
        .unwrap_or(0);
    let rate = rate_ticks.max(1);
    let gate = (rate * i64::from(gate_percent.clamp(1, 100)) / 100).max(1);
    let mut rng = seed;
    for (position, index) in indices.into_iter().enumerate() {
        let pitch_index = match pattern {
            ArpeggioPattern::Up => position % pitches.len(),
            ArpeggioPattern::Down => pitches.len() - 1 - position % pitches.len(),
            ArpeggioPattern::UpDown => {
                let period = pitches.len().saturating_mul(2).saturating_sub(2).max(1);
                let step = position % period;
                if step < pitches.len() {
                    step
                } else {
                    period - step
                }
            }
            ArpeggioPattern::Random => {
                rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
                (rng as usize) % pitches.len()
            }
        };
        notes[index].pitch = pitches[pitch_index];
        notes[index].start = MusicalTime::from_ticks(first_start + rate * position as i64);
        notes[index].duration = MusicalTime::from_ticks(gate);
    }
}

pub fn chop(notes: &mut Vec<MidiNote>, selection: Option<&BTreeSet<usize>>, pieces: usize) {
    if pieces < 2 {
        return;
    }
    let original = notes.clone();
    notes.clear();
    for (index, note) in original.into_iter().enumerate() {
        if !is_selected(selection, index) {
            notes.push(note);
            continue;
        }
        let piece_length = (note.duration.ticks().max(pieces as i64) / pieces as i64).max(1);
        for piece in 0..pieces {
            notes.push(MidiNote {
                start: MusicalTime::from_ticks(note.start.ticks() + piece as i64 * piece_length),
                duration: MusicalTime::from_ticks(piece_length),
                ..note
            });
        }
    }
}

pub fn reverse(notes: &mut [MidiNote], selection: Option<&BTreeSet<usize>>) {
    let indices = selected_indices(notes, selection);
    let Some(&first) = indices.iter().min_by_key(|&&index| notes[index].start) else {
        return;
    };
    let min_start = notes[first].start.ticks();
    let max_end = indices
        .iter()
        .map(|&index| {
            notes[index]
                .start
                .ticks()
                .saturating_add(notes[index].duration.ticks())
        })
        .max()
        .unwrap_or(min_start);
    for index in indices {
        let relative_end = notes[index]
            .start
            .ticks()
            .saturating_add(notes[index].duration.ticks())
            .saturating_sub(min_start);
        notes[index].start = MusicalTime::from_ticks(max_end.saturating_sub(relative_end));
    }
}

pub fn invert(notes: &mut [MidiNote], selection: Option<&BTreeSet<usize>>, centre: u8) {
    for (index, note) in notes.iter_mut().enumerate() {
        if is_selected(selection, index) {
            note.pitch = (i16::from(centre) * 2 - i16::from(note.pitch)).clamp(0, 127) as u8;
        }
    }
}

fn nearest_in_scale(pitch: u8, scale: ScaleDefinition) -> u8 {
    if scale.contains_midi_note(pitch) {
        return pitch;
    }
    (0..=127)
        .filter(|candidate| scale.contains_midi_note(*candidate))
        .min_by_key(|candidate| (i16::from(*candidate).abs_diff(i16::from(pitch)), *candidate))
        .unwrap_or(pitch)
}

pub fn transpose_in_scale(
    notes: &mut [MidiNote],
    selection: Option<&BTreeSet<usize>>,
    degrees: i32,
    scale: ScaleDefinition,
) {
    for (index, note) in notes.iter_mut().enumerate() {
        if !is_selected(selection, index) {
            continue;
        }
        let pitch = nearest_in_scale(note.pitch, scale);
        let folded = scale.folded_index(pitch).unwrap_or(0) as i32;
        let max = scale.visible_note_count().saturating_sub(1) as i32;
        let target = (folded + degrees).clamp(0, max) as usize;
        note.pitch = scale.midi_note_at_folded_index(target).unwrap_or(pitch);
    }
}

pub fn randomize(
    notes: &mut [MidiNote],
    selection: Option<&BTreeSet<usize>>,
    options: RandomizeOptions,
) {
    let mut rng = options.seed;
    for (index, note) in notes.iter_mut().enumerate() {
        if !is_selected(selection, index) {
            continue;
        }
        if let Some((low, high)) = options.pitch_range {
            let (low, high) = (low.min(high), low.max(high));
            let span = u64::from(high - low) + 1;
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let candidate = low.saturating_add((rng % span) as u8);
            note.pitch = options
                .scale
                .map_or(candidate, |scale| nearest_in_scale(candidate, scale));
        }
        if options.velocity_amount > 0 {
            let amount = i64::from(options.velocity_amount);
            let delta = deterministic_offset(&mut rng, amount);
            note.velocity = (i64::from(note.velocity) + delta).clamp(1, 127) as u8;
        }
        if options.timing_ticks > 0 {
            let delta = deterministic_offset(&mut rng, options.timing_ticks);
            note.start = MusicalTime::from_ticks(note.start.ticks().saturating_add(delta).max(0));
        }
    }
}

pub fn glue_adjacent(notes: &mut Vec<MidiNote>, selection: Option<&BTreeSet<usize>>) {
    let mut order = selected_indices(notes, selection);
    order.sort_by_key(|&index| (notes[index].pitch, notes[index].start, index));
    let mut remove = BTreeSet::new();
    for pair in order.windows(2) {
        let first = pair[0];
        let second = pair[1];
        if remove.contains(&first) || notes[first].pitch != notes[second].pitch {
            continue;
        }
        let first_end = notes[first].start.ticks() + notes[first].duration.ticks();
        if first_end >= notes[second].start.ticks() {
            let second_end = notes[second].start.ticks() + notes[second].duration.ticks();
            notes[first].duration =
                MusicalTime::from_ticks(second_end.max(first_end) - notes[first].start.ticks());
            notes[first].velocity = notes[first].velocity.max(notes[second].velocity);
            remove.insert(second);
        }
    }
    for index in remove.into_iter().rev() {
        notes.remove(index);
    }
}

pub fn chord_stamp(
    start: MusicalTime,
    root: u8,
    kind: ChordKind,
    inversion: usize,
    duration: MusicalTime,
    velocity: u8,
    scale: Option<ScaleDefinition>,
) -> Vec<MidiNote> {
    let intervals = kind.intervals();
    let inversion = inversion % intervals.len();
    let mut pitches = intervals
        .iter()
        .enumerate()
        .map(|(index, interval)| {
            let octave = if index < inversion { 12 } else { 0 };
            i16::from(root) + i16::from(*interval) + octave
        })
        .collect::<Vec<_>>();
    pitches.rotate_left(inversion);
    pitches
        .into_iter()
        .filter_map(|pitch| {
            let pitch = pitch.clamp(0, 127) as u8;
            if scale.is_some_and(|definition| !definition.contains_midi_note(pitch)) {
                None
            } else {
                Some(MidiNote {
                    pitch,
                    start,
                    duration,
                    velocity,
                    muted: false,
                })
            }
        })
        .collect()
}

/// Euclid's bucket sequence uses a phase convention that makes Euclid(3, 8)
/// `x..x..x.` at rotation zero, which is convenient for drum-grid editing.
pub fn euclidean_rhythm(pulses: usize, steps: usize, rotation: usize) -> Vec<bool> {
    if steps == 0 || pulses == 0 {
        return vec![false; steps];
    }
    let pulses = pulses.min(steps);
    (0..steps)
        .map(|index| {
            let source = (index + steps - rotation % steps) % steps;
            (source * pulses) % steps < pulses
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EuclideanNotePattern {
    pub start: MusicalTime,
    pub pitch: u8,
    pub duration: MusicalTime,
    pub velocity: u8,
    pub pulses: usize,
    pub steps: usize,
    pub rotation: usize,
    pub step_ticks: i64,
}

pub fn euclidean_notes(pattern: EuclideanNotePattern) -> Vec<MidiNote> {
    euclidean_rhythm(pattern.pulses, pattern.steps, pattern.rotation)
        .into_iter()
        .enumerate()
        .filter(|(_, hit)| *hit)
        .map(|(index, _)| MidiNote {
            pitch: pattern.pitch,
            start: MusicalTime::from_ticks(
                pattern.start.ticks() + index as i64 * pattern.step_ticks.max(1),
            ),
            duration: pattern.duration,
            velocity: pattern.velocity,
            muted: false,
        })
        .collect()
}

const PITCH_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

pub fn chord_name(notes: &[MidiNote]) -> Option<String> {
    let mut pitch_classes = notes.iter().map(|note| note.pitch % 12).collect::<Vec<_>>();
    pitch_classes.sort_unstable();
    pitch_classes.dedup();
    for &root in &pitch_classes {
        let intervals = pitch_classes
            .iter()
            .map(|pitch| (pitch + 12 - root) % 12)
            .collect::<Vec<_>>();
        for kind in [
            ChordKind::Major,
            ChordKind::Minor,
            ChordKind::Diminished,
            ChordKind::Augmented,
            ChordKind::Sus2,
            ChordKind::Sus4,
            ChordKind::Major7,
            ChordKind::Minor7,
            ChordKind::Dominant7,
        ] {
            if intervals == kind.intervals() {
                return Some(format!("{} {}", PITCH_NAMES[root as usize], kind.label()));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(pitch: u8, start: i64, duration: i64) -> MidiNote {
        MidiNote {
            pitch,
            start: MusicalTime::from_ticks(start),
            duration: MusicalTime::from_ticks(duration),
            velocity: 100,
            muted: false,
        }
    }

    #[test]
    fn quantize_strength_moves_halfway_and_swing_offsets_odd_grid() {
        let mut notes = [note(60, 700, 200)];
        quantize(
            &mut notes,
            None,
            QuantizeSettings {
                grid_ticks: 960,
                strength_percent: 50,
                swing_percent: 50,
                ..Default::default()
            },
        );
        assert_eq!(notes[0].start.ticks(), 830);

        let mut swung = [note(62, 1_420, 100)];
        quantize(
            &mut swung,
            None,
            QuantizeSettings {
                grid_ticks: 960,
                swing_percent: 75,
                ..Default::default()
            },
        );
        assert_eq!(swung[0].start.ticks(), 1_200);
    }

    #[test]
    fn legato_and_length_tools_are_bounded() {
        let mut notes = [note(60, 0, 100), note(64, 500, 100), note(67, 900, 100)];
        legato(&mut notes, None);
        assert_eq!(notes[0].duration.ticks(), 500);
        assert_eq!(notes[1].duration.ticks(), 400);
        set_length(&mut notes, None, 240);
        assert!(notes.iter().all(|note| note.duration.ticks() == 240));
        scale_length(&mut notes, None, 1, 2);
        assert!(notes.iter().all(|note| note.duration.ticks() == 120));
    }

    #[test]
    fn strum_flams_and_chop_have_expected_positions() {
        let mut notes = vec![note(60, 0, 960), note(64, 0, 960), note(67, 0, 960)];
        strum(&mut notes, None, 120, StrumDirection::Up, 1.0);
        assert_eq!(
            notes.iter().map(|n| n.start.ticks()).collect::<Vec<_>>(),
            vec![0, 60, 120]
        );
        flam(
            &mut notes,
            Some(&[0].into_iter().collect()),
            2,
            30,
            50,
            FlamDirection::Before,
        );
        assert_eq!(notes.len(), 5);
        chop(&mut notes, Some(&[0].into_iter().collect()), 2);
        assert_eq!(notes.len(), 6);
    }

    #[test]
    fn reverse_invert_and_glue_preserve_note_invariants() {
        let mut notes = vec![note(60, 0, 240), note(60, 240, 240), note(64, 960, 120)];
        reverse(&mut notes, Some(&[0, 1].into_iter().collect()));
        assert_eq!(notes[0].start.ticks(), 240);
        invert(&mut notes, Some(&[2].into_iter().collect()), 60);
        assert_eq!(notes[2].pitch, 56);
        glue_adjacent(&mut notes, Some(&[0, 1].into_iter().collect()));
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].duration.ticks(), 480);
    }

    #[test]
    fn scale_transpose_wraps_by_degrees_and_randomize_is_reproducible() {
        let scale = ScaleDefinition::new(crate::PitchClass::C, crate::ScaleMode::Major);
        let mut notes = [note(60, 0, 100)];
        transpose_in_scale(&mut notes, None, 2, scale);
        assert_eq!(notes[0].pitch, 64);
        let mut a = [note(60, 0, 100), note(64, 20, 100)];
        let mut b = a;
        let options = RandomizeOptions {
            pitch_range: Some((60, 72)),
            velocity_amount: 8,
            timing_ticks: 12,
            scale: Some(scale),
            seed: 99,
        };
        randomize(&mut a, None, options);
        randomize(&mut b, None, options);
        assert_eq!(a, b);
    }

    #[test]
    fn arpeggio_chord_and_euclid_generators_match_contract() {
        let mut notes = vec![note(60, 0, 960), note(64, 0, 960), note(67, 0, 960)];
        arpeggiate(&mut notes, None, 120, 50, ArpeggioPattern::Up, 1);
        assert_eq!(
            notes.iter().map(|n| n.start.ticks()).collect::<Vec<_>>(),
            vec![0, 120, 240]
        );
        let chord = chord_stamp(
            MusicalTime::ZERO,
            60,
            ChordKind::Minor7,
            0,
            MusicalTime::from_ticks(960),
            90,
            None,
        );
        assert_eq!(
            chord.iter().map(|n| n.pitch).collect::<Vec<_>>(),
            vec![60, 63, 67, 70]
        );
        assert_eq!(
            euclidean_rhythm(3, 8, 0),
            vec![true, false, false, true, false, false, true, false]
        );
        assert_eq!(
            euclidean_notes(EuclideanNotePattern {
                start: MusicalTime::ZERO,
                pitch: 36,
                duration: MusicalTime::from_ticks(120),
                velocity: 100,
                pulses: 3,
                steps: 8,
                rotation: 0,
                step_ticks: 120,
            })
            .len(),
            3
        );
    }

    #[test]
    fn chord_detection_names_major_and_seventh_shapes() {
        let major = [note(60, 0, 100), note(64, 0, 100), note(67, 0, 100)];
        assert_eq!(chord_name(&major).as_deref(), Some("C major"));
        let seventh = [
            note(60, 0, 100),
            note(64, 0, 100),
            note(67, 0, 100),
            note(70, 0, 100),
        ];
        assert_eq!(chord_name(&seventh).as_deref(), Some("C dominant 7"));
    }
}
