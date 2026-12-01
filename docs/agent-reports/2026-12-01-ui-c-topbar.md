# UI C: arrangement GRID selector and split time signature (2026-12-01)

## What changed
- Top bar row 2: the SWING knob/readout/grid key is replaced by **GRID**: a dot-matrix readout of the arrangement grid (4BAR, 2BAR, 1BAR, 1/2 .. 1/32), click for a list of all 8, scroll or the ‹ › keys to step finer/coarser, and a SNAP key (same as Q). All choices go through `apply_grid_choice`, like the right-click Grid menu.
- The lanes now draw the chosen grid: one dot per grid step (snap on or off), bar lines as before; when steps would be closer than 6 px the next coarser grid is drawn. With a 2- or 4-bar grid the brighter bar rule follows the grid.
- The grid is remembered in `~/.config/rustie/arrange-grid` (not in the project, no undo entry).
- Top bar row 1: the "4/4" left the TEMPO LCD (now BPM only). A new block after it has two rows, BEATS/BAR (1-16) and BEAT VALUE (1/1, 1/2, 1/4, 1/8, 1/16): drag or scroll the value, click it for a list, or use the small ‹ › keys. Each change is one undo step; locked while recording.
- Project swing in older songs still plays. In the piano roll GROOVE section, PROJECT reads "PROJECT · STRAIGHT" when there is no swing; otherwise it shows "SWING 60% 1/16" and a RESET key.
- Top bar now has three size tiers (full from 1640 px, the previous compact sizes from 1460 px, slightly smaller keys/LCDs/scope below 1460 px) so the hover readout still fits at 1280 px.

## Files
`crates/daw-ui/src/studio_views.rs`, `studio_editing.rs`, `studio_groove.rs`, `studio.rs`, `ember_grid.rs` (keys under 24 pt draw no LED), `docs/FEATURE_MATRIX.md`.

## Tests added
`grid_selector_steps_through_all_eight_resolutions_in_order`, `visible_grid_follows_the_choice_and_coarsens_when_too_dense`, `grid_change_never_changes_project`, `snap_uses_selected_grid_for_clip_moves`, `time_signature_controls_change_numerator_and_denominator_independently` (drives the real top bar, then undo), `tempo_lcd_shows_only_the_bpm`, `old_project_with_project_swing_still_swings`. Removed `swing_knob_scale_round_trips` (knob gone).

## Manual test (Johnny)
1. Click the GRID readout, choose 1 bar; drag a clip: it lands on bars. Press Q: the SNAP key goes dark, clips move freely, the dots stay.
2. Press › / ‹ next to GRID and zoom in and out: the lane dots follow the grid and never turn into a smear.
3. Restart Rusty: the grid you chose is still selected.
4. Click › on BEATS/BAR (4/4 to 5/4), then drag BEAT VALUE up once (5/8): the ruler and metronome follow. Ctrl+Z twice returns to 4/4.
5. Open an old song that had swing: it still swings; the piano roll shows SWING 60% and RESET.

## Known limits
- Snap-to-grid moves stay anchored to absolute ticks, so in 3/4 a 1/2 grid does not restart at each bar (same as before).
- At 1280-1459 px the row-1 keys, LCDs and scope are a little smaller than before to make room for the new block.
