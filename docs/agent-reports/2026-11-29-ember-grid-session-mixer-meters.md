# 2026-11-29: Session, Mixer and real track meters

Step 6 of the Ember/Grid + Beta 1 sequence.

## What I implemented

- **Engine: per-node peaks** (`daw-engine`)
  - `AudioGraph` keeps a preallocated post-fader peak per node, updated as each node is rendered.
  - Once per callback block, `RenderEngine::process_interleaved` publishes them to the new `EngineTelemetry::node_peaks` and resets them. This is a fixed table of 512 `AtomicU64` slots, each packing `(node id << 32) | f32 bits`.
  - The audio thread does no allocation, locks or syscalls for this. Only relaxed stores are used.
  - Graphs with more than 512 nodes meter only their first 512.
- **UI: track meters** (`studio_meters.rs`)
  - Each frame, a track's level is the loudest node it owns:
    - a MIDI track: its synth node, its live-plugin bus, and its Session clip voices
    - an audio track: its clip nodes
    - a group: its bus
  - The level runs through `EgMeter` ballistics.
  - With no running driver, every meter rests at zero. Nothing is simulated.
  - Repaints are requested only while some meter is moving.
- **Arrangement**: each track header has a thin vertical segment meter on its right edge.
- **Mixer**:
  - Strips:
    - Carbon strips, with an ember edge on the selected one.
    - Track-colour tab, number and name.
    - M/S hardware keys.
    - The fader has a 24-segment live meter beside it.
    - The pan slider became a knob, and double-click centres it.
    - Routing is shown in mono.
  - Master strip: a 32-segment segment meter driven by the same master meter as the transport, plus a readout in dBFS.
- **Session**:
  - Track headers:
    - Carbon headers with a colour cap.
    - M/S keys, a stop key, and a live meter.
  - Clips:
    - Graphite slots with a header band in the track colour, which turns ember while active.
    - A status LED and label (READY, QUEUED, LOOPING, STOPPING, ARMED).
    - A launch key, plus a glowing progress line while looping.
    - Crop marks on the selected clip.
  - Group slots are hatched.
  - Each scene row has a LAUNCH key, and the master cell has a meter.
  - Ambiguous symbols (◷, ●, ＋) were replaced with text.

## Verification

- New engine test `node_peaks_report_each_node_per_block_and_reset`:
  - A stopped transport reads 0.
  - A tone node meters above 0.05, and a zero-gain node meters 0.
  - The master equals the tone.
  - Unknown ids are absent, and peaks reset every block.
- New UI test `audio_tracks_meter_their_clip_nodes_and_groups_their_bus`.
- `rt_no_alloc` (12 tests) still passes with peak publishing in the callback.
- `cargo test --workspace --locked`: 186 passed, 0 failed. Strict Clippy and fmt pass.
- GUI under Xvfb, playing the demo through PulseAudio (null sink):
  - `docs/screenshots/ember-grid-mixer-playing.png`: three channel meters at different heights that follow their faders (100%, 34%, 22%), and the master meter lit.
  - `docs/screenshots/ember-grid-session.png`
  - `docs/screenshots/ember-grid-arrangement-playing.png`: playhead wake while playing.
- **Not tested:** listening on real speakers, and a Session clip launched with a real mouse. Meter levels were only checked visually against the faders.

## Known issues

- In a short window the Mixer strips are taller than the panel, so the pan knob scrolls below the fold. This is the existing scroll behaviour.

## Git

Commit on `claude/project-thread-3mmu64`, draft PR #4. Not merged.
