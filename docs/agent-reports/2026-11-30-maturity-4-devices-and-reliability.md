# Rustie Agent Report: 2026-11-30 / Maturity 4, audio devices and reliability

> **Status:** Partial. Xrun counting, the panic guard, device-loss handling, the buffer-size setting, the band-limited resampler with a per-rate cache, removal of the per-Play `pactl` call and the release-mode allocation guard in CI are implemented. Native PipeWire and disk streaming were not done.
> **Workspace:** `~/Projects/Rustie`
> **Agent and date:** Claude, maturity run, 30 November 2026 (UTC)

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Stream health | `crates/daw-engine/src/health.rs` (new), `engine.rs`, `driver.rs`, `lib.rs` | `StreamHealth` atomics in `EngineTelemetry`; `XrunDetector` (callback gaps); cpal `Xrun` errors counted; `DeviceNotAvailable`/`HostUnavailable`/`StreamInvalidated` mark the device lost; `guarded_process` wraps the render in `catch_unwind`, outputs silence after a panic. Buffer range now 32..=2048. | Working (tests) |
| Panics removed | `instruments.rs`, `live_plugin.rs` | SoundFont retirement push and live MIDI kind decode no longer panic. | Working |
| Allocation guard | `daw-engine/Cargo.toml`, `daw-ui/Cargo.toml`, `daw-ui/src/main.rs`, `.github/workflows/ci.yml`, `tests/rt_no_alloc.rs` | `assert_no_alloc` without `disable_release`; CI step `cargo test -p daw-engine --release --locked --test rt_no_alloc`; opt-in `rt-guard` feature for the app. New rt case for the guard, xrun accounting and the silent panic path. | Working |
| UI | `crates/daw-ui/src/studio_audio_health.rs` (new), `studio.rs`, `studio_output.rs`, `studio_instruments.rs`, `studio_devices.rs`, `studio_boot.rs` | XRUN counter (click to reset) and stderr log; RESTART AUDIO after a caught panic; device lost → immediate stop, take kept, background probe every 2 s, message clears when the device returns; BUFFER combo with ms in Audio / MIDI devices, saved to `~/.config/rustie/audio-buffer-frames`; parked streams reused only when healthy and at the same buffer size; Play uses the background-probed server rate instead of `pactl`. | Working (tests); not tried on hardware |
| Resampler | `crates/daw-engine/src/audio_file.rs`, `studio_audio_health.rs` | rubato 0.16.2 `FftFixedInOut` replaces linear interpolation (delay removed, same length); media at the previous rate is kept and reused when the rate comes back. | Working |
| Docs | `docs/AUDIO_ENGINE.md`, `KNOWN_LIMITATIONS.md`, `FEATURE_MATRIX.md`, `CHANGELOG.md`, `THIRD_PARTY_LICENSES.txt`, `docs/DEPENDENCIES.md` | Stream health section; new dependencies listed (rubato MIT, realfft MIT, rustfft, num-complex, num-integer, primal-check, strength_reduce, transpose: MIT OR Apache-2.0). | Done |

## 2. Measurements

| Measure | main | This PR |
| --- | --- | --- |
| THD+N, 1 kHz sine, 44.1 → 48 kHz | −62.4 dB (linear) | −134.7 dB |
| Resampling 10 min of stereo, 44.1 → 48 kHz (release) | 0.30 s | 0.57 s |
| Switching rate 48 → 44.1 → 48 kHz | decodes every file twice | decodes once; switching back reuses the cache |
| Blocking `pactl` calls per Play (PulseAudio) | 2 (up to 2 s timeout each) | 0 |
| Smallest buffer accepted | 64 | 32 |
| `rt_no_alloc` in release | did not compile | 19 cases pass |
| Memory for 1 h stereo at 48 kHz | ~1.4 GB | unchanged (streaming not done) |
| Play to first callback (PipeWire), minimum stable buffer on the AIR 192|6 | not measured | not measured, needs Johnny's PC |

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `cargo fmt --all -- --check` | Passed |
| Rust tests | `cargo test --workspace --locked` | 371 passed, 3 ignored (main: 361 passed, 2 ignored) |
| Clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| Release alloc guard | `cargo test -p daw-engine --release --locked --test rt_no_alloc` | 19 passed |
| Notices | `python3 scripts/generate-third-party-notices.py --check` | Passed after regeneration |
| rt-guard build | `cargo check -p daw-ui --features rt-guard --locked` | Passed |
| App launch/UI | Not launched for this brief | Not tested |
| Audio output | No sound card in the cloud container | Not tested |

## 4. Known issues and limitations

- **Not done: native PipeWire backend.** It needs the `pipewire` crate (libpipewire headers and libclang to build) and a new stream implementation; left for a follow-up. PipeWire still works through its PulseAudio and JACK layers, and the per-Play `pactl` call that caused part of the start delay is gone.
- **Not done: disk streaming of long clips.** Every consumer of `PreparedAudio` (graph, waveform, export, audio editor, plug-in render) expects the whole file in memory; streaming needs agent 1's clip source to land first. Memory for long files is unchanged.
- The default panic hook still formats its message on the audio thread when a panic happens; the payload itself is leaked rather than freed there.
- The xrun detector only sees gaps the backend exposes; PulseAudio's large server buffer can hide dropouts.
- Device return is matched by device name.

## 5. What remains: next priorities

- P1: Johnny's hardware checks (buffer 64/32/256 with the XRUN counter, unplug during play and during a take, Play right after launch, 44.1 kHz import).
- P1: Disk streaming on top of agent 1's clip source (acceptance: 2-hour WAV under 200 MB resident, seek within one buffer).
- P2: Native PipeWire backend with graph rate/quantum read directly.

## 6. Git state and deliverables

- Branch: `claude/project-thread-85wwbu-04-devices-reliability`, based on main `4d94895`. Committed and pushed.
- New files: `crates/daw-engine/src/health.rs`, `crates/daw-engine/tests/panic_guard.rs`, `crates/daw-engine/tests/buffer_sizes.rs`, `crates/daw-ui/src/studio_audio_health.rs`, this report.
- Secret/privacy checks: no credentials or personal paths added.

## 7. Next-agent handoff

Agent 1: the callback now goes through `StreamHealth::guarded_process`; keep it when changing the render path, and add new render paths to `rt_no_alloc.rs` (it runs in release in CI). Agents 5 and 6 touched `studio.rs` too; expect small merge conflicts around driver configs (`driver_config()` replaces the inline `DriverConfig` literals).
