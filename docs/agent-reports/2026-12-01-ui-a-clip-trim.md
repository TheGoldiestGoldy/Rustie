# Rustie Agent Report: 2026-12-01 / UI refinement A (non-destructive clip trim)

> **Status:** Implemented; owner check pending.
> **Branch:** `claude/project-thread-5ktapc-a-clip-trim`

## What changed

- Dragging a clip edge in the Arrangement now only moves the clip's window over its content. MIDI right trims change only the clip length; left trims and extends shift notes and controller points by the same amount, keeping their lengths. Nothing is deleted, so dragging back out restores everything exactly. The only left limit is the start of the timeline. Audio trims were already non-destructive and keep their limits (the source file's ends).
- MIDI notes and controller points outside the window are kept but hidden: they do not play (arrangement, Session, plug-in render), do not export to MIDI, and are not shown, selected or edited in the piano roll. A note that starts before the window is silent, so it is not drawn either.
- Controller playback is windowed to the clip: the curve's value at tick 0 plays, hidden points do not (`ControllerLane::crop` now inserts the edge point whenever points lie before the cut).
- Split keeps hidden-left notes and controller points with the left clip and gives hidden-right ones to the right clip.
- The Arrangement draws clip content anchored to the timeline. While an edge is dragged, the waveform no longer stretches or slides, and MIDI notes appear and disappear live as the window changes.
- New clip-menu item for MIDI clips: **Stretch ▸ Double length ×2 / Half length ×½** (scales the clip, notes and controller points).
- The edge hover help now says "Drag to trim or extend. Content stays in place; trimmed parts come back when you drag out again."

## Files

`crates/daw-core/src/controllers.rs`, `crates/daw-ui/src/studio_clip_management.rs`, `crates/daw-ui/src/studio_views.rs`, `crates/daw-ui/src/studio_piano.rs`, `crates/daw-ui/src/studio_editing.rs`, `crates/daw-ui/src/studio_plugin_render.rs`, `docs/FEATURE_MATRIX.md`.

## Tests added

`midi_right_trim_then_extend_restores_every_note_and_controller`, `midi_left_trim_then_extend_restores_every_note`, `midi_left_extend_past_earliest_note_reveals_empty_time`, `hidden_notes_are_silent_in_schedule_and_export`, `split_keeps_hidden_notes_on_the_right_side`, `stretch_double_then_half_is_identity_for_even_ticks`, `undo_after_midi_trim_restores_clip`, `audio_trim_preview_columns_map_to_fixed_source_frames`, `midi_preview_window_follows_the_dragged_edge` (all in `studio_clip_management.rs`); `hidden_points_are_windowed_out_of_playback`, `shifted_moves_every_point_without_cropping` (`controllers.rs`). The old destructive-trim tests were removed with `trim_midi_left` and `trim_midi_right`.

## How Johnny tests it

1. Open the demo song and go to the Arrangement.
2. Drag a drum or synth clip's right edge in to half its length, then out again: the same notes are back.
3. Drag the same clip's left edge in, then out past where the first note was: notes stay in place and empty time appears before them.
4. Drag the left edge of an audio clip in and out slowly: the waveform does not move or stretch while you drag.
5. Right-click a MIDI clip, choose Stretch ▸ Double length ×2: it plays at half speed; Ctrl+Z undoes it.

## Known limits

- Audio clips have no time-stretch; only MIDI clips get the Stretch item.
- The piano roll's controller lane still shows controller points outside the clip (before tick 0 or in the dimmed area past the end); they are kept and do not play.
- Projects whose notes were deleted by earlier destructive trims cannot get them back.
