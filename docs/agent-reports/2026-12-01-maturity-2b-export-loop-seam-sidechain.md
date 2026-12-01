# Rustie Agent Report: 2026-12-01 / Maturity 2, stage 2 (export on the engine, loop seam, sidechain timing)

> **Status:** Partial. Brief 2 ships in stages. Stage 1 (PR 22, merged) moved the arrangement into an audio-side sequencer. This stage does scope items 7 (export equals playback), 8 (sidechain delay compensation) and 9 (loop seam). Still open for stage 3: per-block controller curves (4) and live MIDI timestamps (5).
> **Workspace:** `~/Projects/Rustie`
> **Agent and date:** Claude, maturity run, 1 December 2026 (UTC)

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Offline render | `crates/daw-engine/src/offline.rs` (new), `lib.rs`, `parallel.rs` | `render_offline(graph, frames, setup, write)`: a fresh `RenderEngine` plays the graph from frame 0 through the normal block path and hands out interleaved chunks of at most 1,024 frames. Worker threads come from the new `RenderPool::start_offline` (normal priority, never real-time). | Working |
| Export | `crates/daw-ui/src/studio_export.rs` | `render_mix_to_wav` attaches the compiled `ArrangementSchedule` as the graph's sequencer, mutes the metronome with a setup command and streams chunks to the WAV writer. The 30-minute cap is replaced by the WAV format limit (about 4 GB). Live-insert refusal kept for brief 3. | Working |
| Loop seam | `crates/daw-engine/src/graph.rs`, `engine.rs` | `LoopSeam` per clip lane: over the last 5 ms before the loop end, the lane crossfades into the audio leading up to the loop start. `EngineCommand::SetLoopCrossfade` changes the length; 0 is the old hard cut. Set on loop change and graph adoption. | Working |
| Sidechain PDC | `crates/daw-engine/src/graph.rs` | Key routes count toward a node's input latency. Each key route gets its own delay line; when the key is the slowest input the node's own source is delayed instead. Frame and block paths share the lines. | Working |
| Callers | `studio_sidechain.rs`, `studio_recording.rs`, `studio_drum_rack.rs`, `studio_groove.rs` | Updated to the new `render_mix_to_wav` signature. | Working |
| Benchmark | `crates/daw-engine/examples/export_bench.rs` (new) | 5-minute 40-track song, old per-frame export path against `render_offline`. | Working |
| Tests | `offline.rs` unit tests, `studio_export.rs`, `tests/loop_seam.rs` (new), `graph.rs` unit tests, `tests/rt_no_alloc.rs` | Export equals a 441-frame playback capture with volume fade and pan sweep; offline equals a 333-frame capture and clamps; setup commands and writer errors; 45-minute streamed render; loop seam removes the step and leaves other frames alone; key behind 512-sample latency ducks on the same frame; fast key waits for a slow destination; allocation-free loop crossfade. | Working |

## 2. Before and after

| Measure | Before (main after stage 1) | After |
| --- | --- | --- |
| Export versus playback | Own note-only path: no volume or pan automation, no controller lanes, no clamp | Sample-identical to a playback capture, automation included (test) |
| Longest export | 30 minutes | No cap below the WAV 4 GB limit; 45 minutes streamed in 1,024-frame chunks (test) |
| Export time, 5-minute 40-track song, 4 cores, release | 41.3 s (per-frame path) | 22.2 s (`export_bench`) |
| Largest sample step at a loop wrap through a sustained tone | Above 0.5 (hard cut) | Below 0.08 with the 5 ms seam (test) |
| Key timing behind a 512-sample plug-in | Key 512 samples early | Same frame as with no latency (test) |

These are test and benchmark results from the cloud machine. Nothing was heard on hardware yet.

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `cargo fmt --all -- --check` | Passed |
| Clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| Rust tests | `cargo test --workspace --locked` (PulseAudio null sink, `RUSTIE_REQUIRE_AUDIO=1`) | 445 passed, 5 ignored (436 before) |
| Allocation guard, release | `cargo test -p daw-engine --release --locked --test rt_no_alloc` | 25 passed (24 before) |
| Third-party notices | `python3 scripts/generate-third-party-notices.py --check` | Passed |
| Benchmark | `cargo run --release -p daw-engine --example export_bench` | 41.3 s before, 22.2 s after |
| App launch/UI | Not launched in the cloud | Not tested |
| Audio output | Not heard | Not tested |

## 4. Known issues and limitations

- Export still refuses projects with an enabled live CLAP/VST3 insert. Brief 3 adds the plug-in path; export is now one engine path, so it only needs the plug-in nodes in the compiled graph.
- The loop seam covers audio clips only. Instruments and effect tails still jump at the wrap (their held notes are released and chased, as in stage 1).
- Moving the loop bracket while playing still re-seeks at the playhead, which resets voices and tails.
- Live MIDI input is still applied once per audio buffer; controller lanes are still pre-expanded into steps every 1/128 note. Both are stage 3.

## 5. What remains: next priorities

- P1: Live MIDI timestamps (stage 3): stamp events in the MIDI callback, play and record them at that time.
- P2: Controller curves evaluated per block (stage 3).
- P1: Brief 3, plug-in hosting, including export through live inserts.

## 6. Git state and deliverables

- Branch `claude/project-thread-85wwbu-02b-export`, based on `main` after PR 22. Commits: export on the engine, loop seam, sidechain latency compensation, docs.

## 7. Next-agent handoff

Read `docs/AUDIO_ENGINE.md`, sections "Offline export", "Loop seam" and "Sidechain latency compensation". To add something to export, add it to the graph or the schedule: `render_offline` has no separate path to keep in sync.
