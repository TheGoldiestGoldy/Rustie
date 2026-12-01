# Rustie Agent Report: 2026-12-01 / UI refinements E (channel select + Copy / Duplicate / Paste)

> **Status:** Implemented, GUI check by Johnny pending.
> **Branch:** `claude/project-thread-5ktapc-e-channel-copy`
> **Agent and date:** Claude, UI refinements run, 1 December 2026 (UTC)

## What changed

- **Double-click a channel header** (Arrangement header or name, Session column header, Mixer strip name): selects the track, puts the channel in focus and opens the bottom CHANNEL tab (instrument or input, effects, plug-in insert; drum rack, sampler and native devices show their own editor there). The Devices window tab follows the same device.
- **Selected look:** ember gradient fill (`EG_EMBER` at 8 % to transparent, `eg_selected_header`) and ember name in the Arrangement header and Session column header; the colour bar stays. The Mixer strip keeps its ember border and now shows an ember name too.
- **Channel menu** (right-click a header, lane, Session slot or clip): "Copy channel Ctrl+C", "Duplicate channel Ctrl+D", "Paste channel Ctrl+V" above "Rename track…". Paste is disabled until a channel is copied ("Copy a channel first.").
- **Edit focus:** a header click or the channel menu focuses the channel; a clip or lane click focuses clips. Ctrl+C / V / D then act on the channel or on clips. Ctrl+X does nothing on a channel; clip cut is unchanged.
- **Copies:** a clone of the whole `Track` with a new track ID and new IDs for every clip and Session clip, named "<name> copy" ("<name> copy 2" if taken), not armed, same group. Sidechain keys the copy uses are kept; tracks keyed from the original keep the original. Running CLAP/VST3 state is captured from each of the source's plug-in workers first (same call Save uses), so the copy gets the current plug-in settings; the source's saved state is left as it was. Groups copy as an empty bus. Duplicate goes right below the source and selects the copy; Paste goes below the clicked/selected track (grouped copies stay inside their group block) and keeps the selection. 128-track limit: "Track limit reached". Each action is one undo step.

## Files

`crates/daw-ui/src/studio_channel_clipboard.rs` (new), `studio.rs`, `studio_track_management.rs`, `studio_views.rs`, `studio_session.rs`, `studio_clip_management.rs`, `studio_editing.rs`, `ember_grid.rs`, `docs/FEATURE_MATRIX.md`.

## Tests added

`duplicate_channel_copies_everything_with_new_ids`, `editing_duplicate_leaves_original_unchanged`, `paste_creates_new_channel_never_overwrites`, `ctrl_d_with_channel_focus_duplicates_channel_and_with_clip_focus_duplicates_clip`, `channel_duplicate_undo_and_redo`, `double_click_header_selects_and_opens_channel_tab`, plus `group_channel_copies_as_an_empty_bus`, `track_limit_stops_duplicate`, `channel_menu_lists_copy_duplicate_paste_before_rename`.

## How Johnny tests it

1. Double-click a MIDI track's header: it turns ember and the CHANNEL tab shows its instrument and effects.
2. Press Ctrl+D: "<name> copy" appears right below with the same clips, instrument, effects and mixer settings.
3. Change a knob or a note on the copy; the original does not change. Ctrl+Z removes the copy, Ctrl+Y brings it back.
4. Right-click another track, Copy channel; right-click a third track, Paste channel: a new channel appears below it, nothing is replaced.
5. Click a clip, press Ctrl+D: the clip is duplicated, not the channel.

## Known limits

- No vertical auto-scroll on double-click (the header is already on screen when you double-click it).
- Plug-in state capture waits up to 1.2 s per plug-in, as on Save; if the worker does not answer, the copy uses the last saved state and a warning says so.
- Pasting twice into the same spot puts the newer copy directly below the target, above the earlier one, because the selection does not move on paste.
- The channel clipboard lasts until the app closes. A copied track whose group was deleted since is pasted ungrouped.
