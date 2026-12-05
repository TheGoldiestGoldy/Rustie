# Rusty agent report — Cube 25B native PipeWire duplex repair

**Status** • Implemented and freshly validated the bounded unsupported-quantum output-buffer repair at the clean source checkpoint `ce8f75779c5a2b2f3c9e111a2d59ac3e051c041b`. The native backend remains opt-in and is not merged into the application driver, published, installed, or hardware-accepted. This report update records the fresh exact-command rerun and corrects the retained 717-test and stale-checkpoint wording. The documentation changes remain uncommitted because the shared worktree Git metadata is read-only in this sandbox.

**Agent/date** • Codex, 5 December 2026 (Lisbon). Provider usage counters are not exposed in this environment; subscription usage and reset data are unknown.

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Native callback lifecycle | `crates/daw-engine/src/driver_pipewire.rs` | Unsupported callback durations now dequeue each available output buffer, mark its chunk empty, and requeue it through the existing `PortBuffer` drop path. This prevents stale output and prevents repeated unsupported callbacks from exhausting PipeWire's internal dequeued-buffer pool. | Working in private fixture |
| Fault handling | `crates/daw-engine/src/driver_pipewire.rs` | A port with no buffer yet (normal before a downstream link) is not treated as malformed. A dequeued output with unusable metadata remains withheld and latches the existing `invalid_output` fault for control-thread teardown. | Working; guarded by existing fault path |
| Regression fixture | `crates/daw-engine/tests/pipewire_duplex.rs` | The oversized-quantum case links both output channels and requires 32 repeated successful output-pair recycles, while retaining the no-nonzero-output assertion. | Passing on private PipeWire |
| Handoff evidence | `docs/agent-reports/2026-12-04-cube-25b-native-duplex.md` | Updated this report with the repair, validation, limitations, and local Git state. | Complete |

The source checkpoint already contains the opt-in `native-pipewire` dependency and feature. This validation pass regenerated the canonical default dependency inventory, removing an invalid hand-added optional row so the notice generator is authoritative; it did not change the default backend, device selector, or application-driver path.

## 2. Current state and real screenshots

This is an engine-only repair; no GUI changed and no screenshot was produced. The fresh private fixture observed 32 repeated 4096-frame unsupported-quantum output pairs recycled, no nonzero oversized output at the sink, distinct stereo duplex capture/playback, 50 fixed-quantum filter lifecycles, first-callback median `2.059575 ms` and maximum `2.756369 ms`, and stable client FDs `4 -> 4`. These are private-daemon callback measurements, not physical-device or speaker-latency measurements.

## 3. Verification

All commands below used Rust `1.97.0` and the requested worktree-local target directory. The fresh workspace run passed 718 tests with 0 failures and 17 ignored tests (authoritative count: 104+5+205+4+1+1+3+6+2+2+1+2+2+38+10+3+6+2+321 = 718 passed, 17 ignored).

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `env CARGO_TARGET_DIR=/home/johnny/Projects/Rustie-wt/cube-25B/target CARGO_BUILD_JOBS=2 /home/johnny/.cargo/bin/cargo +1.97.0 fmt --all -- --check` | Passed, exit 0. |
| Workspace Clippy | `env CARGO_TARGET_DIR=/home/johnny/Projects/Rustie-wt/cube-25B/target CARGO_BUILD_JOBS=2 /home/johnny/.cargo/bin/cargo +1.97.0 clippy --workspace --all-targets --locked -- -D warnings` | Passed, exit 0. |
| Workspace tests | `env CARGO_TARGET_DIR=/home/johnny/Projects/Rustie-wt/cube-25B/target CARGO_BUILD_JOBS=2 LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe __GLX_VENDOR_LIBRARY_NAME=mesa __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json /usr/bin/xvfb-run -a /home/johnny/.cargo/bin/cargo +1.97.0 test --workspace --locked` | Passed: 718 passed, 0 failed, 17 ignored. The host emitted the known ALSA `/dev/snd/seq` unavailable message; no test failed. |
| Native Clippy | `env CARGO_TARGET_DIR=/home/johnny/Projects/Rustie-wt/cube-25B/target CARGO_BUILD_JOBS=2 /home/johnny/.cargo/bin/cargo +1.97.0 clippy -p daw-engine --features native-pipewire --all-targets --locked -- -D warnings` | Passed, exit 0. |
| Release realtime allocation guard | `env CARGO_TARGET_DIR=/home/johnny/Projects/Rustie-wt/cube-25B/target CARGO_BUILD_JOBS=2 /home/johnny/.cargo/bin/cargo +1.97.0 test -p daw-engine --release --locked --test rt_no_alloc --features native-pipewire` | Passed: 40 passed, 0 failed, 0 ignored. |
| Private PipeWire fixture | `env CARGO_TARGET_DIR=/home/johnny/Projects/Rustie-wt/cube-25B/target CARGO_BUILD_JOBS=2 /home/johnny/.cargo/bin/cargo +1.97.0 test -p daw-engine --locked --test pipewire_duplex --features native-pipewire -- --ignored --test-threads=1` | Passed: 1 fixture. It rejected the inherited nonexistent remote and mismatched clock, recycled 32 repeated 4096-frame output pairs, verified distinct stereo duplex, completed 50 fixed-128 lifecycle cycles, and held FDs at 4 -> 4. |
| Feature-on dependency graph | `cargo +1.97.0 tree -p daw-engine --features native-pipewire --locked -e normal --depth 1` plus feature-on `cargo metadata` | Resolved `pipewire`, `pipewire-sys`, `libspa`, and `libspa-sys` all at 0.10.1 with declared MIT licences. Feature-on Linux prerequisites remain PipeWire development headers/pkg-config, `pipewire`, `pw-dump`, `pw-link`, and libclang. |
| Advisory query | OSV batch query for the four 0.10.1 PipeWire/libspa crates | Returned four empty result objects; no advisory IDs were reported for these exact versions. |
| Dependency notices | `env RUSTUP_TOOLCHAIN=1.97.0 python3 scripts/generate-third-party-notices.py --check` | Passed, exit 0; no notice drift. |
| Whitespace | `git diff --check af92d2d06012d103081417c59afd7e5a597d1023 HEAD` and final pending-worktree `git diff --check` | Both passed, exit 0; the first covers the committed source checkpoint and the second covers the uncommitted documentation changes. |

One intermediate final-candidate run failed before the correction because the new helper used a Rust 1.97 Clippy-rejected `let...else`; it was replaced with `?`, and the exact native Clippy and all affected tests were rerun successfully. An earlier strengthened fixture run also failed as intended while diagnosing that `always-process` callbacks occur before test links; the final implementation treats absent pre-link buffers as pending, not malformed, and the fixture then passed.

No physical audio, speaker output, round-trip latency, hardware routing, or listening acceptance was performed.

## 4. Known issues and limitations

- `native-pipewire` remains opt-in and is not connected to Rusty's application driver or Settings selector.
- The unsupported-quantum repair explicitly requeues buffers that are available. A missing output buffer remains a no-output condition; a malformed dequeued buffer remains withheld and requires control-thread teardown.
- The private fixture is isolated from the session's default audio server, but it does not qualify physical-device behavior.
- The independent review that rejected `d61141b` must be repeated against the repaired checkpoint. No independent review, merge, publish, installation, or CI result is claimed here.
- PipeWire development headers/pkg-config files, `pipewire`, `pw-dump`, `pw-link`, and libclang remain feature-on Linux build/test prerequisites.
- The generated `docs/DEPENDENCIES.md` intentionally describes the default shipped graph; Cargo metadata excludes feature-only optional crates when `native-pipewire` is disabled. The feature-on graph and its MIT licences/build requirements are recorded above and were freshly inspected. Do not interpret the default inventory as claiming PipeWire ships in the default binaries.
- The retained `target/25b-final-review/source.sha256` was generated for the earlier report-only checkpoint and is not used as fresh evidence here; its `docs/DEPENDENCIES.md` entry is stale after regenerating the canonical default inventory. A future independent review should bind its own source manifest to the exact candidate.

## 5. What remains: next priorities

1. Obtain the queued fresh exact-commit independent review against the final report commit, including the FFI lifetime, callback aliasing, buffer bounds, teardown and feature-off checks.
2. If approved, recheck the current main merge tree and protected PR checks; push `cube/25B` normally and merge only through the protected PR path.
3. Keep application-driver wiring, stable device identity, multichannel routing, XRUN reporting, physical audio, and listening trials in their later owner-gated stages.

## 6. Git state and deliverables

- Branch: `cube/25B`, starting clean at `ce8f75779c5a2b2f3c9e111a2d59ac3e051c041b`; current uncommitted owned paths are `docs/DEPENDENCIES.md` and this report.
- Committed: the implementation and dependency changes are in the existing checkpoint; the current report and canonical dependency-inventory changes are uncommitted. A commit attempt failed with exit 128 because `/home/johnny/Projects/Rustie/.git/worktrees/cube-25B/index.lock` could not be created on the read-only filesystem. Pushed: No. Merged: No. Installed: No.
- No Cargo.lock, dependency manifest, source, or test file changed in this validation pass; `docs/DEPENDENCIES.md` was regenerated to the canonical default graph.
- No screenshots or external artifacts were produced. No secrets or private host paths were added to the report.

## 7. Next-agent handoff

Review the final committed report checkpoint independently, checking for the `32 output pairs recycled` line and the existing invalid-output latch. The key invariant is: every unsupported callback must return any pre-dequeued output buffer with an empty chunk; no-buffer-before-link is pending rather than an invalid mapping; malformed mapped output is still withheld and latches `invalid_output`. Keep the native backend opt-in and do not claim physical audio acceptance. The generated default dependency inventory must remain notice-clean; use the feature-on graph above for PipeWire licensing evidence.
