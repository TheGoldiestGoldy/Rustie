# Rustie Agent Report: 2026-12-01 / Maturity 1, stage 4 (multi-core rendering)

> **Status:** Partial. Brief 1 ships in stages. Done: benchmark (PR 16), live edits (PR 17), tracks as nodes (PR 18), block rendering (PR 19), multi-core rendering (this PR). Not done: per-node incremental live edits, block DSP inside effects.
> **Workspace:** `~/Projects/Rustie`
> **Agent and date:** Claude, maturity run, 1 December 2026 (UTC)

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Pull model and levels | `crates/daw-engine/src/graph.rs` | Block path pulls inputs from earlier nodes' output blocks (routes and keys, in the frame path's summing order); nodes grouped into dependency levels; `BlockJob` raw view with a documented ownership rule. | Working |
| Worker pool | `crates/daw-engine/src/parallel.rs` (new) | `RenderPool`: real-time workers, generation-tagged claim counter, spin-then-park, audio thread renders alongside and waits per level. `default_workers`, `RUSTIE_RENDER_THREADS`. | Working |
| Engine and driver | `engine.rs`, `driver.rs` | `RenderEngine::set_render_pool`; levels with 2+ nodes go to the pool. Driver starts the pool only if every worker gets real-time priority; `DriverInfo::render_workers`. | Working |
| Tests and bench | `tests/parallel_render.rs` (new), `tests/rt_no_alloc.rs`, `examples/render_bench.rs` | Bit-identical 24-track session with groups, keyed compressors, sends, a reverb return, notes, a gain change and a seek, uneven callback sizes; allocation-free audio thread; `RUSTIE_BENCH_THREADS`. | Working |

## 2. Before and after (`render_bench`, cloud, 4 cores; after = `RUSTIE_BENCH_THREADS=3`)

| Scenario | Single-core | Multi-core |
| --- | --- | --- |
| 80 tracks x 5 clips, EQ8 + comp per track | 34.8% | 12.4% |
| 48 tracks x 85 clips, EQ8 + comp | 22.0% | 6.8% |
| 126-node mix (90 clips, 35 SYN-1 with EQ8 + comp, master reverb) | 24.4% | 9.1% |
| Small: 4 tracks, EQ8 + comp | 1.7% | 0.8% |

The bench renders back to back, so workers stay spinning. In a real stream they park between callbacks and are woken each callback (a futex wake, typically tens of microseconds). That cost is not in these numbers.

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `cargo fmt --all -- --check` | Passed |
| Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | Passed |
| Rust tests | `cargo test --workspace --locked` (null sink, `RUSTIE_REQUIRE_AUDIO=1`) | 375 passed, 2 ignored (PR 19: 372) |
| Race stress | release build of `parallel_render`, 30 runs | All bit-identical |
| Audio output | Not heard; RT workers not tested (container has no RT) | Not tested |

## 4. Known issues and limitations

- Unsafe code: `BlockJob` and `RenderPool` share the graph across threads through raw pointers. Soundness rests on the ownership rule documented on `BlockJob` (one thread per node, levels ordered by acquire/release). Every block has a SAFETY comment. Not checked with Miri (not available here).
- The pool needs real-time workers. Without them Rusty renders single-core, which is safe but slower.
- A level with one heavy node (for example one track with many plug-ins) cannot be split.
- Ramps and crossfades still render per-frame on the audio thread alone.
- Live plug-in effects inside a node now process from a worker thread. They use the same lock-free ring as before, so this should be safe, but it has not been tried with real plug-ins.

## 5. What remains: next priorities

- P1: Per-node live edits (keep untouched instruments, tails and plug-ins through an edit).
- P2: Try on Johnny's PC: confirm workers get RTKit priority (`DriverInfo::render_workers` > 0) and xrun counts stay at 0.

## 6. Git state and deliverables

- Branch `claude/project-thread-85wwbu-01e-multicore`, stacked on PR 19.
