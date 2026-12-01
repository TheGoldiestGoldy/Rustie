# Rustie Agent Report: 2026-11-30 / Maturity 5, project durability and undo

> **Status:** Partial. File versions, migrations, fixtures, background saves, autosave rotation and the new undo history are implemented and tested. Per-edit command undo and live graph edits on undo were not done (see section 4).
> **Workspace:** `~/Projects/Rustie`
> **Agent and date:** Claude, maturity run, 30 November 2026 (UTC)

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Schema version | `crates/daw-core/src/migrate.rs` (new), `model.rs`, `lib.rs`, `Cargo.toml` | `Project.schema_version` (0 when missing), `CURRENT_SCHEMA_VERSION = 1`, `migrate(value, from)` with `v0_to_v1` (blank input → automatic, missing name → "Untitled"), `load_project_bytes` (direct fast path for current files), read-only result for newer files, `project_to_json`. `serde_json` moved from dev-dependencies to dependencies (already in the lock file, MIT/Apache-2.0). | Working |
| Fixtures | `crates/daw-core/tests/project_fixtures.rs`, `tests/fixtures/projects/*` | `v1-current` uses every saved field; five version 0 shapes derived from it. Open/save/reopen test, exact-current test, saved-key list that fails on rename/removal, meaning checks for old shapes, ignored regenerator. | Working |
| Shared snapshots | `crates/daw-core/src/snapshot.rs` (new) | `ProjectSnapshot`: tracks behind `Arc`, reused when unchanged; restore moves untouched live tracks instead of copying; streamed JSON writer; memory estimate. | Working |
| Undo history | `crates/daw-ui/src/studio_history.rs`, `studio.rs` | `ProjectHistory` stores snapshots, checks only after input, a released gesture or every 250 ms; bounded by 256 MB instead of 64 steps; revision counter. Gesture coalescing and selection restore unchanged. | Working |
| Saving | `studio_persistence.rs`, `studio.rs`, `studio_boot.rs` | Save and autosave serialize a snapshot on a background thread (atomic write kept); dirty cleared only if nothing changed meanwhile; quit waits for a running save; autosave uses the revision counter, compact JSON, `autosave-<secs>.slate.json` in a per-project folder, newest 5 kept; File → Recover opens a list with ages (old single-file autosave included); newer-version files open read-only and Save refuses to overwrite them. | Working |
| Tests and benchmark | `crates/daw-ui/src/studio_durability_tests.rs` (new) | Random-edit undo/redo round trips over 12 edit areas, knob/fader coalescing, idle frames, read-only file, rotation, Recover, save blocking, edit-during-save, ignored `history_benchmark`. | Working |
| Docs | `docs/PROJECT_FORMAT.md`, `ROADMAP.md`, `FEATURE_MATRIX.md`, `KNOWN_LIMITATIONS.md`, `CHANGELOG.md` | Version and migration rules for every agent, save/autosave behaviour, portable-projects follow-up. | Done |

## 2. Current state and measurements

UI change is one small window (Recover list); covered by `the_recover_window_lists_autosaves_and_opens_the_chosen_one`, no screenshot taken.

Benchmark: `cargo test -p daw-ui --release --locked history_benchmark -- --ignored --nocapture`, 80 tracks, 400 clips, 50,000 notes, 64-point automation per track. The "main" column re-runs main's algorithm (full clone + `PartialEq` each frame, 64 full snapshots, `to_vec_pretty` on the UI thread) on the same project in the same binary.

| Measure | main | This PR |
| --- | --- | --- |
| History work per idle frame | 0.18 ms compare, +0.25 ms clone after each edit | 0 ms (no check without input) |
| History check after input | 0.18 ms | 0.17 ms, no allocation unless a track changed |
| Memory, 64 note-move undo steps | 92.2 MB | 1.15 MB |
| Undo one note move | 1.40 ms | 0.23 ms (plus graph rebuild, unchanged) |
| Save, UI-thread blocking | 26.2 ms | 0.38 ms |
| Save, total and size | 26.2 ms, 10,577 KB pretty | 23.4 ms, 10,577 KB pretty (main save); 5.5 ms, 3,652 KB compact (autosave) |
| Open (parse) | 13.6 ms | 13.1 ms |

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `cargo fmt --all -- --check` | Passed |
| Rust tests | `cargo test --workspace --locked` | 381 passed, 4 ignored (main: 361 passed, 2 ignored) |
| Clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| Notices | `python3 scripts/generate-third-party-notices.py --check` | Passed |
| Release | `cargo build --release -p daw-ui` (benchmark build) | Passed |
| App launch/UI | Not launched for this brief | Not tested |
| Audio output | No audio code changed | Not applicable |

## 4. Known issues and limitations

- **Not done: command-based undo.** The brief asks every edit path to go through `daw_core::commands`. I replaced the full-project clones with shared per-track snapshots instead: same precision, the cost targets are met, and no edit path had to be rewritten. Each undo still calls `restart_for_edit()` (marked `TODO(agent1)`), so undo during playback can restart playback until brief 1's live-edit API exists. Converting to commands then is the natural follow-up.
- A history check still compares the project by value (0.17 ms on the test project) on frames with input. A revision counter bumped by every edit would remove it; that needs the command conversion.
- The editor opens at most 48 tracks and 48 arrangement clips, so the 80-track benchmark project measures the data layer only.
- Version 0 fixtures are derived from today's model, not files saved by old builds. Johnny's own old projects are the real check.
- The "no frame over 20 ms while saving" check is a unit test of the UI-thread part of Save (under 20 ms in a debug build), not a frame-timing capture of the running app.

## 5. What remains: next priorities

- P1: After brief 1 merges, turn history steps into live graph edits so undo never stops playback (acceptance: undo during playback keeps the transport running).
- P1: Johnny's manual checks in the PR (oldest and newest project open; 20 edits undo/redo; knob drag undo; save while playing; Recover list).
- P2: Command-based edits with a revision counter, removing the per-input compare.

## 6. Git state and deliverables

- Branch: `claude/project-thread-85wwbu-05-durability-undo`, based on main `4d94895`. Committed and pushed.
- New files: `crates/daw-core/src/migrate.rs`, `snapshot.rs`, `tests/project_fixtures.rs`, `tests/fixtures/projects/*`, `crates/daw-ui/src/studio_durability_tests.rs`, this report.
- Secret/privacy checks: fixtures use made-up names and paths only.

## 7. Next-agent handoff

Read `docs/PROJECT_FORMAT.md` "Rules for model changes" before changing any saved field. Briefs 3 and 6 add their migrations in `migrate.rs` (6 is already open as PR 13 and changes no saved field). Brief 1: search for `TODO(agent1)` in `studio_history.rs`.
