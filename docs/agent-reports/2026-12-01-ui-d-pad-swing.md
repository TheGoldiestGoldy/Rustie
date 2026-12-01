# UI D: per-pad swing in the Drum Rack (2026-12-01)

## What changed
- Each DRUM RACK pad has its own swing (`DrumPad::swing_percent`, 50 = straight .. 75, and `swing_grid`, 1/16 or 1/8). Saved with the project; old projects load straight; straight pads write nothing new to the file.
- Rule: a pad above 50% plays its notes with its own swing plan, replacing the clip/project groove (including templates like HUMANIZE) for that pad only. Pads at 50% follow the clip/project groove exactly as before.
- `daw_core::PitchGrooves` (built from the rack; None when every pad is straight) is passed to `groove_clip_notes`, so the Arrangement schedule, Session voices (built on the control thread), WAV export and the piano roll ghost markers all hear the same timing. Notes in the clip never move.
- DEVICE tab: a SWING knob after PAN (STRAIGHT, 51%..75%, double-click resets) with 1/16 and 1/8 keys for the pad's grid. Swung pads show "S" next to the choke/mute tags. A swing edit rebuilds the note schedule once the pointer lifts (same path as groove edits, no stop). One drag = one undo step.
- COMMIT GROOVE writes the clip/project groove into the straight pads' notes and leaves swung pads' notes as stored, because the pad keeps swinging them (writing it in as well would apply it twice). The played timing is the same before and after.

## Files
`crates/daw-core/src/{drum_rack.rs,groove.rs,lib.rs}`, `crates/daw-engine/src/session.rs`, `crates/daw-engine/tests/rt_no_alloc.rs`, `crates/daw-ui/src/{studio.rs,studio_groove.rs,studio_drum_rack.rs}`, `docs/FEATURE_MATRIX.md`.

## Tests added
`pad_swing_moves_only_that_pads_offbeats`, `straight_pads_follow_project_swing`, `pad_swing_replaces_a_clip_template_and_nan_is_straight`, `commit_leaves_swung_pad_notes_to_the_pad` (groove.rs); `pad_swing_round_trips_through_save_and_old_projects_load_straight` (drum_rack.rs); `session_voice_on_a_drum_rack_plays_the_swung_pad_late` (session.rs); `exported_swung_hat_pad_lands_late_and_the_kick_stays`, `pad_swing_shows_in_ghosts_and_survives_commit`, `pad_swing_change_is_one_undo_step` (studio_groove.rs).

## Manual test (Johnny)
1. Add a DRUM RACK track, load a factory kit, draw kick and closed hat on every 1/16, press play.
2. Open the DEVICE tab, click the closed-hat pad, turn SWING to about 66%: the hats swing, the kick stays straight; the pad shows "S".
3. Click 1/8 next to the knob: now only every second 1/8 hat is late.
4. Ctrl+Z: the swing is back where it was in one step. Double-click the knob: STRAIGHT.
5. Export WAV and listen: the export swings like playback. Save, reopen: the pad swing is still there.

## Known limits
- Pad swing is plain swing only (no templates per pad).
- COMMIT GROOVE does not write pad swing into the notes (see above); the pad keeps applying it at playback.
- Not yet checked on speakers.
