# Rusty agent report — Cube 25B native PipeWire duplex

**Status** • The opt-in engine and private duplex fixture passed local validation. [PR #74](https://github.com/TheGoldiestGoldy/Rusty/pull/74) is pending independent review and CI.

## 1. Implementation

- `crates/daw-engine/src/driver_pipewire.rs` adds a stereo duplex filter with both directions on one PipeWire callback clock. It validates mapped buffer capacity, length, stride, alignment, and usable input. Its render and capture adapters use preallocated storage. The filter leaves output queued for reuse by the server at unsupported quanta. A malformed mapped output is withheld, and a latched buffer fault stops subsequent output dequeues so the control thread can close the filter.
- The control loop owns the filter and connects via the specified absolute Unix socket. A connected descriptor prevents an inherited `PIPEWIRE_REMOTE` from redirecting it. Callback userdata and the listener remain live through filter destruction. A release/acquire flag makes the initial timing and clock status available together, and a separate signal reports asynchronous startup rejection.
- `crates/daw-engine/tests/pipewire_duplex.rs` exercises real filters on private daemons. It bounds helper-process waits and reaps timed-out helpers. With `rt-guard` enabled, it checks allocations and deallocations in the actual native process trampoline and buffer path. `crates/daw-engine/tests/rt_no_alloc.rs` also checks the native adapter and buffer processor in release.

## 2. Observed private-graph behavior

The fixture operated with an inherited nonexistent remote, rejected a mismatched adaptive clock, and observed no nonzero output at the sink during 4,096-frame callbacks. It observed distinct stereo capture and nonzero stereo playback. Adaptive mode used 256 frames, and all 50 fixed-mode opens used 128. Three connected startup rejections produced zero callbacks. Both lifecycle cases ended with the same four client file descriptors they started with.

## 3. Verification

The commands below use Rust 1.97.0 and run from the 25B checkout. The workspace suite ran under Xvfb with process-local Mesa EGL. Validation logs and checksums are under `target/25b-isolation-repair/`.

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo +1.97.0 fmt --all -- --check` | Passed |
| Workspace Clippy | `cargo +1.97.0 clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| Workspace tests | `xvfb-run -a cargo +1.97.0 test --workspace --locked` | 717 passed, 17 ignored |
| Native Clippy | `cargo +1.97.0 clippy -p daw-engine --features native-pipewire --all-targets --locked -- -D warnings` | Passed |
| Native release allocation guard | `cargo +1.97.0 test -p daw-engine --release --locked --test rt_no_alloc --features native-pipewire` | 40 passed |
| Mapped-plane regression | `cargo +1.97.0 test -p daw-engine --features native-pipewire --locked --lib driver_pipewire::native::mapped_plane_accepts_only_aligned_samples_inside_its_capacity` | Passed |
| Private graph suite | `cargo +1.97.0 test -p daw-engine --locked --test pipewire_duplex --features native-pipewire -- --ignored --test-threads=1 --nocapture` | Passed |
| Guarded native trampoline | `cargo +1.97.0 test -p daw-engine --release --locked --test pipewire_duplex --features native-pipewire,rt-guard -- --ignored --test-threads=1 --nocapture` | Passed |
| Default dependency notices | `RUSTUP_TOOLCHAIN=1.97.0 python3 scripts/generate-third-party-notices.py --check` | Passed |
| Whitespace | `git diff --check af92d2d HEAD` | Passed |

The combined tree with main `d66de9f` passed native Clippy, the private fixture, and 45 release allocation tests. Its feature-off compiled inputs matched the preceding combined tree, which passed 809 workspace tests. An exploratory run against a cache shared with the archived merge tree produced unrelated type errors and used the merge tree's binary. The exact checkout and archived merge tree now use separate build caches. A fresh exact-checkout run reproduced the passing workspace and native results.

## 4. Dependencies and limits

The optional `native-pipewire` feature uses the MIT-licensed PipeWire, SPA and sys bindings at version 0.10.1. The 28 added crates.io versions use MIT, Apache-2.0, Apache-2.0 with the LLVM exception, BSD-3-Clause, or an applicable MIT or Unlicense choice. The 4 December OSV check for those versions returned no advisory IDs. The lockfile SHA-256 for that check is `c3d8988e8c49ab2b7fb51a38b1ca5705e5f88bcd3b27d491f86e58f8fb36a7ed`.

The feature-on Linux build requires PipeWire and SPA development headers, the `libpipewire-0.3` and `libspa-0.2` pkg-config files, and libclang for bindgen. The private fixture uses `pipewire`, `pw-dump` and `pw-link`. The test host used PipeWire 1.6.12 and libclang 23.1.5.

The native module is an engine entry point. The application driver and Settings selector still use the existing backends. An application caller must close the filter after observing a latched invalid-output fault. Measurements from the private graph cover callback timing only. Physical audio, round-trip latency and listening remain open.

## 5. Next priorities

After independent approval and CI on the PR head, integrate the engine checkpoint. The application follow-up can then connect it to the driver, device selection, recording and monitoring. Keep device identity, multichannel routing, XRUN reporting and owner hardware trials in their respective acceptance steps.

## 6. Git state and deliverables

- Branch `cube/25B`, draft [PR #74](https://github.com/TheGoldiestGoldy/Rusty/pull/74).
- The socket and clock repairs are committed in `ed0c5d4`. The latest work adds guarded trampoline coverage and latches malformed-output faults for control-thread teardown.
- The changes are limited to the engine module, its feature and lockfile, two test targets and this report.

## 7. Next-agent handoff

Verify the current PR head and exact-commit independent verdict before landing. Recreate the merge candidate whenever main changes. Use the private graph command above for stereo routing, startup failures and lifecycle verification. Keep the application stage and physical-device acceptance separate.
