# Marathon 08: Session View without the 48-clip limit (2026-12-01)

Branch `claude/project-thread-7mrvtd-08-session`.

## What changed
- **One node per Session track.** `daw-engine/src/session.rs::SessionLane` holds every slot clip of a track as prepared `SessionVoice` data (sorted events, controller resets, loop length, looped audio source), sorted by clip id. It plays at most one clip. A launch switches the active clip at the grid line inside the node. MIDI: all-notes-off and the clip's controller resets, then the next clip's events, on the track's single instrument. Audio: the outgoing clip fades out and the incoming clip fades in over 128 frames, with the incoming clip anchored on the grid frame. Track start and stop keep the post-effects 128-frame gate. Effects run once per track.
- **Launch item:** `SessionLaunch` now has 128 lane actions (`MAX_TRACKS`), 2 KB, and is still one atomic ring item.
- **Limits:** `MAX_SESSION_CLIPS` (48) is removed. Projects can now have 1,024 scenes (`MAX_SCENES`) and 8,192 Session clips (`MAX_SESSION_SLOTS`). "+ SCENE" is enabled up to 1,024. The grid already scrolls both ways (`ScrollArea::both`).
- **Meters:** each clip keeps its own `SlotMeter`, and the lane updates the meters of the active and pending clips. The UI is unchanged.
- **Node ids:** a MIDI lane has the id `2_000_000 + track id`. The live-MIDI monitor node stays at `track_midi_node`. The audio lane reuses `track_audio_node`.
- **Brief 05 (state_key):** a lane's state key combines the instrument key with `SessionLane::content_key()`, which covers the track position, the tempo clock and every clip's prepared content. Adoption moves the instrument and copies the playback state, audio anchors and meter readings. Session edits during playback now swap live (`studio_live_edit.rs`), and unchanged lanes keep their playing clip and voices.
- Project file shape is unchanged, so no migration was needed.

## Tests added
- `session::tests::switching_clips_crossfades_over_128_frames_from_the_grid_frame` (also covers track stop)
- `scene_launch_switches_128_tracks_on_the_same_frame`, `launch_item_stays_small_with_a_lane_per_track`
- `sixty_four_tracks_by_a_hundred_scenes_compile_to_one_node_per_track`: 64 lanes, ≤130 nodes, 6,400 meters
- `session_limits_are_scenes_and_a_sanity_bound_not_48`
- `session_fixture_renders_like_before_the_lane_refactor`: the v2 fixture plus an audio Session loop. The render hash is identical to main (a358e25).
- rt_no_alloc `one_hundred_twenty_eight_session_lanes_launch_every_sixteenth_for_ten_seconds`. The existing session rt tests were ported.
- live_state `adding_a_session_clip_on_b_keeps_the_clip_playing_on_a`, with a control case.

Result: 529 passed, 0 failed, 6 ignored.

## Manual test for Johnny
1. Open a song in Session and add scenes past 48 with **+ SCENE**. The grid scrolls.
2. Fill several cells on one MIDI track and launch them one after another at the Sixteenth grid. Only one clip plays at a time, and the switch happens on the grid.
3. Switch between two audio loops on one track and listen for clicks at the switch. There should be a short crossfade.
4. While a clip plays on track 1, add a clip on track 2. Track 1 should keep playing with no restart and no re-attack.
5. Use STOP ALL and CANCEL QUEUED. Both should behave as before.

## Known limits
- MIDI clips on one track share one instrument, so release tails from the outgoing clip ring into the next clip. Before this change, each clip had its own synth and its tail was cut within 128 frames.
- A lane being edited resumes its clip from the UI playhead, as the old restart path did. Its pending launch is lost.
- All of this is verified by render tests only; none of it has been played on the hardware yet.
