// Pure editing helpers shared by the Arrangement, piano roll and track list.
// Keeping them free of egui state lets the regression tests pin the exact
// behaviour the owner reported (hidden MIDI past a trim, grid choices, track
// reordering, rubber-band selection and keyboard nudges).

/// The part of a MIDI note that is audible and visible inside a clip of
/// `clip_ticks` length, as `(start, end)` in clip-relative ticks. Notes that
/// begin at or after the clip end, or are muted/empty, return `None`. Notes
/// that cross the end are cut at the clip boundary. Trims keep the hidden note
/// data so that extending the clip again reveals it, but nothing outside the
/// clip may be drawn on the timeline or played.
fn visible_note_span(note: &MidiNote, clip_ticks: i64) -> Option<(i64, i64)> {
    let start = note.start.ticks();
    let end = start.saturating_add(note.duration.ticks());
    if note.duration.ticks() <= 0 || start >= clip_ticks || end <= 0 {
        return None;
    }
    Some((start.max(0), end.min(clip_ticks)))
}

/// Clip length after a piano-roll edit. Only the note the user just touched
/// may grow the clip; notes hidden by an earlier trim must not silently
/// stretch the clip back over the part the user cut away.
fn clip_ticks_after_note_edit(clip_ticks: i64, edited: Option<&MidiNote>) -> i64 {
    edited.map_or(clip_ticks, |note| {
        clip_ticks.max(note.start.ticks().saturating_add(note.duration.ticks()))
    })
}

/// Track REC captures into: the armed Audio/MIDI track, otherwise the
/// selected Audio/MIDI track (which REC then arms), so the transport REC key
/// is never a dead end and no separate "record to" setting is needed.
fn record_target_track(tracks: &[Track], selected: Option<u64>) -> Option<u64> {
    let recordable = |track: &&Track| matches!(track.kind, TrackKind::Audio | TrackKind::Midi);
    tracks.iter().filter(recordable).find(|track| track.armed).map(|track| track.id)
        .or_else(|| selected.filter(|id| tracks.iter().filter(recordable)
            .any(|track| track.id == *id)))
}

/// Toggle one track's record arm. Arming is exclusive: the recorder captures
/// one input into one track, so arming a track disarms the others.
fn toggle_track_arm(tracks: &mut [Track], id: u64) {
    let arm = tracks.iter().any(|track| track.id == id && !track.armed
        && matches!(track.kind, TrackKind::Audio | TrackKind::Midi));
    for track in tracks {
        track.armed = arm && track.id == id;
    }
}

/// Arrangement grid spacing, from four bars down to a 1/32 note. Snapping
/// can be turned off separately; the spacing is remembered while it is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArrangeGrid {
    FourBars,
    TwoBars,
    Bar,
    Half,
    Quarter,
    Eighth,
    Sixteenth,
    ThirtySecond,
}

const ARRANGE_GRIDS: [ArrangeGrid; 8] = [
    ArrangeGrid::FourBars,
    ArrangeGrid::TwoBars,
    ArrangeGrid::Bar,
    ArrangeGrid::Half,
    ArrangeGrid::Quarter,
    ArrangeGrid::Eighth,
    ArrangeGrid::Sixteenth,
    ArrangeGrid::ThirtySecond,
];

impl ArrangeGrid {
    /// Grid step in ticks. Bar-based steps follow the time signature.
    fn ticks(self, bar_ticks: i64) -> i64 {
        let bar = bar_ticks.max(1);
        match self {
            Self::FourBars => bar.saturating_mul(4),
            Self::TwoBars => bar.saturating_mul(2),
            Self::Bar => bar,
            Self::Half => PPQ * 2,
            Self::Quarter => PPQ,
            Self::Eighth => PPQ / 2,
            Self::Sixteenth => PPQ / 4,
            Self::ThirtySecond => PPQ / 8,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::FourBars => "4 bars",
            Self::TwoBars => "2 bars",
            Self::Bar => "1 bar",
            Self::Half => "1/2",
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
            Self::ThirtySecond => "1/32",
        }
    }
}

/// A grid choice made in a right-click menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GridChoice {
    Spacing(ArrangeGrid),
    SnapOff,
}

/// "Grid" submenu shared by every Arrangement right-click menu.
fn grid_menu(ui: &mut egui::Ui, current: ArrangeGrid, snap: bool, choice: &mut Option<GridChoice>) {
    ui.separator();
    ui.menu_button(format!("Grid · {}", if snap { current.label() } else { "off" }), |ui| {
        for grid in ARRANGE_GRIDS {
            if ui.radio(snap && grid == current, grid.label()).clicked() {
                *choice = Some(GridChoice::Spacing(grid));
                ui.close();
            }
        }
        ui.separator();
        if ui.radio(!snap, "Snap off").on_hover_text("Q toggles snapping").clicked() {
            *choice = Some(GridChoice::SnapOff);
            ui.close();
        }
    });
}

/// Snap an absolute tick to the nearest grid line (or leave it when off).
fn snap_to_grid(tick: i64, snap: bool, grid_ticks: i64) -> i64 {
    if !snap {
        return tick.max(0);
    }
    let q = grid_ticks.max(1);
    (tick.max(0).saturating_add(q / 2) / q).saturating_mul(q)
}

/// Delta that moves `anchor` (the earliest selected clip) by `raw` ticks and
/// lands it on the grid, so off-grid clips snap onto it instead of keeping
/// their offset.
fn grid_move_delta(anchor: i64, raw: i64, snap: bool, grid_ticks: i64) -> i64 {
    snap_to_grid(anchor.saturating_add(raw), snap, grid_ticks) - anchor
}

/// Next grid line from `tick` in `direction` (-1 or +1). Off-grid clips land
/// on the adjacent line instead of keeping their offset. Never below zero.
fn next_grid_tick(tick: i64, direction: i64, grid_ticks: i64) -> i64 {
    let q = grid_ticks.max(1);
    let tick = tick.max(0);
    let target = if direction >= 0 {
        (tick / q).saturating_add(1).saturating_mul(q)
    } else {
        (tick.saturating_add(q - 1) / q).saturating_sub(1).saturating_mul(q)
    };
    target.max(0)
}

/// Destination track for moving a clip from `from` one step up (-1) or down
/// (+1): the nearest track of the same kind, skipping incompatible tracks.
fn adjacent_compatible_track(tracks: &[Track], from: usize, direction: i64) -> Option<usize> {
    let kind = tracks.get(from)?.kind;
    if !matches!(kind, TrackKind::Audio | TrackKind::Midi) {
        return None;
    }
    let mut index = from as i64;
    loop {
        index += direction.signum();
        let track = tracks.get(usize::try_from(index).ok()?)?;
        if track.kind == kind {
            return Some(index as usize);
        }
    }
}

/// Insertion slot (0..=rows) for a dragged track, from the pointer height and
/// each row's vertical span.
fn track_insertion_index(rows: &[(u64, f32, f32)], pointer_y: f32) -> usize {
    rows.iter().filter(|(_, top, bottom)| (top + bottom) * 0.5 < pointer_y).count()
}

/// Move the `moving` tracks (keeping their relative order) so they sit before
/// the track that was at `insert_before` in the current order. Returns true
/// when the order changed.
fn reorder_tracks(tracks: &mut Vec<Track>, moving: &[u64], insert_before: usize) -> bool {
    let before = tracks.iter().map(|track| track.id).collect::<Vec<_>>();
    let insert_before = insert_before.min(tracks.len());
    // Count moving tracks above the slot: removing them shifts the slot up.
    let shift = tracks[..insert_before].iter().filter(|track| moving.contains(&track.id)).count();
    let mut picked = Vec::new();
    let mut index = 0;
    while index < tracks.len() {
        if moving.contains(&tracks[index].id) {
            picked.push(tracks.remove(index));
        } else {
            index += 1;
        }
    }
    let at = (insert_before - shift).min(tracks.len());
    for (offset, track) in picked.into_iter().enumerate() {
        tracks.insert(at + offset, track);
    }
    tracks.iter().map(|track| track.id).ne(before)
}

/// Tracks whose rows a rubber band from `y0` to `y1` touches, top to bottom.
fn tracks_in_band(rows: &[(u64, f32, f32)], y0: f32, y1: f32) -> Vec<u64> {
    let (low, high) = (y0.min(y1), y0.max(y1));
    rows.iter().filter(|(_, top, bottom)| *bottom > low && *top < high)
        .map(|(id, ..)| *id).collect()
}

/// Rubber-band or track-header drag in progress on the Arrangement.
#[derive(Clone, Debug, PartialEq)]
enum ArrangeGesture {
    /// Selected tracks being dragged to a new position.
    MoveTracks(Vec<u64>),
    /// Selection box from this corner.
    Band(Pos2),
}

/// A finished Arrangement gesture, applied after the frame's layout.
enum GestureDone {
    Move(Vec<u64>, usize),
    Band(Vec<u64>, Vec<(u64, u64)>),
}

impl Studio {
    /// Select tracks from a header click. Shift or Ctrl adds or removes one
    /// track; a plain click selects only that track.
    fn click_track_header(&mut self, id: u64, add: bool) {
        if add {
            if let Some(index) = self.selected_tracks.iter().position(|t| *t == id) {
                self.selected_tracks.remove(index);
            } else {
                self.selected_tracks.push(id);
            }
        } else {
            self.selected_tracks = vec![id];
        }
        self.selected_track = Some(id);
    }

    #[cfg(test)]
    fn track_is_selected(&self, id: u64) -> bool {
        self.selected_track == Some(id) || self.selected_tracks.contains(&id)
    }

    /// Finish a header drag: move the dragged tracks to `insert_before`.
    fn finish_track_move(&mut self, moving: &[u64], insert_before: usize) {
        if self.recorder.is_some() || self.midi_take.is_some() {
            self.status = "Stop the current take before reordering tracks".into();
            return;
        }
        if reorder_tracks(&mut self.project.tracks, moving, insert_before) {
            self.dirty = true;
            self.status = if moving.len() == 1 { "Moved track".into() }
                else { format!("Moved {} tracks", moving.len()) };
            self.restart_for_edit();
        }
    }

    /// Finish a rubber band: select the tracks it touched and the clips
    /// inside it.
    fn finish_band_selection(&mut self, tracks: Vec<u64>, clips: Vec<(u64, u64)>, add: bool) {
        if !add {
            self.selected_tracks.clear();
            self.clear_arrangement_selection();
        }
        for id in &tracks {
            if !self.selected_tracks.contains(id) {
                self.selected_tracks.push(*id);
            }
        }
        if let Some(first) = tracks.first() {
            self.selected_track = Some(*first);
        }
        for (track, clip) in clips {
            self.select_arrangement_clip(track, clip, false, true);
        }
        if !tracks.is_empty() {
            self.status = format!("{} track{} selected", self.selected_tracks.len(),
                if self.selected_tracks.len() == 1 { "" } else { "s" });
        }
    }

    /// Arrow-key clip move: one grid step (or one bar with Shift), landing on
    /// the grid when snapping is on. Returns false when nothing is selected.
    fn nudge_selected_clips(&mut self, direction: i64, by_bar: bool) -> bool {
        if self.view != View::Arrangement || self.recorder.is_some() || self.midi_take.is_some() {
            return false;
        }
        let Some(anchor) = self.selected_arrangement_clips()
            .map(|(_, clip)| clip.start.ticks()).min() else { return false };
        let step = if by_bar { self.bar_ticks() } else { self.arrange_grid_ticks() };
        let target = if self.snap {
            next_grid_tick(anchor, direction, step)
        } else {
            anchor.saturating_add(direction.signum() * step).max(0)
        };
        let delta = target - anchor;
        if delta == 0 {
            self.status = "Clip is already at the start of the timeline".into();
            return true;
        }
        self.move_arrangement_selection(delta);
        let beats = target as f64 / PPQ as f64;
        self.status = format!("Moved clip to beat {:.2}", beats + 1.0);
        true
    }

    /// Arrow up/down: move the selected clips to the nearest track of the
    /// same kind. All clips move or none do.
    fn move_selected_clips_vertically(&mut self, direction: i64) -> bool {
        if self.view != View::Arrangement || self.recorder.is_some() || self.midi_take.is_some() {
            return false;
        }
        let ids: Vec<u64> = self.selected_arrangement_clips().map(|(_, clip)| clip.id).collect();
        if ids.is_empty() {
            return false;
        }
        let mut moves = Vec::new();
        for (index, track) in self.project.tracks.iter().enumerate() {
            for clip in track.clips.iter().filter(|clip| ids.contains(&clip.id)) {
                let Some(to) = adjacent_compatible_track(&self.project.tracks, index, direction)
                    else {
                        self.status = "No track of the same kind in that direction".into();
                        return true;
                    };
                moves.push((clip.id, index, to));
            }
        }
        for (clip_id, from, to) in moves {
            let tracks = &mut self.project.tracks;
            if let Some(position) = tracks[from].clips.iter().position(|clip| clip.id == clip_id) {
                let clip = tracks[from].clips.remove(position);
                tracks[to].clips.push(clip);
                tracks[to].clips.sort_by_key(|clip| clip.start.ticks());
            }
        }
        if let Some(track) = self.project.tracks.iter()
            .find(|track| track.clips.iter().any(|clip| Some(clip.id) == self.selected_clip)) {
            self.selected_track = Some(track.id);
        }
        self.dirty = true;
        self.restart_for_edit();
        true
    }

    fn arrange_grid_ticks(&self) -> i64 {
        self.grid.ticks(self.bar_ticks())
    }

    fn apply_grid_choice(&mut self, choice: GridChoice) {
        match choice {
            GridChoice::Spacing(grid) => {
                self.grid = grid;
                self.snap = true;
                self.status = format!("Grid {} • snap on", grid.label());
            }
            GridChoice::SnapOff => {
                self.snap = false;
                self.status = "Snap off • clips move freely".into();
            }
        }
    }
}

#[cfg(test)]
mod editing_tests {
    use super::*;

    fn note(start: i64, duration: i64) -> MidiNote {
        MidiNote {
            pitch: 60,
            start: MusicalTime::from_ticks(start),
            duration: MusicalTime::from_ticks(duration),
            velocity: 100,
            muted: false,
        }
    }

    #[test]
    fn notes_past_a_trimmed_clip_end_are_not_visible() {
        let clip = 4 * PPQ;
        assert_eq!(visible_note_span(&note(0, PPQ), clip), Some((0, PPQ)));
        assert_eq!(visible_note_span(&note(4 * PPQ, PPQ), clip), None, "starts at the end");
        assert_eq!(visible_note_span(&note(6 * PPQ, PPQ), clip), None, "fully hidden");
        assert_eq!(
            visible_note_span(&note(3 * PPQ, 2 * PPQ), clip),
            Some((3 * PPQ, 4 * PPQ)),
            "crossing note is cut at the clip edge"
        );
        assert_eq!(visible_note_span(&note(0, 0), clip), None);
    }

    #[test]
    fn piano_edits_do_not_regrow_a_trimmed_clip_from_hidden_notes() {
        // The clip was trimmed to one bar while a hidden note sits in bar 3.
        let trimmed = 4 * PPQ;
        assert_eq!(clip_ticks_after_note_edit(trimmed, Some(&note(PPQ, PPQ))), trimmed);
        assert_eq!(clip_ticks_after_note_edit(trimmed, None), trimmed);
        // Drawing a note past the end does grow the clip to hold it.
        assert_eq!(clip_ticks_after_note_edit(trimmed, Some(&note(4 * PPQ, PPQ))), 5 * PPQ);
    }

    #[test]
    fn record_arm_is_per_track_exclusive_and_drives_the_rec_target() {
        let mut tracks = vec![
            Track::new(1, "Vox", TrackKind::Audio),
            Track::new(2, "Keys", TrackKind::Midi),
            Track::new(3, "Bus", TrackKind::Group),
        ];
        // Nothing armed: REC falls back to the selected recordable track.
        assert_eq!(record_target_track(&tracks, Some(2)), Some(2));
        assert_eq!(record_target_track(&tracks, Some(3)), None, "groups cannot record");
        toggle_track_arm(&mut tracks, 1);
        assert!(tracks[0].armed);
        assert_eq!(record_target_track(&tracks, Some(2)), Some(1), "arm wins over selection");
        toggle_track_arm(&mut tracks, 2);
        assert!(!tracks[0].armed && tracks[1].armed, "arming is exclusive");
        toggle_track_arm(&mut tracks, 2);
        assert!(tracks.iter().all(|track| !track.armed), "second press disarms");
        toggle_track_arm(&mut tracks, 3);
        assert!(!tracks[2].armed, "group tracks have no arm");
    }

    #[test]
    fn armed_flag_round_trips_and_old_projects_load_unarmed() {
        let mut track = Track::new(1, "Vox", TrackKind::Audio);
        let old = serde_json::to_string(&track).unwrap();
        assert!(!old.contains("armed"), "unarmed tracks keep the old JSON shape");
        track.armed = true;
        let json = serde_json::to_string(&track).unwrap();
        let back: Track = serde_json::from_str(&json).unwrap();
        assert!(back.armed);
        let legacy: Track = serde_json::from_str(&old).unwrap();
        assert!(!legacy.armed);
    }

    #[test]
    fn detail_height_clamp_keeps_any_in_range_value() {
        assert_eq!(clamp_detail_height(150.0, 700.0), 150.0);
        assert_eq!(clamp_detail_height(20.0, 700.0), DETAIL_MIN_HEIGHT);
        assert_eq!(clamp_detail_height(900.0, 700.0), 700.0);
        assert_eq!(clamp_detail_height(f32::NAN, 700.0), DETAIL_DEFAULT_HEIGHT);
        assert!(detail_max_height(940.0) >= 700.0);
    }

    /// Owner report 2026-11-29: opening an audio clip made the bottom panel
    /// fight the resize and return to about a third of the window. Drag it
    /// small, then show every editor tab; the boundary must not move.
    #[test]
    fn bottom_panel_keeps_a_small_dragged_height_on_every_tab() {
        use egui::{Event, PointerButton, RawInput};
        let ctx = eg_test_context();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut studio = Studio::new(&creation, None);
        studio.add_audio_track();
        let track_id = studio.selected_track.unwrap();
        let clip_id = 9_000;
        studio.project.track_mut(track_id).unwrap().clips.push(Clip {
            id: clip_id,
            start: MusicalTime::ZERO,
            duration: MusicalTime::from_ticks(4 * PPQ),
            kind: ClipKind::Audio(AudioClip {
                source: "missing-take.wav".into(), warped: false, source_offset_frames: 0,
                gain: 1.0, fade_in_ms: 0, fade_out_ms: 0,
            }),
            scale_override: None,
        });
        let frame = |studio: &mut Studio, events: Vec<Event>| {
            let mut top = 0.0;
            let _ = ctx.run(RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1540.0, 940.0))),
                events,
                ..Default::default()
            }, |ctx| {
                studio.detail_panel(ctx);
                top = ctx.available_rect().max.y;
            });
            top
        };
        let original = frame(&mut studio, vec![]);
        let grip = Pos2::new(700.0, original + 6.0);
        frame(&mut studio, vec![Event::PointerMoved(grip)]);
        frame(&mut studio, vec![Event::PointerButton {
            pos: grip, button: PointerButton::Primary, pressed: true, modifiers: Default::default(),
        }]);
        let lower = grip + Vec2::new(0.0, 160.0);
        frame(&mut studio, vec![Event::PointerMoved(lower)]);
        frame(&mut studio, vec![Event::PointerButton {
            pos: lower, button: PointerButton::Primary, pressed: false, modifiers: Default::default(),
        }]);
        let dragged = frame(&mut studio, vec![]);
        assert!(dragged > original + 120.0, "drag did not shrink the panel: {original} -> {dragged}");
        studio.selected_clip = Some(clip_id);
        for detail in [Detail::Clip, Detail::Fx, Detail::Mixer, Detail::Clip] {
            studio.detail = detail;
            for _ in 0..20 {
                let top = frame(&mut studio, vec![]);
                assert!((top - dragged).abs() < 1.0,
                    "panel snapped back on a tab: dragged={dragged} now={top}");
            }
        }
    }

    #[test]
    fn grid_offers_four_bars_to_a_thirty_second_and_follows_the_meter() {
        let bar = 4 * PPQ;
        let ticks: Vec<i64> = ARRANGE_GRIDS.iter().map(|g| g.ticks(bar)).collect();
        assert_eq!(ticks, vec![16 * PPQ, 8 * PPQ, 4 * PPQ, 2 * PPQ, PPQ, PPQ / 2, PPQ / 4, PPQ / 8]);
        assert!(ticks.windows(2).all(|w| w[0] > w[1]), "coarsest to finest");
        // 6/8: a bar is three quarter notes.
        assert_eq!(ArrangeGrid::Bar.ticks(3 * PPQ), 3 * PPQ);
        assert_eq!(ArrangeGrid::FourBars.ticks(3 * PPQ), 12 * PPQ);
        assert_eq!(ARRANGE_GRIDS.first().unwrap().label(), "4 bars");
        assert_eq!(ARRANGE_GRIDS.last().unwrap().label(), "1/32");
    }

    #[test]
    fn moves_land_on_the_grid_and_snap_off_is_free() {
        let bar = 4 * PPQ;
        assert_eq!(snap_to_grid(PPQ + 7, true, PPQ / 8), PPQ);
        assert_eq!(snap_to_grid(3 * PPQ, true, bar), bar, "rounds to the nearest bar");
        assert_eq!(snap_to_grid(PPQ + 7, false, bar), PPQ + 7);
        // An off-grid clip at 1.1 beats dragged right by ~one bar lands on bar 2.
        let anchor = PPQ + PPQ / 10;
        assert_eq!(anchor + grid_move_delta(anchor, bar - 30, true, bar), bar);
        assert_eq!(grid_move_delta(anchor, 13, false, bar), 13);
        assert_eq!(anchor + grid_move_delta(anchor, -10 * bar, true, bar), 0, "never before zero");
    }

    #[test]
    fn grid_menu_choices_set_spacing_and_toggle_snap() {
        let creation = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut studio = Studio::new(&creation, None);
        studio.apply_grid_choice(GridChoice::SnapOff);
        assert!(!studio.snap);
        studio.apply_grid_choice(GridChoice::Spacing(ArrangeGrid::TwoBars));
        assert!(studio.snap);
        assert_eq!(studio.arrange_grid_ticks(), 2 * studio.bar_ticks());
    }

    #[test]
    fn keyboard_steps_land_on_the_next_grid_line() {
        let q = PPQ;
        assert_eq!(next_grid_tick(0, 1, q), q);
        assert_eq!(next_grid_tick(q, 1, q), 2 * q);
        assert_eq!(next_grid_tick(q + 10, 1, q), 2 * q, "off-grid goes to the next line");
        assert_eq!(next_grid_tick(q + 10, -1, q), q, "and back to the previous line");
        assert_eq!(next_grid_tick(2 * q, -1, q), q);
        assert_eq!(next_grid_tick(0, -1, q), 0, "never before the start");
    }

    fn studio_with_clip() -> (Studio, u64) {
        let creation = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut studio = Studio::new(&creation, None);
        studio.view = View::Arrangement;
        let (track, clip) = studio.project.tracks.iter()
            .find_map(|track| track.clips.first().map(|clip| (track.id, clip.id))).unwrap();
        studio.select_arrangement_clip(track, clip, false, false);
        (studio, clip)
    }

    fn clip_start(studio: &Studio, id: u64) -> i64 {
        studio.project.tracks.iter().flat_map(|t| &t.clips)
            .find(|clip| clip.id == id).unwrap().start.ticks()
    }

    #[test]
    fn arrow_keys_move_the_selected_clip_by_the_chosen_grid() {
        let (mut studio, clip) = studio_with_clip();
        let start = clip_start(&studio, clip);
        studio.apply_grid_choice(GridChoice::Spacing(ArrangeGrid::Quarter));
        assert!(studio.nudge_selected_clips(1, false));
        assert_eq!(clip_start(&studio, clip), next_grid_tick(start, 1, PPQ));
        let bar = studio.bar_ticks();
        let before = clip_start(&studio, clip);
        assert!(studio.nudge_selected_clips(1, true), "shift moves a bar");
        assert_eq!(clip_start(&studio, clip), next_grid_tick(before, 1, bar));
        studio.apply_grid_choice(GridChoice::Spacing(ArrangeGrid::ThirtySecond));
        let before = clip_start(&studio, clip);
        studio.nudge_selected_clips(-1, false);
        assert_eq!(clip_start(&studio, clip), before - PPQ / 8);
        // Snap off: exact step, no rounding to a line.
        studio.project.tracks.iter_mut().flat_map(|t| &mut t.clips)
            .find(|c| c.id == clip).unwrap().start = MusicalTime::from_ticks(PPQ + 3);
        studio.apply_grid_choice(GridChoice::SnapOff);
        studio.nudge_selected_clips(1, false);
        assert_eq!(clip_start(&studio, clip), PPQ + 3 + PPQ / 8);
        studio.clear_arrangement_selection();
        assert!(!studio.nudge_selected_clips(1, false), "no selection: arrows seek instead");
    }

    #[test]
    fn arrow_up_down_moves_clips_between_tracks_of_the_same_kind() {
        let mut tracks = vec![
            Track::new(1, "A1", TrackKind::Audio),
            Track::new(2, "M1", TrackKind::Midi),
            Track::new(3, "A2", TrackKind::Audio),
            Track::new(4, "G", TrackKind::Group),
        ];
        assert_eq!(adjacent_compatible_track(&tracks, 0, 1), Some(2), "skips the MIDI track");
        assert_eq!(adjacent_compatible_track(&tracks, 2, -1), Some(0));
        assert_eq!(adjacent_compatible_track(&tracks, 2, 1), None);
        assert_eq!(adjacent_compatible_track(&tracks, 1, -1), None);
        tracks.push(Track::new(5, "M2", TrackKind::Midi));
        assert_eq!(adjacent_compatible_track(&tracks, 1, 1), Some(4));

        let (mut studio, clip) = studio_with_clip();
        let from = studio.project.tracks.iter().position(|t| t.clips.iter().any(|c| c.id == clip))
            .unwrap();
        let expected = adjacent_compatible_track(&studio.project.tracks, from, 1);
        studio.move_selected_clips_vertically(1);
        let now = studio.project.tracks.iter().position(|t| t.clips.iter().any(|c| c.id == clip));
        assert_eq!(now, Some(expected.unwrap_or(from)));
    }

    fn ids(tracks: &[Track]) -> Vec<u64> {
        tracks.iter().map(|track| track.id).collect()
    }

    #[test]
    fn dragging_tracks_reorders_them_and_keeps_a_block_together() {
        let make = || (1..=5).map(|id| Track::new(id, format!("T{id}"), TrackKind::Midi))
            .collect::<Vec<_>>();
        let mut tracks = make();
        assert!(reorder_tracks(&mut tracks, &[1], 3));
        assert_eq!(ids(&tracks), vec![2, 3, 1, 4, 5], "down: lands before the old 4th row");
        let mut tracks = make();
        assert!(reorder_tracks(&mut tracks, &[5], 0));
        assert_eq!(ids(&tracks), vec![5, 1, 2, 3, 4], "to the top");
        let mut tracks = make();
        assert!(reorder_tracks(&mut tracks, &[2, 4], 5));
        assert_eq!(ids(&tracks), vec![1, 3, 5, 2, 4], "a multi-selection moves as a block");
        let mut tracks = make();
        assert!(!reorder_tracks(&mut tracks, &[3], 3), "dropping in place changes nothing");
        assert!(!reorder_tracks(&mut tracks, &[3], 2));
        assert_eq!(ids(&tracks), vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn insertion_index_and_rubber_band_follow_row_geometry() {
        let rows = [(1, 0.0, 100.0), (2, 100.0, 200.0), (3, 200.0, 260.0)];
        assert_eq!(track_insertion_index(&rows, -5.0), 0);
        assert_eq!(track_insertion_index(&rows, 60.0), 1);
        assert_eq!(track_insertion_index(&rows, 149.0), 1);
        assert_eq!(track_insertion_index(&rows, 151.0), 2);
        assert_eq!(track_insertion_index(&rows, 999.0), 3);
        assert_eq!(tracks_in_band(&rows, 150.0, 90.0), vec![1, 2], "either drag direction");
        assert_eq!(tracks_in_band(&rows, -50.0, 900.0), vec![1, 2, 3], "select all");
        assert!(tracks_in_band(&rows, 300.0, 400.0).is_empty());
    }

    #[test]
    fn header_clicks_and_band_selection_build_a_track_selection() {
        let creation = eframe::CreationContext::_new_kittest(egui::Context::default());
        let mut studio = Studio::new(&creation, None);
        let all = ids(&studio.project.tracks);
        studio.click_track_header(all[0], false);
        studio.click_track_header(all[1], true);
        assert_eq!(studio.selected_tracks, vec![all[0], all[1]]);
        studio.click_track_header(all[0], true);
        assert_eq!(studio.selected_tracks, vec![all[1]], "modifier click toggles");
        studio.finish_band_selection(all.clone(), Vec::new(), false);
        assert!(all.iter().all(|id| studio.track_is_selected(*id)));
        let last = *all.last().unwrap();
        studio.finish_track_move(&[last], 0);
        assert_eq!(studio.project.tracks[0].id, last);
    }
}
