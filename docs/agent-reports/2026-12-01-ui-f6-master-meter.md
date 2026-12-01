# Rustie Agent Report: 2026-12-01 / UI F6 (stereo master meter and real master scope)

> **Status:** Implemented. Manual visual check on the PC pending.
> **Agent and date:** Claude, UI refinements run, 1 December 2026 (UTC)

Why it happened: the mockup's stereo meter and waveform scope needed engine data that the first implementation did not expose, so the UI drew a mono peak and a peak envelope instead.

## What changed

| Area | Files | Change |
| --- | --- | --- |
| Engine telemetry | `crates/daw-engine/src/engine.rs`, `crates/daw-engine/src/lib.rs` | `current_peak_left_bits` / `current_peak_right_bits` per callback block, read after sanitizing (mono device: both = the mono output). New `ScopeRing` (1024 `AtomicU32`, single producer, index published with Release): the callback pushes `(L+R)*0.5` every 4th frame. `current_peak_bits` and `output_peak_bits` unchanged. |
| UI state | `crates/daw-ui/src/studio.rs`, `crates/daw-ui/src/studio_meters.rs` | `master_meter` replaced by `master_meter_left` / `master_meter_right`; `scope_history` removed; reused `scope_buffer` (512) and `scope_samples` vectors. |
| Top bar | `crates/daw-ui/src/studio_views.rs` | OUT L/R · PEAK: two 30-dot ladders with L and R letters; help gives both channels in dBFS. SCOPE · MASTER: polyline of the newest 512 ring samples resampled to the scope width, via the existing `eg_scope` and `eg_scanlines`. Repaints at 16 ms only while playing or while a meter is still moving. |
| Mixer master strip | `crates/daw-ui/src/studio_track_management.rs` | The single vertical ladder is now two (L, R) in the same 18 px. |
| Session / Arrangement master rows | `crates/daw-ui/src/studio_session.rs`, `crates/daw-ui/src/studio_views.rs` | Single bar kept; shows the louder of L and R (same as before). |

## Tests added

- `engine::tests::stereo_peaks_follow_each_channel`
- `engine::tests::scope_ring_holds_latest_decimated_mono_samples`
- `hover_help_tests::top_bar_meter_shows_left_and_right`
- `rt_no_alloc` passes in release.

## How Johnny tests it

1. Start Rusty and play a project with a hard-panned track (pan fully left).
2. Top bar, right side: the top ladder (L) moves, the lower one (R) stays low.
3. Hover the meter: the readout shows L and R in dBFS.
4. Look at the scope left of the meter: a moving waveform line, not a mirrored bar pattern.
5. Stop: within about 1.5 s both meters fall and the scope goes flat.

## Known limits

- The scope shows about 43 ms of audio (512 samples at 48 kHz / 4), picked to the scope's pixel width, so very high frequencies alias on the display.
- While stopped with live input monitoring, the scope shows the monitored signal only while the meters are moving.
