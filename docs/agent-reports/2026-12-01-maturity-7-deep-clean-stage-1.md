# Rustie Agent Report: 2026-12-01 / Maturity 7, stage 1 (deep clean: safe removals and findings)

> **Status:** Partial. Brief 7 was started before brief 3 (plug-in hosting) at Johnny's choice, so the "runs alone, last" condition is not met: brief 3 will touch the plug-in code later. This stage removes only what the brief's rule allows without a decision, and lists everything else. Profiling needs the real app on the PC and was not done.
> **Workspace:** `~/Projects/Rustie`
> **Agent and date:** Claude, maturity run, 1 December 2026 (UTC)

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Removed placeholder crates | `crates/daw-parser/`, `crates/daw-host-client/`, `Cargo.toml`, `Cargo.lock` | Each was a one-line re-export. Evidence: `git grep` finds no dependent crate, test, CI step or script; only docs listed them. | Working (workspace builds with `--locked`) |
| Docs | `AGENTS.md`, `docs/ARCHITECTURE.md`, `docs/CODEBASE_MAP.md` | Stop listing the removed crates. | Working |

One commit: `250fefd`. Revert it to bring the crates back.

## 2. Findings that need no decision (not done yet)

- Unused dependencies: `cargo machete` could not be installed in the cloud session in time; not checked.
- Profiling (render, UI frame time, project open/save, startup, library scan): not done. It needs the real app and an 80-track project on the PC.

## 3. Johnny to decide

| Item | Evidence | Options |
| --- | --- | --- |
| `scripts/start-slate-studio.sh`, `scripts/start-ux-review.sh`, `scripts/generate-ux-review.py` | Old product name and an old review workflow. Still referenced by `AGENTS.md`, `docs/GETTING_STARTED.md` and UX review docs, and possibly by your bookmarks. | Remove with those references, or keep. |
| Dated docs: `docs/UX_REVIEW_*.md`, `docs/DAW_READINESS_AUDIT_2026-11-17.md`, `docs/CHANGELOG_2026-11-*.md`, `docs/beta-plan/`, `docs/02-PLUGIN-AGENT.md`, 61 files in `docs/agent-reports/` | History, not current. Brief says move under `docs/history/`, not delete. | Move them (links need updating), or leave. |
| `ScheduleCursor`, `Controller::schedule_arrangement`, `QueuedCommand::Arrangement` | Unused by the app since maturity 2, but 30 or so engine and allocation tests drive the engine through them. | Port those tests to the sequencer, then delete, or keep as test support. |
| `EngineCommand::SetRouteGain` | The UI never sends it. It is a small public engine command. | Remove, or keep for future send levels. |
| `AGENTS.md` | Still describes 17 to 22 November state. | I rewrite it after brief 3 so it describes the final code. |

## 4. Verification

| Check | Result |
| --- | --- |
| `cargo build --workspace --locked` | Passed |
| Full tests, clippy, third-party notices | Run by CI on the PR; no code changed, only two empty crates and docs |

## 5. What remains

- After brief 3: profiling with before and after numbers, dependency check, dead-code pass, `AGENTS.md` rewrite, moving dated docs, answers to the list above.
