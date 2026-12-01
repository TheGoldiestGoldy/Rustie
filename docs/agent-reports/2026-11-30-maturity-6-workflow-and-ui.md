# Rustie Agent Report: 2026-11-30 / Maturity 6, workflow and UI

> **Status:** Implemented. Hands-on listening and mouse acceptance by the owner are still open.
> **Workspace:** cloud checkout of `TheGoldiestGoldy/Rustie`, branch `claude/project-thread-85wwbu-06-workflow-ui`, from `main` `4d94895`.
> **Agent and date:** Claude (maturity plan run), 2026-11-30 UTC.

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Always-on input monitoring | `studio.rs` (graph compiler, `monitor_node`, `monitor_gain`, `volume_changed`, `restart_for_edit`), `studio_recording.rs` (`toggle_arm`, `ensure_input_monitoring`, per-track `input_probes`), `daw-engine/src/graph.rs` | Every audio track has a live-input monitor node fed by its own ring, running the track's effects, fader, pan and group. Arm/disarm ramps its gain over 128 frames, so arming never rebuilds the graph or restarts playback. With the song stopped, an output stream runs so armed inputs are heard. The stopped-transport render now plays live-input sources. Checkbox, `input_monitor_enabled`, `pending_monitor` and `RECORD_MONITOR_ID` removed. | Working in tests; not heard on hardware |
| Several armed tracks | `studio_editing.rs` (`toggle_track_arm`, `record_target_track`) | Audio arms are independent; a MIDI arm stays exclusive among MIDI tracks. REC records into the selected armed track, else the first armed one. | Working |
| Input discovery off the UI thread | `studio_recording.rs` (`capture_device_cache`, `capture_devices_now`) | PulseAudio source listing runs on a helper thread; the UI only collects results. REC waits (bounded, 2 s) only if nothing was ever discovered. | Working |
| Input drop-down | new `studio_input_picker.rs`; used in `studio_views.rs` (Arrangement header), `studio_track_management.rs` (Mixer strip), `studio_session.rs` (Session header), `studio_channel.rs`/`studio.rs` (CHANNEL input card, empty-track panel) | One compact menu: Auto plus each input's `In 1`, `In 2`, `In 1+2 (stereo)`. Writes `record_input`, `record_input_id`, `record_input_channels` like the Devices window. Missing saved input in red. | Working |
| Plug-ins menu | new `studio_plugins_menu.rs`, `studio_views.rs` | Rescan, Insert plug-in on selected track (searchable picker), Render selected clip through a plug-in (former bottom-panel tool in a window), Plug-in folders and scan report. Audio / MIDI devices in View. "FX chain (bottom panel)" context entry removed. | Working |
| Library on the right, direct inserts | `studio_browser.rs`, `studio_library_dnd.rs`, `studio_plugin_discovery.rs` | `SidePanel::right`, exact width kept. Clicking or dropping a CLAP/VST3 plug-in inspects it in the background and inserts it; a class picker appears only when several classes fit. VST2 opens the offline render tool. | Working (with stub classes in tests; no real plug-in in the cloud) |
| CHANNEL tab | new `studio_channel.rs`, `studio.rs` (`Detail::Channel`), `studio_devices.rs`, `studio_plugin_render.rs` (`live_insert_status`) | DEVICE and FX CHAIN merged. Shows input card (audio) or instrument card (MIDI), then effect cards, then the plug-in card. Empty chain: one line. ADD DEVICE rack and PLUG-IN INSERT section removed. | Working |
| Help and docs | `studio_help.rs`, arm hover text, `docs/UI_UX_SPEC.md`, `docs/GETTING_STARTED.md`, `docs/FEATURE_MATRIX.md`, `docs/KNOWN_LIMITATIONS.md`, `CHANGELOG.md` | Updated for every moved control. | Done |

## 2. Current state and real screenshots

Captured from the compiled debug build under Xvfb (software GL), 1540x940, in `docs/screenshots/maturity-6/`:
`before-main.png`, `before-fx-audio.png` (main: Library left, DEVICE / FX CHAIN tabs, ADD DEVICE rack, plug-in section) and `after-main.png`, `after-channel-midi.png`, `after-channel-fx.png` (EQ8 and Vocal Reverb added with one Library click each), `after-plugins-menu.png`, `after-mixer.png`.

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `cargo fmt --all -- --check` | Passed |
| Rust tests | `cargo test --workspace --locked` | 361 → 374 passed (in-container, before the final docs commit), 0 failed, 2 ignored (unchanged opt-in tests) |
| Clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| App launch/UI | Debug build under Xvfb; clicked Skip tutorial, CHANNEL, MIXER, + AUDIO, Library FX tab, EQ8, Vocal Reverb, Plug-ins menu with `xdotool` | Verified visually (screenshots above) |
| Audio output | No audio device in the cloud container | Not tested. Nobody has heard monitoring yet. |
| Regression | `rt_no_alloc` (19 cases incl. new), monitoring, input picker, plug-in insert, channel and drift tests | Passed |

## 4. Known issues and limitations

- Monitoring latency is not measured on hardware. The monitor ring has no drift correction (see `docs/KNOWN_LIMITATIONS.md`).
- A Library item dropped on the CHANNEL tab is appended; drop-at-position between cards is not implemented.
- In the CHANNEL tab, the instrument card sits above the effects row (top to bottom, then left to right), not in a single left-to-right row, because the drum rack and sampler editors need the height.
- The monitor node runs a second copy of the track's effects (clip nodes have their own copy). Agent 1's track-node graph will merge these.
- Pre-existing on `main`: adding a track from the Mixer tab can leave the Arrangement scrolled sideways with headers off screen.

## 5. What remains: next priorities

- P0 (owner): the "Try this" checks in the PR, especially hearing the mic on arm and arming during playback.
- P1 (agent 1): replace the always-present monitor nodes with a live graph edit once tracks are graph nodes.
- P1 (agent 3): plug-in windows, manager and recently used go in the new Plug-ins menu.

## 6. Git state and deliverables

- Branch: `claude/project-thread-85wwbu-06-workflow-ui`. Committed and pushed.
- New files: `crates/daw-ui/src/studio_input_picker.rs`, `studio_plugins_menu.rs`, `studio_channel.rs`, screenshots in `docs/screenshots/maturity-6/`.
- No secrets; no personal media.

## 7. Next-agent handoff

Agent 3 builds on the Plug-ins menu (`plugins_menu`, `PluginWindows`) and the CHANNEL plug-in card (`channel_plugin_card`). Agent 1 should port `monitor_node` into the per-track node and drop the duplicated monitor effect rack.
