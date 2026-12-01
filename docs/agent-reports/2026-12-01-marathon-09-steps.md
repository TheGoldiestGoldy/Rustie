# Marathon 09: drum step sequencer (2026-12-01)

## What changed
- New STEPS view (`crates/daw-ui/src/studio_steps.rs`) over the selected MIDI clip's notes on a DRUM RACK track. A PIANO / STEPS key pair in the editor header switches views. New drum clips open in STEPS. The choice is saved per clip as `MidiClip.step_view: Option<bool>`, which is `serde(default)`, is skipped when `None`, and is ignored by playback.
- Rows: the rack's 16 pads, pad 1 on top, with pad names. M toggles the drum rack's own pad mute. Click a name to hear the pad (the existing audition path) and select its row.
- Columns: one per step of the top-bar GRID (1/4 to 1/32). Bar-sized grids use 1/16. Beats are shaded and bar lines numbered. The 1-4 keys set how many bars fit the view; scroll sideways for the rest.
- Click toggles a step (velocity 100, one step long). Drag paints, and the first cell decides whether the stroke adds or clears. Shift-click accents (127). Off-grid notes show dim with an offset tick, and a click deletes them without moving them.
- Velocity strip for the selected pad: drag across the bars.
- Playhead column: in the Arrangement it uses the piano roll's source, and in Session the slot meter.
- Edits change the project at once and reach the sound through `restart_for_edit` (the piano roll's path, a live swap in the Arrangement) when the pointer lifts. One stroke is one undo step.

## Tests added (`step_sequencer_tests`, headless egui)
`a_new_drum_clip_opens_in_steps_and_remembers_piano`, `toggle_adds_one_note_removes_it_and_each_is_one_undo_step`, `shift_click_accents_and_paint_over_eight_cells_is_one_undo_step`, `off_grid_notes_show_dim_are_never_moved_and_click_deletes_them`, `grid_1_32_and_1_8_map_clicks_to_the_right_ticks`, `velocity_strip_drag_sets_the_selected_pads_steps_in_one_undo_step`, `m_key_mutes_the_drum_rack_pad_and_a_pad_click_selects_its_row`, `step_edit_reaches_the_compiled_schedule`. The playing half of the last test is skipped in CI, which has no audio device. Workspace: 557 passed, 0 failed, 7 ignored. fmt and clippy are clean. No engine code changed.

Screenshot (Xvfb capture of the real app): `docs/screenshots/2026-12-01-step-sequencer.png`.

## Manual test (Johnny)
1. In the Library, add DRUM RACK, draw a MIDI clip on that track and select it. The editor shows STEPS.
2. Click steps 1, 5, 9 and 13 on KICK, or drag along the row.
3. Click steps 5 and 13 on SNARE. Click or drag the off-beat steps (3, 7, 11, 15) on CLOSED HAT.
4. Press Space. Click or Shift-click steps while the song plays: each change is heard on the next pass, and the column under the playhead is lit.
5. Click PIANO: the same notes appear with pad names. Ctrl+Z undoes one stroke at a time.

## Known limits
- There is no keyboard navigation. Focus handling was ambiguous, and Space stays with the transport.
- Switching between PIANO and STEPS is a project change, so it makes its own undo entry.
- In Session, an edit restarts playback, which is the piano roll's existing behaviour there.
- Not checked by hand: the mouse feel and the sound through speakers.
