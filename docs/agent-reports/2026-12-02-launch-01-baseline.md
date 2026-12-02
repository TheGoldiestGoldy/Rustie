# Rustie Agent Report: 2026-12-02 / Launch 01 baseline

> **Status:** Partial — implementation verified, pre-merge delivery pending. This report describes the actual result with no inferred GUI/audio success.
> **Workspace:** `/home/johnny/Projects/Rustie-wt/01-baseline`
> **Agent and date:** Codex coordinator, 2026-12-02 UTC

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Local installer | `scripts/install-rusty-local.sh` | Uses `XDG_DATA_HOME` for user desktop data and checks for additional Rusty desktop actions after the atomic current-build switch | Working in tests; actual merged-main install pending |
| Stale-launcher detector | `scripts/check-rusty-desktop-entries.py` | Parses every `Exec=` without executing it, normalizes quoted paths, `env` wrappers and symlinks, and warns only when the resolved executable differs from the canonical launcher/current binary | Working |
| Regression tests | `scripts/tests/test_check_rusty_desktop_entries.py` | Covers canonical/quoted/wrapped commands, stale primary entry, stale secondary action, symlinked entries, missing/malformed `Exec`, and unrelated substring names | 6 passed |

No audio, engine, UI layout, project schema, dependencies, licences, or product features changed.

## 2. Current state and real screenshots

No UI presentation changed. The required post-merge app-menu smoke and baseline screenshot are intentionally pending because standing rules permit installation only from merged `main`. Before this PR, the installed launcher reports `f6a69d6f7d66`; the old factory-preview entry is absent and its build is preserved under `~/.local/opt/rusty/kept-builds`.

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `cargo fmt --all -- --check` | Passed |
| Strict Clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| Workspace tests | `cargo test --workspace --locked` | 593 passed, 0 failed, 13 ignored |
| Release RT allocation | `cargo test -p daw-engine --release --locked --test rt_no_alloc` | 31 passed, 0 failed |
| Licence notices | `python3 scripts/generate-third-party-notices.py --check` | Passed |
| Shell syntax | `bash -n scripts/install-rusty-local.sh` | Passed |
| Focused regression | `python3 -m unittest scripts/tests/test_check_rusty_desktop_entries.py -v` | 6 passed |
| Whitespace | `git diff --check` | Passed |
| Stress | `target/release/examples/stress all` | Full normal aggregate retry passed; p99 4.7–23.6% of 2.667 ms deadline, 0 over-deadline callbacks except big=3; 0 refused churn operations/overflows |
| App launch/UI | Post-merge app-menu smoke | Not yet tested |
| Audio output | No device opened and no sound was heard | Not tested |

The first normal aggregate stress invocation exited 139 after its churn row. A full churn rerun, a full aggregate run under GDB, focused remaining scenarios, and the final full normal aggregate retry exited normally. This non-reproducing event remains recorded in the external baseline for task 33.

## 4. Known issues and limitations

- The desktop checker intentionally does not execute unknown launchers. Malformed/unresolvable `Exec=` values are not called “different builds”; they remain for manual inspection.
- System-wide desktop entries are not scanned. This brief protects competing user entries in the active `XDG_DATA_HOME`, which are the entries the local installer owns.
- Rust 1.97.0 was not installed; verification used the only installed toolchain, Rust/Cargo 1.100.0.
- Post-merge installation, exact version verification, app-menu smoke and screenshot remain required before brief 01 is complete.
- The intermittent first stress exit has no reproduction or backtrace and must be retained as a stability observation.

## 5. What remains: next priorities

- P0: independent review this diff, commit/push, open the Launch 01 PR, wait for required CI and merge under standing rule B1.
- P0: fetch merged `main`, run `scripts/install-rusty-local.sh` from a clean merged-main worktree, verify `rusty --version`, launch from the app menu, and save the real screenshot to `/home/johnny/Projects/Rustie-launch-plan/baseline/rusty-main.png`.
- P1: carry the intermittent stress exit into launch task 33's repeated soak/stress matrix.

## 6. Git state and deliverables

- Branch: `launch/01-baseline`; implementation commit: `d6e5c142ac96a16d8c65e4151fce28e0474bebf3`.
- Pull request: [#49](https://github.com/TheGoldiestGoldy/Rustie/pull/49).
- Committed: Yes. Pushed: Yes. The branch contains four changed/new files.
- Delivered files: `scripts/install-rusty-local.sh`, `scripts/check-rusty-desktop-entries.py`, `scripts/tests/test_check_rusty_desktop_entries.py`, this report.
- External evidence: `/home/johnny/Projects/Rustie-launch-plan/baseline/BASELINE.md`, `EXECUTION-LEDGER.md`, `DEVIATIONS-FOR-CLAUDE.md`, and `PROGRESS.md`.
- Secret/privacy check: the diff contains no credentials, tokens, private media paths, or captured user content. Home paths appear only in the local external ledger/report context.

## 7. Next-agent handoff

Read the external baseline and execution ledger before acting. Preserve `/home/johnny/Projects/Rustie`, the historical export worktrees, and the running Remote Desktop Commander service. Do not install from this branch; install only after the PR is merged. Re-run the six focused Python tests and inspect all `Exec=` parsing changes if the installer is modified.
