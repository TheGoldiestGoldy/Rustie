# Rustie Agent Report: 2026-12-01 / Maturity 1, stage 3 (block rendering)

> **Status:** Partial. Brief 1 ships in stages. Done: benchmark (PR 16), live edits (PR 17), tracks as nodes (PR 18), block rendering (this PR). Not done: multi-core rendering, per-node incremental live edits, block DSP inside effects.
> **Workspace:** `~/Projects/Rustie`
> **Agent and date:** Claude, maturity run, 1 December 2026 (UTC)

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Graph | `crates/daw-engine/src/graph.rs` | `render_block` / `render_midi_block`: node-major, up to `MAX_BLOCK` (128) frames; per-node input blocks and per-keyed-node key blocks sized at build time. | Working |
| Engine | `crates/daw-engine/src/engine.rs` | `process_interleaved` renders blocks; `block_len` cuts at the next queued command and the loop end; per-frame fallback while a ramp or crossfade runs. | Working |

## 2. Before and after (`cargo run --release -p daw-engine --example render_bench`, cloud)

| Scenario | Per-frame (PR 18) | Block (this PR) |
| --- | --- | --- |
| 80 clips with EQ8 + comp | 26.9–27.5% | 25.5% |
| 126-node mix | 25.4–25.5% | 23.5% |
| 80 tracks x 5 clips, EQ8 + comp per track | 34.1–34.9% | 33.5% |
| 48 tracks x 85 clips, EQ8 + comp | 20.9–23.1% | 19.6% |

Gain is small (about 5%, near run-to-run noise) because DSP inside each node is still per-sample. The value is structural: each node's block is now an independent unit of work for multi-core rendering.

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `cargo fmt --all -- --check` | Passed |
| Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | Passed |
| Rust tests | `cargo test --workspace --locked` (null sink, `RUSTIE_REQUIRE_AUDIO=1`) | 372 passed, 2 ignored (PR 18: 371) |
| Equivalence | `block_rendering_is_bit_identical_to_frame_rendering` (tone with latency + pan, clip lane with keyed compressor, MIDI synth, return bus; uneven block sizes 1..128) | Bit-identical |
| Sample accuracy | Existing engine tests (mid-buffer automation, loop wrap on exact frame, seeks, session switch) now run through the block path | Passed |
| Allocation | All `rt_no_alloc` cases run through the block path | Passed |
| Audio output | Not heard | Not heard |

## 4. Known issues and limitations

- Single-core; per-sample DSP inside nodes.
- Ramps and live-swap crossfades fall back to per-frame rendering for their length (128 and 256 frames).
- Memory: 1 KiB of block buffer per node (512 KiB at the 512-node limit), plus 128 key frames per keyed node.

## 5. What remains: next priorities

- P1: Multi-core: hand independent nodes' blocks to realtime worker threads (needs a pull model for edges and keys so parallel nodes never write the same buffer).
- P1: Per-node live edits.

## 6. Git state and deliverables

- Branch `claude/project-thread-85wwbu-01d-block-render`, stacked on PR 18.
