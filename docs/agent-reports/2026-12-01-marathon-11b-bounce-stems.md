# Marathon 11b: tap tempo (bounce, stems, count-in not done)

## What changed
- TAP key after the TEMPO LCD (`crates/daw-ui/src/studio_tap_tempo.rs`, wired in `studio_views.rs`, `studio.rs`).
  Tempo = average interval of the last four taps (three gaps), clamped 20-300 BPM, rounded to 0.1.
  A pause over 2 s starts a new burst. The history treats a live burst as one gesture, so one burst is one undo step.
  The LED is lit while a burst is live. Disabled while recording.
- Narrowest top-bar metrics (< 1460 px): mode key 34->30, transport key 31->28, scope 72->56, meter 84->80, so the hover readout still fits at 1280 px.

## Tests
- `tap_tempo_averages_the_last_four_taps_and_resets_after_two_seconds`
- `a_tap_burst_is_one_undo_step`
- Existing top-bar fit test passes at 1100/1280/1366/1540/1920 px.

## Manual test
1. Open Rusty, note the tempo (120.0).
2. Click TAP four times at about 100 BPM: the tempo LCD follows after the second tap.
3. Wait 2 s, then press Ctrl+Z once: the tempo returns to 120.0.
4. Tap again after a long pause: the first tap alone does not change the tempo.
5. Start recording: TAP is greyed out.

## Known limits / not done
- Count-in, export stems and bounce to audio were not built (usage-limit interruption; deadline). A count-in WIP design existed (arm capture ahead at the record frame, accept only the straddling buffer's tail) but was not shipped.
