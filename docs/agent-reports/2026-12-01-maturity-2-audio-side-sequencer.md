# Rustie Agent Report: 2026-12-01 / Maturity 2, stage 1 (audio-side sequencer)

> **Status:** Partial. Brief 2 ships in stages, like brief 1. Done here: scope items 1 to 3 (immutable snapshot, audio-side sequencer, UI-thread arrangement scheduler removed) and 6 (overflow visible). Not done yet: controller lanes per block (4), live MIDI timestamps (5), export on the engine (7), sidechain delay compensation (8), loop crossfade (9).
> **Workspace:** `~/Projects/Rustie`
> **Agent and date:** Claude, maturity run, 1 December 2026 (UTC)

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Sequencer | `crates/daw-engine/src/sequencer.rs` (new) | `ArrangementSequencer`: immutable events, curves and setup built on the control thread, plus fixed-size scratch state. `dispatch_until`, `chase` (from a checkpoint every 1,024 events, so at most 1,024 events are replayed), `release_all`, `take_over` (note-by-note handover to a replacement), revision tag. | Working |
| Engine | `crates/daw-engine/src/engine.rs`, `graph.rs` | The sequencer travels inside the `AudioGraph`. Before each block the callback dispatches what is due; blocks are cut at the next event. Chase on seek, play from stop, loop wrap (after releasing held notes) and graph adoption. `Controller::replace_sequencer` with its own swap and retire rings; an older sequencer never replaces a newer one, including through a live graph swap compiled before an automation edit. | Working |
| Schedule | `crates/daw-engine/src/arrangement_schedule.rs` | Helpers the sequencer needs (`setup`, `rest_commands`, curve `set_command`/`ramp_command`/`next_point_after`); `PartialEq` so unchanged schedules are not resent. `ScheduleCursor` kept for now (only a groove test used it; now none). | Working |
| UI | `studio.rs`, `studio_live_edit.rs`, `studio_automation.rs`, `studio_groove.rs` | `schedule_midi_ahead` and the cursor are gone. Play and live edits attach a sequencer to the graph; automation, loop and groove edits send only a new sequencer (a loop change still re-seeks so the playhead display stays on the engine clock). The playhead folds the engine timeline with `fold_timeline`. | Working |
| Overflow | `studio_audio_health.rs` | DROPPED counter in the status bar (and a log line) when the UI→engine queue or the pending store overflows. | Working |
| Tests | `crates/daw-engine/tests/sequencer.rs` (new), `tests/rt_no_alloc.rs`, unit tests | Exact frame in buffer sizes 1 to 1,024; 10 s of events with no UI activity; loop laps; seek chase of held notes; loop wrap release and re-strike with no stuck note; sequencer replacement and revision ordering (both arrival orders); 80-track 5-minute stress; 100,000-event burst; take-over unit test; allocation-free dispatch, chase from a late checkpoint, loop wraps and replacement. UI tests: automation edit during playback swaps only the sequencer; timeline folding. | Working |

## 2. Before and after

| Measure | Before (main after brief 1) | After |
| --- | --- | --- |
| Arrangement events per second without loss | About 512 (1,024 pending slots for a 2 s lookahead; from the code, not measured) | No fixed ceiling. 100,000 events in one second all fire on their frame (test) |
| Events dropped, 80 tracks of 1/32 notes plus 8 controller lanes, 5 minutes | About 3,070 events/s needed, so the old store would overflow (from the code) | 0 of 921,442, no stuck notes (test) |
| Timing after the UI stops for longer than 2 s | Late by the stall | 0 samples: 10 s of events with no UI activity land exactly (test) |
| Automation or swing edit while playing | Re-seek: every voice and effect tail reset | Only the sequencer is swapped; notes held before and after keep sounding, effects untouched |
| Tests | 418 passed | 433 passed |

These are test and code results. Nothing was heard on hardware yet.

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `cargo fmt --all -- --check` | Passed |
| Clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| Rust tests | `cargo test --workspace --locked` (PulseAudio null sink, `RUSTIE_REQUIRE_AUDIO=1`) | 433 passed, 5 ignored |
| Allocation guard, release | `cargo test -p daw-engine --release --locked --test rt_no_alloc` | 24 passed |
| Third-party notices | `python3 scripts/generate-third-party-notices.py --check` | Passed |
| App launch/UI | Not launched in the cloud | Not tested |
| Audio output | Not heard | Not tested |

## 4. Known issues and limitations

- Export still uses its own note-only path (no automation). That is stage 2 of this brief.
- Controller lanes are still pre-expanded into steps every 1/128 note; the sequencer plays those steps exactly, but per-block curve evaluation is still to do.
- Live MIDI input still applies once per buffer.
- Changing the loop bracket while playing re-seeks at the playhead (as before), which resets voices and tails. Fixing it needs the engine to publish where it rebased its timeline.
- `Controller::schedule_arrangement` and the arrangement flag on pending commands remain for tests and could be removed in the deep clean (brief 7).

## 5. What remains: next priorities

- P1: Export through `RenderEngine` with the same sequencer, streamed to disk, no 30-minute cap; parity test against a captured playback render.
- P1: Loop wrap crossfade; sidechain key delay lines.
- P2: Live MIDI timestamps; controller curves per block.

## 6. Git state and deliverables

- Branch `claude/project-thread-85wwbu-02-sequencer`, based on the preview branch `claude/project-thread-85wwbu` (main plus briefs 4, 5 and 6), because brief 2 needs the merged code of all of them.

## 7. Next-agent handoff

Read `docs/AUDIO_ENGINE.md`, section "Arrangement sequencer". Brief 3 (plug-in parameter automation) should add its lanes as `AutomationCurve`s or as sequencer events so they chase and hand over with everything else.
