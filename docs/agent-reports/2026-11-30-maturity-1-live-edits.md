# Rustie Agent Report: 2026-11-30 / Maturity 1, first stages (benchmark, live edits)

> **Status:** Partial. Brief 1 is shipping in stages. Done: the render benchmark (PR 16) and live graph swaps so edits no longer stop Arrangement playback (this PR). Not done: block rendering, tracks as nodes (48-clip cap), true incremental edits, per-track ramps, multi-core rendering.
> **Workspace:** `~/Projects/Rustie`
> **Agent and date:** Claude, maturity run, 30 November 2026 (UTC)

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Benchmark | `crates/daw-engine/examples/render_bench.rs` | Four scenarios through `process_interleaved`, % of one core. | Working (PR 16) |
| Live swap (engine) | `crates/daw-engine/src/engine.rs`, `graph.rs`, `driver.rs` | `Controller::replace_graph_live` / `AudioDriver::replace_graph_live`; adoption keeps transport, loop, queued commands; drops queued arrangement events; rebases the arrangement clock; 256-frame crossfade; old graph retired after the fade. | Working |
| Live swap (app) | `crates/daw-ui/src/studio_live_edit.rs` (new), `studio.rs`, `studio_views.rs`, `studio_recording.rs` | `restart_for_edit` tries the live swap during Arrangement playback; MIDI rescheduled from the swap frame once adopted; `restart_stream` keeps the full restart for backend changes and pre-recording monitor routing. All 34 call sites benefit without changes. | Working (tests) |
| Tests | `crates/daw-engine/tests/live_swap.rs` (new), `tests/rt_no_alloc.rs`, `studio_live_edit.rs` | Transport keeps going, timeline rebased, no step at the swap, old graph retired, queued commands survive; allocation-free adoption, fade and retirement; app-level edit while playing (runs against a real stream when one exists; `RUSTIE_REQUIRE_AUDIO=1` makes a missing device a failure). | Working |

## 2. Measurements

`cargo run --release -p daw-engine --example render_bench` on main (cloud, 4 cores): 80 clips 3.8%, 80 clips with EQ8 + comp 24.6%, 126-node mix 21.1%, 400 clip nodes refused (TooManyNodes). Render cost is unchanged by this PR (live swaps cost one extra graph render for 256 frames per edit).

| Measure | main | This PR |
| --- | --- | --- |
| Edit while playing | transport stops, graph rebuilt, playback restarts from the playhead (tails and held notes cut, no fade) | transport keeps running; 256-frame (5.3 ms) crossfade; held notes re-struck |
| Largest sample step at a swap (tone test) | not measured | within one tone step (no click) |

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `cargo fmt --all -- --check` | Passed |
| Rust tests | `cargo test --workspace --locked` | 366 passed, 2 ignored (main: 361, 2) |
| Clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| App-level live edit | `RUSTIE_REQUIRE_AUDIO=1 cargo test -p daw-ui --locked live_edit` with a PulseAudio null sink in the container | 2 passed |
| Audio output | Null sink only | Not heard |

## 4. Known issues and limitations

- Whole-graph swap, not incremental: every node is rebuilt, so voices and tails restart at the edit and live plug-in workers are respawned (plug-in tracks drop out briefly, as before). Unchanged plug-ins keeping their process needs per-node edits.
- Session playback and recording still restart.
- MIDI events between the swap and the UI's next frame are sent slightly late (at most one UI frame).
- The 48-clip/48-track limit, block rendering, per-track ramps and multi-core rendering are untouched.

## 5. What remains: next priorities

- P1: Tracks as nodes (lift the 48-clip and 128-node caps) and per-node live edits that keep untouched instruments, tails and plug-ins running.
- P1: Block rendering with sub-block event splitting, then the worker pool.

## 6. Git state and deliverables

- Branches: `claude/project-thread-85wwbu-01-engine-core` (PR 16, benchmark), `claude/project-thread-85wwbu-01b-live-edits` (this PR, on top of the benchmark).

## 7. Next-agent handoff

Agents 2 and 3 can build on `replace_graph_live` for now; a per-node edit API is the next stage of brief 1.
