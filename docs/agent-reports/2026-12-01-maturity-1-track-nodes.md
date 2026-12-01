# Rustie Agent Report: 2026-12-01 / Maturity 1, stage 2 (tracks as nodes)

> **Status:** Partial. Brief 1 ships in stages (Johnny chose this on 2026-12-01). Done so far: benchmark (PR 16), live edits (PR 17), tracks as nodes and the new limits (this PR). Not done: block rendering, per-node incremental live edits, per-track ramps, multi-core rendering.
> **Workspace:** `~/Projects/Rustie`
> **Agent and date:** Claude, maturity run, 1 December 2026 (UTC)

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Engine | `crates/daw-engine/src/graph.rs`, `lib.rs` | `Source::ClipLane` / `LaneClip`: one node plays a track's clips (sorted, running max of ends, overlaps summed, rescans on backward seek). `MAX_NODES` 128 → 512 (= `NodePeaks::CAPACITY`). | Working |
| Limits | `crates/daw-core/src/session.rs`, `daw-ui/src/main.rs`, `studio*.rs` | `MAX_TRACKS` 128, `MAX_ARRANGEMENT_CLIPS` 4,096; Session clips stay 48 (`visible_clip_limit`). | Working |
| App graph | `crates/daw-ui/src/studio.rs` | Arrangement audio tracks compile to one `track_audio_node`; meters, automation, live gain/pan and sidechain keys address it (`track_mix_nodes`). | Working |
| Benchmark | `crates/daw-engine/examples/render_bench.rs` | Old per-clip layout vs track nodes. | Working |

## 2. Before and after (`cargo run --release -p daw-engine --example render_bench`, cloud, 128-frame blocks)

| Scenario | Before (per-clip nodes) | After (track nodes) |
| --- | --- | --- |
| 80 tracks x 5 clips, no effects | 400 nodes, 17–19% | 80 nodes, 6.6–7.4% |
| 80 tracks x 5 clips, EQ8 + comp on each track | 400 effect chains, 130% (cannot play in real time) | 80 chains, 34–35% |
| 48 tracks x 85 clips (4,080 clips), EQ8 + comp | refused (48-clip limit) | 21–23% |
| Project limits | 48 tracks, 48 clips, 128 nodes | 128 tracks, 4,096 Arrangement clips, 512 nodes |

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `cargo fmt --all -- --check` | Passed |
| Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | Passed |
| Rust tests | `cargo test --workspace --locked` (null sink, `RUSTIE_REQUIRE_AUDIO=1`) | 371 passed, 2 ignored (PR 17: 366) |
| New tests | `clip_lane_equals_the_sum_of_separate_clip_sources_across_seeks`, `empty_clip_lane_is_silent`, `clip_lane_renders_seeks_and_loops_without_allocation` (rt_no_alloc), `hundreds_of_arrangement_clips_compile_to_one_node_per_track`, `project_limits_follow_the_new_caps` | Passed |
| Audio output | Not heard | Not heard |

## 4. Known issues and limitations

- Behaviour change: an audio track's effects now see all its clips as one stream, so reverb, delay and compressor state carry across clip boundaries (as in other DAWs). Before, each clip had its own effect chain.
- Session view keeps one node per clip and the 48-clip limit.
- Rendering is still per-sample and single-core.
- A backward seek rescans the lane from the first clip (linear in clip count, once per seek).

## 5. What remains: next priorities

- P1: Block rendering with sub-block event splitting, then a worker pool for independent tracks.
- P1: Per-node live edits so untouched instruments, tails and plug-ins keep running through an edit.

## 6. Git state and deliverables

- Branch `claude/project-thread-85wwbu-01c-track-nodes`, stacked on PR 17 (live edits) and PR 16 (benchmark).

## 7. Next-agent handoff

Track node IDs: audio tracks use `Studio::track_audio_node(track.id)` (= track ID + 10,000; track and clip IDs share one ID space). Use `Studio::track_mix_nodes` to address a track's gain and pan.
