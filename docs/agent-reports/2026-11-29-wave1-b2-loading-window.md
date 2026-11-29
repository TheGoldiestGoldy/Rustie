# Wave 1 B2: small loading window (29 November 2026)

## What I implemented
- `crates/daw-ui/src/studio_boot.rs` (new): `BootSequence` stage state machine, `Boot` loader, loading-window painter, `RustyApp` (loading phase, then Studio), saved window size.
- `main.rs`: starts with `RustyApp::boot_viewport` (420 x 140, undecorated, not resizable, centred). CLI paths unchanged.
- `studio.rs`: `Studio::new_deferred`; project loading split into `read_project_file` / `prepare_audio_file` / `install_project` so the loader decodes off the UI thread; `pactl` calls bounded by `command_output_within` (2 s).
- `studio_browser.rs`, `studio_instruments.rs`: library, plug-in and SoundFont discovery split into pure functions that worker threads run.

Stages: FONTS, AUDIO ENGINE (rate negotiated, silent output open, first callback seen), LIBRARY, PLUG-IN SCAN, PROJECT, SOUNDFONTS (project banks + default bank under 256 MB), READY. Timeouts 10/12/20/20/180/90 s. Failure shows the reason with RETRY / CONTINUE; Esc quits.

## Verification
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` pass (7 new tests: monotonic progress, ready only after all stages, failure/retry/continue, timeouts, saved-size clamp, project loader errors, painter).
- Xvfb/X11: starter session boots in about 5 frames; a 6-file project shows PROJECT decoding progress, then the window becomes 1540 x 940 at (30, 30) on a 1600 x 1000 screen. Audio failure (no ALSA config) and broken `.sf2` failure both showed RETRY / CONTINUE; CONTINUE opened the main window with the reason in the error bar.
- Screenshots: `docs/screenshots/loading-window.png`, `loading-window-failed.png`, `loading-then-main-window.png`.

## Known limits
- Not run under Wayland. Wayland compositors ignore window positions; the resize uses `InnerSize`, which Wayland honours.
- Xvfb has no window manager, so title-bar decorations after the switch were not visible here.
- A stage that times out leaves its worker thread running until the blocking call returns.

## Git
Committed on `wave1/lane-b`; not pushed.
