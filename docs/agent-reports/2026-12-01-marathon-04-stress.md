# Rustie Agent Report: 2026-12-01 / Marathon 04 (stress harness and profiling)

> **Status:** Harness, smoke tests and two UI fixes done. Engine hot spots measured and reported; the graph-swap ones belong to brief 05.
> **Agent and date:** Claude, marathon run, 1 December 2026 (UTC)

## What changed

| Area | Files | Change |
| --- | --- | --- |
| Engine stress binary | `crates/daw-engine/examples/stress.rs`, `crates/daw-engine/tests/support/stress_scenes.rs` | `cargo run --release -p daw-engine --example stress -- <beat\|big\|churn\|session\|automation\|big-automation\|profile\|all> [--seconds N] [--threads 0,1,3]`. 128-frame callbacks at 48 kHz through `process_interleaved_at`; prints mean/p50/p99/max as % of the 2.667 ms deadline and callbacks over 100%. `churn` renders an untouched copy in lockstep and counts differing blocks (> -40 dBFS outside the 256-frame fades) and clicks; also RSS before/after. `big` ends with a per-node CPU table. |
| Per-node profile | `crates/daw-engine/src/graph.rs` | `AudioGraph::render_block_profiled` and `node_ids` (diagnostic twin of `render_block`; not used by the callback). |
| Smoke tests | `crates/daw-engine/tests/stress_smoke.rs` | 5 s `churn` (and 2 s on a render worker) inside `assert_no_alloc`: no panic, no allocation, finite, peak <= 1.0. 1 s of 48 Session clips relaunching every 1/16, allocation-free. |
| UI stress | `crates/daw-ui/src/studio_stress_tests.rs` (included from `studio.rs`) | 128 tracks, 4,000 clips, 64 automation lanes. Ignored benchmark `studio_stress_benchmark`; CI tests: compile < 250 ms (debug) and per-frame shapes of 128 tracks < 2x those of 16. `RUSTIE_STRESS_OUT=dir` keeps the project. |
| Fix: Arrangement frame | `crates/daw-ui/src/studio_views.rs` | Rows scrolled out of view and off-screen clips get no widgets or paint (rows still report spans and clip rectangles for band selection; selected or dragged clips keep their widget). |
| Fix: Mixer frame | `crates/daw-ui/src/studio_track_management.rs` | Off-screen channel strips only reserve their size. |

## Numbers (4-core cloud container, shared with another worker's builds; maxima and over-100% counts are mostly scheduler preemption of a non-real-time thread)

| Scenario | Threads | Mean | p50 | p99 | Over 100% |
| --- | --- | --- | --- | --- | --- |
| beat (16 tracks, 300 s) | 0 / 1 / 3 | 15.0 / 8.3 / 9.7% | 13.8 / 7.4 / 10.1% | 24.3 / 18.1 / 19.0% | 49 / 209 / 155 |
| big (128 tracks, 300 s) | 0 / 1 / 3 | 109.7 / 68.2 / 55.7% | 103.3 / 56.6 / 30.3% | 181 / 199 / 332% | 74,601 / 13,111 / 14,963 |
| churn (300 s) | 0 / 1 / 3 | 14.2 / 9.9 / 13.7% | 10.1 / 7.0 / 10.3% | 163 / 56 / 110% | 2,427 / 981 / 1,210 |
| churn, quiet re-run (60 s) | 0 / 3 | 10.3 / 6.4% | 9.6 / 5.3% | 24.3 / 24.1% | 6 / 8 |
| session (48 tracks, 120 s) | 0 / 1 / 3 | 62.4 / 40.1 / 27.1% | 51.3 / 33.6 / 20.5% | 214 / 162 / 169% | 2,263 / 693 / 1,463 |
| automation (16 lanes) | 0 / 1 / 3 | 18.4 / 18.8 / 18.9% | 15.9 / 16.2 / 16.4% | 31.6 / 32.9 / 32.2% | 569 / 571 / 122 |
| big-automation (64 lanes) | 0 / 1 / 3 | 134.5 / 132.5 / 132.8% | 124.7 / 124.3 / 124.3% | 214 / 221 / 213% | ~112,400 each |

Churn: 2,999 graph swaps, 1,199 sequencer swaps, 60,000 live notes, none refused, no queue overflow; 94.6% of blocks differ from the untouched render (largest -5.4 dBFS), 4,431 clicks in 5 minutes; RSS flat (55 MiB).

UI thread, release, 128 tracks / 4,000 clips / 64 lanes: graph compile 0.7 ms, schedule 5.1 ms, whole live edit 7.9 ms, snapshot 0.3 ms, serialize 14 ms (6.6 MB, worker thread), load 17 ms. Frames: Arrangement 29 ms -> 1.0 ms, Mixer 36 ms -> 1.2 ms, Session 4.3 ms.

## Top 5 hot spots

1. Gain/pan ramps (automation lanes, fader ramps) switch the whole graph to per-frame rendering and turn multi-core off: `big-automation` is 133% of a core at 0, 1 or 3 workers, against 56% for `big` at 3. Fix idea: ramp inside the block (per node, sample-exact) instead of `block_len` returning 1. Not changed here (engine block/fade code is being reworked by brief 05).
2. Live graph swap (brief 05's area): every swap restarts voices, reverb tails and compressors, so 94.6% of blocks differ and about 15 clicks/s under churn; the 256-frame crossfade renders both graphs per frame.
3. Arrangement/Mixer frames at 128 tracks: 29 / 36 ms. Fixed (above).
4. Session: every clip node runs its source and effects while stopped (gate 0 applied after effects), so 48 tracks x 2 clips cost 51% of a core single-threaded.
5. Heaviest node kind: DRUM RACK + EQ8 + COMP, about 1.5–1.9% of a core per track (per-sample loop over 16 pads' voice slots). No single track comes near a core; 128 tracks need about 110% of one core, so `big` only fits with workers.

## How Johnny tests it

1. Open a big project (or `RUSTIE_STRESS_OUT=/tmp/stress cargo test --release -p daw-ui studio_stress_benchmark -- --ignored`, then `daw-ui --project /tmp/stress/stress.rusty.json`).
2. In the Arrangement, scroll up and down quickly: scrolling stays smooth.
3. Drag a clip and move the pointer past the edge of the view, then release: the clip lands where you let go.
4. Drag a selection band over clips, including some scrolled out of view: they are selected.
5. Open the Mixer and scroll sideways: strips appear without stutter; fader moves still work.

## Known limits

- Callback timings were taken while another worker compiled on the same 4 cores; p50/p99 are usable, maxima are not.
- The real app was not run under Xvfb: no PulseAudio in the container, and time was short.
- Hot spots 1, 2 and 4 are measured, not fixed.
