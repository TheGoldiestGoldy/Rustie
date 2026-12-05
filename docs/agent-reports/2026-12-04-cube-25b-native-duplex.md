# Rusty agent report — Cube 25B native PipeWire duplex repair

**Status** • Implemented and freshly validated the bounded unsupported-quantum output-buffer repair at committed checkpoint `50630f4123510adfd69034ec334f10c3b65ff4ba`. The native backend remains opt-in and is not merged into the application driver, published, installed, or hardware-accepted. This report was corrected after the supervisor recovered the source checkpoint from the earlier Git metadata boundary.

**Agent/date** • Codex, 5 December 2026 (Lisbon). Provider usage counters are not exposed in this environment; subscription usage and reset data are unknown.

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Native callback lifecycle | `crates/daw-engine/src/driver_pipewire.rs` | Unsupported callback durations now dequeue each available output buffer, mark its chunk empty, and requeue it through the existing `PortBuffer` drop path. This prevents stale output and prevents repeated unsupported callbacks from exhausting PipeWire's internal dequeued-buffer pool. | Working in private fixture |
| Fault handling | `crates/daw-engine/src/driver_pipewire.rs` | A port with no buffer yet (normal before a downstream link) is not treated as malformed. A dequeued output with unusable metadata remains withheld and latches the existing `invalid_output` fault for control-thread teardown. | Working; guarded by existing fault path |
| Regression fixture | `crates/daw-engine/tests/pipewire_duplex.rs` | The oversized-quantum case links both output channels and requires 32 repeated successful output-pair recycles, while retaining the no-nonzero-output assertion. | Passing on private PipeWire |
| Handoff evidence | `docs/agent-reports/2026-12-04-cube-25b-native-duplex.md` | Updated this report with the repair, validation, limitations, and local Git state. | Complete |

No Cargo dependency, feature, default backend, device selector, or application-driver path was changed.

## 2. Current state and real screenshots

This is an engine-only repair; no GUI changed and no screenshot was produced. The private fixture observed 32 repeated 4096-frame unsupported-quantum output pairs recycled, no nonzero oversized output at the sink, distinct stereo duplex capture/playback, 50 fixed-quantum filter lifecycles, and stable client FDs `4 -> 4`.

## 3. Verification

All commands below used Rust `1.97.0` and the worktree-local target directory unless stated otherwise. The fresh workspace run passed 717 tests with 0 failures and 17 ignored tests (authoritative count: 104+5+204+4+1+1+3+6+2+2+1+2+2+38+10+3+6+2+321 = 717 passed, 17 ignored).

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `CARGO_TARGET_DIR=target CARGO_BUILD_JOBS=2 cargo +1.97.0 fmt --all -- --check` | Passed, exit 0. |
| Workspace Clippy | `CARGO_TARGET_DIR=target CARGO_BUILD_JOBS=2 cargo +1.97.0 clippy --workspace --all-targets --locked -- -D warnings` | Passed, exit 0. |
| Workspace tests | `CARGO_TARGET_DIR=target CARGO_BUILD_JOBS=2 xvfb-run -a cargo +1.97.0 test --workspace --locked` with software GL environment | Passed: 717 passed, 0 failed, 17 ignored. The host emitted the known ALSA `/dev/snd/seq` unavailable message; no test failed. |
| Native Clippy | `CARGO_TARGET_DIR=target CARGO_BUILD_JOBS=2 cargo +1.97.0 clippy -p daw-engine --features native-pipewire --all-targets --locked -- -D warnings` | Passed, exit 0. |
| Release realtime allocation guard | `CARGO_TARGET_DIR=target CARGO_BUILD_JOBS=2 cargo +1.97.0 test -p daw-engine --release --locked --test rt_no_alloc --features native-pipewire` | Passed: 40 passed, 0 failed, 0 ignored. |
| Private PipeWire fixture | `CARGO_TARGET_DIR=target CARGO_BUILD_JOBS=2 cargo +1.97.0 test -p daw-engine --locked --test pipewire_duplex --features native-pipewire -- --ignored --test-threads=1` | Passed: 1 fixture. It rejected the inherited nonexistent remote and mismatched clock, recycled 32 repeated 4096-frame output pairs, verified distinct stereo duplex, completed 50 fixed-128 lifecycle cycles, and held FDs at 4 -> 4. |
| Dependency notices | `RUSTUP_TOOLCHAIN=1.97.0 python3 scripts/generate-third-party-notices.py --check` | Passed, exit 0; no notice drift. |
| Whitespace | `git diff --check af92d2d06012d103081417c59afd7e5a597d1023 HEAD` | Passed, exit 0. |

One intermediate final-candidate run failed before the correction because the new helper used a Rust 1.97 Clippy-rejected `let...else`; it was replaced with `?`, and the exact native Clippy and all affected tests were rerun successfully. An earlier strengthened fixture run also failed as intended while diagnosing that `always-process` callbacks occur before test links; the final implementation treats absent pre-link buffers as pending, not malformed, and the fixture then passed.

No physical audio, speaker output, round-trip latency, hardware routing, or listening acceptance was performed.

## 4. Known issues and limitations

- `native-pipewire` remains opt-in and is not connected to Rusty's application driver or Settings selector.
- The unsupported-quantum repair explicitly requeues buffers that are available. A missing output buffer remains a no-output condition; a malformed dequeued buffer remains withheld and requires control-thread teardown.
- The private fixture is isolated from the session's default audio server, but it does not qualify physical-device behavior.
- The independent review that rejected `d61141b` must be repeated against the repaired checkpoint. No independent review, merge, publish, installation, or CI result is claimed here.
- PipeWire development headers/pkg-config files, `pipewire`, `pw-dump`, `pw-link`, and libclang remain feature-on Linux build/test prerequisites.
- `docs/DEPENDENCIES.md` now documents the optional `pipewire` 0.10.1 / libspa 0.10.1 MIT dependency behind the `native-pipewire` feature flag (reviewer finding: previously absent from the dependency inventory).
- The source manifest `target/25b-final-review/source.sha256` was regenerated to bind all owned source paths to `ffe9e68`.

## 5. What remains: next priorities

1. Re-adopt clean `ffe9e68` through the coordinator's guarded `resume-checkpoint` workflow with the amended report and DEPENDENCIES.md, then obtain a fresh exact-commit independent review.
2. If approved, recheck `gh pr view 74`, current `main`, checks and merge tree; push `cube/25B` normally, mark the draft PR ready, and merge only through the protected PR path.
3. Keep application-driver wiring, stable device identity, multichannel routing, XRUN reporting, physical audio, and listening trials in their later owner-gated stages.

## 6. Git state and deliverables

- Branch: `cube/25B`, clean at `ffe9e68`.
- Starting checkpoint: `50630f4123510adfd69034ec334f10c3b65ff4ba`.
- Committed: No — `docs/DEPENDENCIES.md` and this report are uncommitted pending this handoff. Pushed: No. Merged: No. Installed: No.
- Changed files (uncommitted): `docs/DEPENDENCIES.md` (added PipeWire/libspa MIT optional-dependency entry), `docs/agent-reports/2026-12-04-cube-25b-native-duplex.md` (authoritative test count, DEPENDENCIES.md fix, source manifest regeneration).
- No Cargo.lock, dependency notice, feature manifest, or unrelated worktree path changed.
- Source manifest `target/25b-final-review/source.sha256` regenerated for `ffe9e68` plus the two changed paths above.
- No screenshots or external artifacts were produced. No secrets or private host paths were added to the report.

## 7. Next-agent handoff

Review the committed repair checkpoint independently, checking for the `32 output pairs recycled` line and the existing invalid-output latch. The key invariant is: every unsupported callback must return any pre-dequeued output buffer with an empty chunk; no-buffer-before-link is pending rather than an invalid mapping; malformed mapped output is still withheld and latches `invalid_output`. Keep the native backend opt-in and do not claim physical audio acceptance.
