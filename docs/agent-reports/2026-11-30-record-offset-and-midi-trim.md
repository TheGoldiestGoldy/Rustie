# Recording offset and MIDI trim leftovers (2026-11-30)

Owner feedback after testing the Ember/Grid build: recorded takes started
about two seconds after REC and stayed that far off the beat, and MIDI
clips still showed leftover notes after a resize or cut.

## Recording offset

- Cause: `start_recording` read the arm frame from the engine telemetry
  right after queueing Seek and Play. The engine applies those on its next
  callback, so the frame read was the position where playback last
  stopped. The take was placed there.
- Owner log (`~/.cache/rusty/launcher.log`) showed capture alignment was
  fine (first capture 2–5 ms after arm, output delay about 13 ms); only the
  arm frame was stale.
- Fix: wait for the engine to run two callbacks (max 500 ms) before
  reading the arm frame. The engine bumps `callbacks` with Release after
  storing the frame positions.
- Test: `reported_project_frame_is_stale_until_the_next_callback_applies_seek_and_play`
  in `daw-engine`.

## MIDI leftovers

- Cause: a right trim kept notes past the new end as hidden ghosts. They
  stayed visible in the piano roll past the clip end.
- Fix: a right trim now crops the notes (drop notes at or past the end,
  shorten crossing notes), matching left trim and split.
- Test: `midi_right_trim_drops_cut_notes_and_shortens_crossing_ones`.
- Checked in an Xvfb run: right trim, left trim and split on the demo clips
  leave no notes outside the clip in Arrangement, Session or the piano roll.
- Not done: controller lanes (new in the MIDI extras merge) are not cropped
  by trims or splits yet.

## Verification

fmt, strict Clippy, `cargo test -p daw-ui -p daw-engine` (all pass).
Owner check: record over the click and confirm the take sits on the beat.
