# Rustie Agent Report: 2026-11-29 / Loop bracket, automation lanes, COMP, piano roll layout

> **Status:** Implemented. Render, unit and UI-input tests pass; nothing was listened to on hardware.
> **Workspace:** cloud container, branch `claude/project-thread-8lfkkl`, stacked on PR #4 (`claude/project-thread-3mmu64`).
> **Agent and date:** Claude (cloud session), 29 November 2026 UTC.

These are the four Ember/Grid mockup features that PR #4 left out.

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Loop wrap (engine) | `daw-engine/src/engine.rs` | `EngineCommand::SetArrangementLoop`. The project clock jumps from the loop end back to the start on the exact frame. Arrangement events stay on an unwrapped clock (`EngineTelemetry::timeline_frame`), so the UI can schedule each pass ahead of time. A playhead already past the end plays on. `loop_wraps` counts wraps. | Working (render tests) |
| Schedule with loop and chase | `daw-engine/src/arrangement_schedule.rs` (new) | `ArrangementSchedule` + `ScheduleCursor` replace the flat MIDI event list. They emit notes and automation from any start frame, release held notes at the loop end, and restore notes and automation values at every loop start. Bounded: an empty loop region does not spin. | Working (7 unit tests) |
| Automation ramps | `engine.rs`, `graph.rs` | `RampPan` joins `RampGain` in the same preallocated ramp table, tracked per node and parameter. `SetPan` cancels only a pan ramp. | Working (tests) |
| COMP DSP | `daw-engine/src/effects.rs` | Stereo-linked feed-forward peak compressor with a 6 dB soft knee, attack/release smoothing in dB and makeup gain. Bad settings are clamped. Gain reduction is published per node via `EngineTelemetry::node_gain_reduction`. | Working (tests, no-alloc guard) |
| Model | `daw-core/src/model.rs`, `lib.rs` | `Project.arrangement_loop`, `Track.automation` (`AutomationLane`, `AutomationPoint`, `AutomationTarget::{Volume, Pan}`), compressor fields on `BuiltinEffect`. Every field is optional, so older projects still load (tested). | Working |
| Loop bracket UI | `daw-ui/src/studio_automation.rs` (new), `studio_views.rs`, `studio.rs` | Drag in the top 11 px of the ruler to draw the bracket. Drag an edge to resize it, drag inside to move it, double-click to switch it on or off. There is a loop key in the transport, a `LOOP 02 → 06` key in the toolbar, and **L** toggles it (L stays a note while the instrument rack's typing keyboard is open). The bracket is amber in the ruler with a faint wash over the lanes. The playhead folds back into the bracket. Takes never loop. | Working (UI tests, screenshot) |
| Automation lanes UI | `studio_automation.rs`, `studio_views.rs`, `studio_track_management.rs` | Right-click a track, then **Automation ▸ Show volume/pan automation**. The lane sits under the track's clip row. Click or drag on empty space to add a point (snapped to 1/16 when SNAP is on), drag a point to move it, right-click or double-click to delete it. ON and X keys sit in the lane header. Fader or mute changes during playback respect the playing lane. Playback re-chases when a drag ends. | Working (UI tests, screenshot) |
| COMP device UI | `daw-ui/src/studio_devices.rs` | New COMP device with a gain-reduction needle VU (spring ballistics) and THRESH, RATIO, ATTACK, RELEASE and MAKEUP knobs. Also fixes `eg_device_knob`, whose centred layout spread knobs across the row and widened the Devices window. | Working (screenshot; needle not seen moving) |
| Piano roll layout | `daw-ui/src/studio_piano.rs` | Ember/Grid toolbar (display title, keys for HIGHLIGHT/FOLD/IN KEY, mono labels, DUP/DEL keys), light-chassis keyboard, black rows with octave hairlines, dot grid, bone notes (orange plus crop marks when selected), dimmed area after the clip end, carbon ruler with `01` bar numbers, playhead with cap, LED-ladder velocity lane. All editing behaviour and its tests are unchanged. | Working (screenshot) |

## 2. Current state and real screenshots

Real captures of the debug build under Xvfb (software GL), 1600×1000:

- `docs/screenshots/ember-grid-loop-automation-piano.png`: loop 02→06 lit, a volume lane on track 1, a pan lane on track 2, and the new piano roll.
- `docs/screenshots/ember-grid-comp.png`: the COMP device in the FX Chain.

The container has no sound card, so nothing played: the playhead and needle are at rest.

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `cargo fmt --all -- --check` | Passed |
| Rust tests | `cargo test --workspace --locked` | 207 passed, 0 failed, 2 ignored (PR #4 had 186) |
| Clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` (Rust 1.97.0) | Passed |
| CI | GitHub Actions on PR #5 | Green |
| Release | `cargo build --release -p daw-ui` | Not run here; CI builds debug |
| App launch/UI | Launched with a fixture project under Xvfb; closed the quick-start window, opened Devices → FX Chain with xdotool, captured the screen | Verified visually |
| Audio output | none | **Not tested.** No device in the container |
| Regression | New tests: loop wrap is frame exact; events follow the unwrapped clock; no loop past the end or when disabled; pan ramps; compressor ratio, knee, makeup and meter; RT no-alloc with COMP + loop + ramps; cursor loop/chase/automation; UI drag tests for the loop bracket and automation points; save/reload and legacy JSON | Pass |

## 4. Known issues and limitations

- **Loop seam:** the wrap is a hard jump with no crossfade. Sustained audio clips or long reverb sends can click at the seam. Notes are released at the end and re-chased at the start, so held notes retrigger.
- **Automation scope:** volume and pan only, in Arrangement only (Session ignores lanes). On audio tracks the curve drives every clip node of the track. Effect parameters, sends and tempo are not automatable.
- **Mute with automation:** muting a track removes its volume curve until the next play or seek re-chase. Unmuting restores the lane's current value immediately (`volume_changed` reads the lane).
- **COMP meter:** shows the deepest reduction of all compressors on the track's nodes, so two COMPs on one track share one reading.
- **Commit split:** the engine commit `d12a432` alone does not build the UI crate (a new enum variant). Its UI commit `caf2ba5` fixes that. Squash on merge if bisectability matters.
- Nothing here has been heard on the AIR 192|6.

## 5. What remains: next priorities

- **P0 (owner):** listen to a 4-bar loop with the demo MIDI. Acceptance: no stuck or missing notes at the wrap, and a timing error at the seam you cannot hear.
- **P0 (owner):** draw a volume fade and a pan sweep, play across them, then seek into the middle of a segment. Acceptance: the level jumps to the curve value, no zipper noise.
- **P1:** a 5–10 ms crossfade at the loop seam for audio clips. Sends and effect-parameter automation.
- **P1:** COMP sidechain and a transfer-curve view (`compressor_reduction_db` is already shared for drawing).

## 6. Git and files

- Branch `claude/project-thread-8lfkkl`, pushed. Draft PR #5 against `claude/project-thread-3mmu64` (PR #4). Nothing merged, main untouched.
- New: `crates/daw-engine/src/arrangement_schedule.rs`, `crates/daw-ui/src/studio_automation.rs`, the two screenshots, and this report.

## 7. Instructions for the next agent

Arrangement events must be scheduled through `ScheduleCursor` on the unwrapped timeline. Never rebase `arrangement_origin` on a loop wrap. Any new automatable parameter needs an `AutomationParam` variant, a `set`/`ramp` mapping in `AutomationCurve`, and a ramp slot in the engine.
