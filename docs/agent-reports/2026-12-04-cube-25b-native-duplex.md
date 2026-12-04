# Rusty agent report: 2026-12-04 / Cube 25B rejected-review repairs

> **Status:** The private fixture now exercises a connected remote rejecting filter startup. Independent review is pending.
> **Workspace:** `/home/johnny/Projects/Rustie-wt/cube-25B`
> **Agent:** Codex; provider allowance counters unavailable.

## Review repairs from `d21b2f7` — 2026-12-04 Lisbon

Open the named absolute Unix socket directly and pass the connected descriptor to PipeWire. The native engine and private signal fixtures are independent of the inherited `PIPEWIRE_REMOTE`. The fixture launches itself with a nonexistent remote and explicitly points its graph inspection and link helpers at the intended socket. Both helpers have a deadline and are reaped on timeout.

The RT trampoline publishes a first-callback readiness flag only after storing clock status and the original timestamp. Callers wait for that flag before accepting timing or checking rate compatibility. Unsupported quanta return capture buffers and leave the output queue empty. A malformed mapped output is withheld from PipeWire instead of publishing unused bytes as data. The private sink verified that no nonzero output reached it during 4,096-frame callbacks. The private fixture also rejected a mismatched adaptive clock and passed its connected-startup-rejection, routing and lifecycle assertions.

The focused and full validation logs, commands and exit codes are in `target/25b-isolation-repair/`. The build uses a dedicated Cargo target. An earlier exploratory run using a target shared between checkout paths reused the old binary and is excluded from evidence for this revision. A separate fresh run showed that PipeWire can deliver synthesized silence to the linked sink, so the final assertion checks for nonzero output at the sink.

## Native feature dependencies and build requirements

`native-pipewire` is optional and uses the MIT-licensed `pipewire`, `pipewire-sys`, `libspa` and `libspa-sys` 0.10.1 bindings. The 28 added crates.io versions use MIT, Apache-2.0, Apache-2.0 with the LLVM exception, BSD-3-Clause, or an applicable MIT or Unlicense choice. The resolved versions match the previously assessed lockfile SHA-256 `c3d8988e8c49ab2b7fb51a38b1ca5705e5f88bcd3b27d491f86e58f8fb36a7ed`. The 4 December OSV check for those versions returned no advisory IDs. The shipped feature-off notices are checked separately.

The feature-on Linux build requires PipeWire and SPA development headers and `pkg-config` files (`libpipewire-0.3` and `libspa-0.2`), plus libclang for bindgen. The private fixture also uses the `pipewire`, `pw-dump` and `pw-link` executables. Local builds used PipeWire 1.6.12, Rust 1.97.0 and libclang 23.1.5.

## Fixture follow-up from `4c3fd74` — 2026-12-04 23:32 Lisbon

The private source and sink now check alignment as `f32`, use the actual input chunk offset, and reject empty, corrupt, or out-of-range input spans. The healthy fixture observes 256 frames in adaptive mode and 128 frames in fixed mode on the same daemon. It reads the Rusty node by ID and verifies its Production role, requested latency, lock-quantum and force-quantum properties. Engine and application source stay outside this follow-up.

All eight local gates passed with Rust 1.97.0. The feature-off workspace suite reported 717 passed and 17 ignored. The feature-on release allocation suite passed 40 tests. The private fixture passed stereo capture and playback, a missing remote, three connected startup rejections with zero callbacks, and 50 fixed-mode open/close cycles. Both lifecycle checks held four client file descriptors before and after. On the healthy private graph, fixed-mode first callback took 2.01 ms at the 50th percentile and 2.41 ms at maximum. Commands, exits, logs and final source checksums are in `target/25b-fixture-followup/`. These measurements cover the private graph. Physical audio, round-trip latency and listening trials remain pending.

The coordinator's previous validation attempt `25B-883538cccb584159af2c1591bfde76bf` exited 1 after the provider reported that the workspace was out of credits. It produced no successful terminal result and no fresh review launched. Once subscription execution is available, adopt this fixture checkpoint on the existing branch, reuse the source-bound passing checks, and obtain fresh independent approval before integration. No PR or installation for this checkpoint. The sections below document earlier revisions.

## Connected-remote regression from `ee34c53`

The private daemon accepts the normal protocol connection. Its configuration omits `libpipewire-module-client-node`, so it cannot create the exported client node. Three times on the same daemon, Rusty’s normal open returned a filter. Dispatching the main loop then raised `startup_error()` within the two-second deadline. Each attempt observed zero callback frames and no first-callback timestamp through filter destruction. The client file-descriptor count matched its baseline after all three attempts. The healthy daemon in the same fixture still routes stereo and supports 50 open/close cycles.

The change is in the feature-gated fixture only. Retained author commands, logs, exit codes and file hashes are under `target/25b-startup-reject/`. The previous entries below describe earlier commits.

## Resume entry — 2026-12-04 23:18 Lisbon

Starting state verified: branch `cube/25B`, clean worktree, HEAD `ee34c53d565f2636b89ab1aa6bd71f2447acadb1`. No implementation source was changed in this continuation. The fixture still has only the missing-remote case, which fails during core connection, plus a successful connected duplex case.

The exact remaining review acceptance was not achieved. I inspected the installed PipeWire 1.6.12 implementation at `/tmp/opencode/filter-1.6.12.c` and public header `/usr/include/pipewire-0.3/pipewire/filter.h`: asynchronous `pw_filter` ERROR state notification is emitted by `proxy_error`; a core `-EPIPE` instead maps to UNCONNECTED; `pw_filter_set_error` can set ERROR locally but does not demonstrate a remote-origin startup rejection. No deterministic connected-remote rejection was found that exercises the real proxy error path while this filter is before its first callback. Treat the acceptance test as unresolved rather than equating missing remote, local error injection, or teardown with it. Smallest next action: develop a private-daemon mechanism that makes the exported node's proxy receive an asynchronous error before processing starts, assert startup error/no first callback/zero quantum, and verify drop quiescence. If that cannot be induced, seek narrowly scoped independent review of the error callback semantics.

Fresh requested validation on unchanged source, all exit 0:

| Check | Result |
| --- | --- |
| Rust 1.97.0 fmt check | Passed |
| Workspace strict Clippy, locked | Passed |
| Xvfb workspace tests, locked | 717 passed, 0 failed, 17 ignored |
| PipeWire feature-on strict Clippy | Passed |
| Release `rt_no_alloc`, PipeWire enabled | 40 passed, including PipeWire buffer path |
| Ignored private PipeWire duplex test | 1 passed; duplex, requested metadata, fixed quantum and 50-cycle lifecycle assertions; this still does not test startup ERROR |
| Third-party notices check | Passed |
| Base-to-HEAD `git diff --check` | Passed |

No physical hardware, round-trip latency or speaker/listening acceptance was run. Since no source test closed the required gap, this candidate is not review-ready. Git metadata remains outside writable roots; no Git write was retried after the prior index-lock denial. Current post-report worktree contains only this owned report modification, and there is no new commit, push, review or integration.

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| PipeWire ownership/thread contract | `crates/daw-engine/src/driver_pipewire.rs` | `NativeDuplex::open` now creates its own context/core attached to an explicit `MainLoopRc` and remote, rather than accepting an arbitrary `CoreRc`. Callback data and hook use raw ownership through filter destruction. A filter state listener records asynchronous startup errors. | Implemented; no ThreadLoop core can be passed via this API |
| Private graph fixture | `crates/daw-engine/tests/pipewire_duplex.rs` | Signal fixture uses length/capacity/alignment-checked dequeue/queue buffers, writes output chunk metadata, and retains callback data/hook at registered raw addresses through destruction. Fixed mode asserts 128 frames; `pw-dump` asserts Production role and `128/48000` latency. | Implemented and exercised |

No UI or Settings selector was changed. The default backend remains unchanged.

## 2. Current state and real screenshots

This is engine-only work; no screenshot applies. The private PipeWire graph test observed distinct captured input values `(0.125, -0.375)` and at least three nonzero stereo output blocks. Fifty open/close cycles negotiated 128 frames; `/proc/self/fd` count remained 4 to 4. In the latest verbose run before the final test-only raw-ownership adjustment, first callback median was about 2.019 ms and maximum about 6.224 ms; this is private dummy-graph callback timing, not physical latency or audible acceptance.

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Format | `env CARGO_TARGET_DIR=/home/johnny/Projects/Rustie-wt/cube-25B/target CARGO_BUILD_JOBS=2 /home/johnny/.cargo/bin/cargo +1.97.0 fmt --all -- --check` | Passed on final source |
| Workspace Clippy | `env CARGO_TARGET_DIR=/home/johnny/Projects/Rustie-wt/cube-25B/target CARGO_BUILD_JOBS=2 /home/johnny/.cargo/bin/cargo +1.97.0 clippy --workspace --all-targets --locked -- -D warnings` | Passed on final source |
| Workspace tests | `env CARGO_TARGET_DIR=/home/johnny/Projects/Rustie-wt/cube-25B/target CARGO_BUILD_JOBS=2 LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe __GLX_VENDOR_LIBRARY_NAME=mesa __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json /usr/bin/xvfb-run -a /home/johnny/.cargo/bin/cargo +1.97.0 test --workspace --locked` | Exit 0; output reported 717 passed, 0 failed, 17 ignored. This run preceded only feature-gated fixture ownership cleanup; final feature-on fixture was rerun below. |
| PipeWire Clippy | `env CARGO_TARGET_DIR=/home/johnny/Projects/Rustie-wt/cube-25B/target CARGO_BUILD_JOBS=2 /home/johnny/.cargo/bin/cargo +1.97.0 clippy -p daw-engine --features native-pipewire --all-targets --locked -- -D warnings` | Passed on final source |
| Release callback guard | `env CARGO_TARGET_DIR=/home/johnny/Projects/Rustie-wt/cube-25B/target CARGO_BUILD_JOBS=2 /home/johnny/.cargo/bin/cargo +1.97.0 test -p daw-engine --release --locked --test rt_no_alloc --features native-pipewire` | 40 passed, including PipeWire buffer-path guard |
| Private graph fixture | `env CARGO_TARGET_DIR=/home/johnny/Projects/Rustie-wt/cube-25B/target CARGO_BUILD_JOBS=2 /home/johnny/.cargo/bin/cargo +1.97.0 test -p daw-engine --locked --test pipewire_duplex --features native-pipewire -- --ignored --test-threads=1` | 1 passed on final source; missing remote rejected; duplex signals and metadata passed; 50 cycles held 4 FDs |
| Notices | `env RUSTUP_TOOLCHAIN=1.97.0 python3 scripts/generate-third-party-notices.py --check` | Passed |
| Whitespace | `git diff --check af92d2d06012d103081417c59afd7e5a597d1023 HEAD` | Passed; uncommitted diff is not included in this base-to-HEAD command |

An earlier feature-on fixture run failed with empty capture because the test source did not set the output chunk metadata. The fixture was corrected and subsequent private runs passed. No speaker/listening or physical latency test was performed.

## 4. Known issues and limitations

- A connected remote that produces a real asynchronous filter startup error, followed by no callbacks and teardown, has not been induced. The state callback now exposes `startup_error()`, but this exact rejected-review acceptance test remains outstanding.
- `pw_filter_destroy` is relied on to quiesce callbacks before registered raw storage is reclaimed. This needs explicit independent review against the pinned PipeWire API contract.
- The full workspace test was run before the final feature-gated fixture raw-pointer cleanup; the latest feature-on fixture and Clippy passed after it. The workspace test target excludes this fixture when the feature is disabled.
- No independent review, merge, publish, installation, hardware route, physical latency or listening acceptance is claimed.

## 5. What remains: next priorities

1. Add a private-daemon connected-remote filter-start failure case that asserts distinct error state, no first callback, and safe teardown.
2. Have an independent reviewer audit raw-pointer aliasing, callback quiescence, loop ownership and bounds on the exact candidate.
3. Run the final requested matrix after the startup-failure test lands, then commit if Git metadata is writable and hand off for fresh review.
4. Keep application/device-selector integration and owner hardware/listening trials as later gates.

## 6. Git state and deliverables

- Branch and starting HEAD: `cube/25B`, `fca7aae52b43550be01b03d3bdcbde5dc158c6e4`.
- Changed paths: `crates/daw-engine/src/driver_pipewire.rs`, `crates/daw-engine/tests/pipewire_duplex.rs`, this report.
- Hash manifest: `target/25b-repair-fca7aae/source.sha256`.
- Commit: No. Push: No. Review/merge: No.
- Commit: No. Push: No. `git add crates/daw-engine/src/driver_pipewire.rs crates/daw-engine/tests/pipewire_duplex.rs docs/agent-reports/2026-12-04-cube-25b-native-duplex.md` failed with exit 128: `Unable to create '/home/johnny/Projects/Rustie/.git/worktrees/cube-25B/index.lock': Read-only file system`. This confirms the shared Git metadata boundary; no retry was made.

## 7. Next-agent handoff

Read the current 25B brief and rejected review `review25B-6c4b11feda12478ab6cf0526325d6243`. Continue from the current dirty `cube/25B` worktree. The private fixture command above reproduces duplex and 50-cycle evidence. First add the connected-but-filter-start-fails case; then rerun the listed checks and request a fresh independent review bound to the committed SHA. Historical source hashes and reports from the prior checkpoint do not cover these changes. The external brief resume section could not be updated because the assignment explicitly limits edits to owned repository paths.
