# 2026-11-29: Click-to-seek acceptance

Step 2 of the Ember/Grid + Beta 1 sequence.

## What I implemented

- I reviewed the unfinished seek work (`studio.rs::seek_to_frame`, `studio_views.rs` ruler, lane and clip handlers). The behaviour was complete: release-click seeks on the ruler, empty lanes and clip bodies. Trim edges, drags and Shift-clicks never seek. Seeks while playing in Arrangement use the in-stream barrier. Other seeks move the start point and rebuild playback, which now reuses the open stream (step 1).
- The missing piece was acceptance evidence. I added:
  - A widget test, `empty_lane_click_seeks_to_the_exact_frame_after_zoom_and_scroll`. On a real Arrangement with an empty track, it scrolls horizontally, clicks at three zoom levels and checks the exact frame, and checks that no clip gets selected.
  - A repeated-seek measurement in `--probe-transport`: 20 seeks while playing, failing above 50 ms.
- **Bug found while smoke-testing the GUI.** The piano-roll key labels computed the octave as `pitch / 12 - 1` on a `u8`. A debug build panicked as soon as MIDI notes 0 to 11 were drawn, and a release build would label them "C255". Fixed by doing the arithmetic as `i32` (`studio_piano.rs`).

## Verification

- `cargo test --workspace --locked`: 179 passed, 0 failed.
- Strict Clippy and fmt pass.
- Probe at 48 kHz on a virtual sink, worst of 20 seeks: 9.87 ms (64 frames), 15.38 ms (128 frames), 14.73 ms (512 frames).
- The debug GUI now starts under Xvfb. The warm output stream showed up as a PulseAudio sink input while the app was idle.
- **Not tested:** hearing MIDI and audio resume at the new position, and clicking with a real mouse.

## Known issues

- Sharp note names show as boxes in the piano roll because the default egui font has no ♯ glyph. This will be fixed by the font change in the design foundation step.

## Git

Commit on `claude/project-thread-3mmu64`, draft PR #4. Not merged.
