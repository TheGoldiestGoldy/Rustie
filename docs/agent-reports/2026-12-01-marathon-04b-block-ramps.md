# Rustie Agent Report: 2026-12-01 / Marathon 04b (gain and pan ramps inside blocks)

> **Status:** Done, tested headless; not yet heard on hardware.
> **Agent and date:** Claude, marathon run, 1 December 2026 (UTC)

## What changed

| Area | Files | Change |
| --- | --- | --- |
| Ramp curves | `crates/daw-engine/src/graph.rs` | Per-node gain/pan curves (`MAX_BLOCK` each, sized at build) with flags; `fill_ramp_curve` / `clear_ramp_curves`; `BlockJob::run_node` multiplies by the curve when set. |
| Engine | `crates/daw-engine/src/engine.rs` | `block_len` no longer returns 1 for ramps; `fill_ramp_curves` advances each ramp over the block with the per-frame arithmetic. The live-swap crossfade stays per-frame (brief 05's adoption code, unchanged). |
| Live input fix | `crates/daw-engine/src/graph.rs` | The block path now plays armed `LiveInput` sources while stopped, as the frame path did. Before, monitoring while stopped only worked during the arm ramp; `rt_no_alloc` caught it once ramps left the per-frame path. |
| Tests | `crates/daw-engine/tests/block_ramps.rs`, `tests/rt_no_alloc.rs` | Bit-identical vs one-frame callbacks: fader, pan, 128-frame launch ramp, ramps ending mid-block, retarget, clamp, many-segment automation, stop/play, 3 workers. Armed input heard after its ramp. 64 ramping nodes on 3 workers allocation-free. |

Route gain has no ramp command (`SetRouteGain` sets), so there was nothing to move.

## Numbers (`stress big-automation`, 128 tracks, 64 lanes, 60 s; shared 4-core box)

| Threads | p50 before -> after | p99 before -> after |
| --- | --- | --- |
| 0 | 124.7% -> 106.5% | 213.5% -> 187.0% |
| 3 | 124.3% -> 33.5% | 213.4% -> 93.8% |

## How Johnny tests it

1. Play a beat with 8 or more tracks.
2. Drag a fader up and down continuously for 10 seconds: no crackle, CPU display stays low.
3. Draw a volume automation lane with several points and play over it: the level follows smoothly.
4. Arm an audio track while stopped and speak: you hear yourself, and keep hearing yourself after a second.
5. Export the beat with automation and compare with playback: same.

## Known limits

- The live-swap crossfade (256 frames per edit while playing) still renders frame by frame.
- Single-threaded, 128 tracks still need more than one core.
