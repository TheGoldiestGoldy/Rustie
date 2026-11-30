# 2026-11-29: Playback starts in milliseconds instead of ~2 s

Step 1 of the Ember/Grid + Beta 1 sequence. Targets Beta 1 gate 2.

## What I implemented

- **Root cause.** `start_playback_with_sources` dropped the driver and called `AudioDriver::start` on every Play. A freshly opened PulseAudio playback stream receives one or three callbacks (the prebuffer) and is then not pulled by the server for about 1.95 s. This happened with CPAL's native PulseAudio host and with the ALSA-pulse plug-in, at 44.1 and 48 kHz, and with 64, 128 and 512 frame buffers. A plain CPAL stream with no Rusty code shows the same stall, so it is a property of new streams, not of the render engine. Changing PulseAudio `prebuf` did not help.
- **Engine graph swap** (`daw-engine/src/engine.rs`). `Controller::replace_graph` sends a boxed graph through a 2-slot SPSC ring. The callback swaps it in at the next block boundary, returns the old box through a second ring (dropped on the control thread by `collect_retired`), stops the transport and clears pending events and gain ramps. Commands carry a graph epoch, so anything written for the old graph but not yet drained is discarded. No allocation or free on the audio thread.
- **Driver** (`daw-engine/src/driver.rs`). `AudioDriver::replace_graph` rejects a graph whose sample rate differs.
- **UI** (`daw-ui/src/studio_output.rs`, new). Stop, Pause, edit rebuilds and MIDI monitor changes now park the open stream instead of closing it. Play and the instrument monitor reuse the parked stream when it is alive and matches backend and rate, otherwise they open a new one. A silent stream opens on the first frame so the first Play is fast too. Stall, capture-failure and device-change paths still close every stream.
- **Probe** (`daw-ui/src/main.rs`). `--probe-transport` now also measures 20 warm Plays (Stop, swap graph, Seek, Play) and fails above 100 ms.

## Verification

- `cargo test --workspace --locked`: 178 passed, 0 failed, 2 ignored (opt-in). New tests: three graph-swap unit tests and one realtime allocation guard (`replacing_the_graph_on_a_running_callback_neither_allocates_nor_frees`).
- `cargo fmt --all -- --check` and strict Clippy (`-D warnings`, Rust 1.97.0) pass on top of the lint-fix commit adbc3c3.
- Virtual PulseAudio null sink in a cloud container:
  - Cold stream, before and after: first advance 1,952 to 1,997 ms in every run (unchanged, expected).
  - Warm Play, 20 runs each: 44.1 kHz 64/128/512 frames worst 9.2 / 15.4 / 13.3 ms; 48 kHz worst 8.9 / 13.5 / 14.2 ms; ALSA-pulse path worst 2.3 ms.
- **Not tested:** physical output on the AIR 192|6, audible onset, GUI click-through. No speakers or headphones were available.

## Known issues and limitations

- The very first stream after launch still needs ~2 s to start. It now opens at startup, so it is ready unless Play is pressed in the first two seconds.
- A device or sample-rate change still opens a new stream, with the same one-off delay.
- The parked stream keeps the sink busy, so PulseAudio will not suspend the output while Rusty is open.
- Session launches queued before a graph swap are not epoch-tagged. The UI clears Session state on Stop, so this has not been observed.

## Next

Owner check: launch Rusty, wait three seconds, press Play, and confirm beat 1 is heard immediately. Repeat Stop and Play a few times. Next step in the sequence is click-to-seek.

## Git

Branch `claude/project-thread-3mmu64`, based on `claude/project-thread-xw1pij` (lint fix). Committed and pushed in a draft PR; not merged.
