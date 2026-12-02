# Rustie Agent Report: 2026-12-02 / Launch 02A plug-in parameters

> **Status:** Implemented (PR A of brief 02). Automation of plug-in parameters is PR B (`launch/02b-plugin-automation`).
> **Workspace:** `~/Projects/Rustie-wt/02-plugin-params`, branch `launch/02-plugin-params`
> **Agent and date:** Claude (launch agent 02), 2 Dec 2026 UTC

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Parameter wire format and table | `crates/daw-engine/src/plugin_params.rs` (new) | Normalized parameter events, list/report encoding with bounded lengths, UI-side `PluginParamTable` | Working, unit-tested |
| Realtime bridge | `crates/daw-engine/src/live_plugin.rs` | Per-insert lock-free UI→audio ring (`rtrb`, 256), up to 64 sample-stamped param events per 128-frame block, carry-over on a full queue and across seek, control-side table/refresh/dirty | Working, unit + `rt_no_alloc` tested |
| CLAP worker | `crates/daw-plugin-host/src/clap_stream.rs`, `stream_params.rs` (new) | `clap.params` list/value/value_to_text, `CLAP_EVENT_PARAM_VALUE` at the block offset, output events reported back | Working (fixture + LSP CLAP) |
| VST3 worker | `crates/daw-plugin-host/src/vst3_stream.rs` | `get_parameters`, `set_parameter_at` (sample offset), `get_parameter_changes`, `format_parameter` | Built, no real VST3 available to test |
| Parent bridge | `crates/daw-ui/src/studio_live_plugins.rs` | Reads the list after readiness, sends param packets, reads value reports | Working (fixture e2e) |
| CHANNEL card | `crates/daw-ui/src/studio_plugin_params.rs` (new), `studio_channel.rs`, `studio.rs`, `studio_history.rs` | Search, knob / step slider, plug-in value text, greyed hidden/non-automatable, reset, auto-load when idle, state capture on gesture end (one undo step), capture of moved values before a graph rebuild | Headless-tested; not hand-tested |
| Model | `crates/daw-core/src/model.rs` | `ClapLiveInsert::last_touched: Option<u32>` (serde default, skipped when None) | Working |
| Test plug-in | `crates/daw-plugin-host/tests/fixtures/rusty-test-clap/` (new workspace member, GPL-3.0-or-later) | CLAP that outputs its Level as DC and moves its own Follower parameter | Working |

## 3. Verification

| Check | Command | Result |
| --- | --- | --- |
| Format | `cargo fmt --all -- --check` | Passed |
| Clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| Tests | `cargo test --workspace --locked` | see PR body (before 593 passed / 13 ignored) |
| Realtime guard | `cargo test -p daw-engine --release --locked --test rt_no_alloc` | Passed, new case `saturated_live_plugin_parameter_events_are_allocation_free` |
| Notices | `python3 scripts/generate-third-party-notices.py --check` | Passed (only a local workspace crate was added to `Cargo.lock`) |
| Real plug-in | `cargo test -p daw-ui real_lsp_clap_limiter_lists -- --ignored` | LSP Limiter Stereo CLAP 1.2.37: 33 parameters, value and text round trip |
| Toolchain | rustc 1.100.0 (1.97.0 not installed) | — |

Not verified: GUI by hand, audio by ear, Surge XT (not installed on this PC; only a Windows build is on the G drive), any real VST3 (`lsp-plugins.vst3` still fails to load in vst3-host).

## 4. Known issues and limitations

- Parameters exist only while the plug-in runs; the card starts the idle engine once (like a MIDI keyboard monitor) and otherwise offers LOAD PARAMETERS.
- A Session lane's separate plug-in instance does not follow knob moves until the next graph rebuild (it restores the captured state then).
- Text-to-value typing, parameter groups as a tree, and modulation (`CLAP_EVENT_PARAM_MOD`) are not done.
- Each gesture end waits up to ~40 ms for the plug-in's echo and then captures native state (bounded 1.2 s), on the UI thread.

## 6. Git state

Branch `launch/02-plugin-params`, pushed; PR "Launch 02A: plug-in parameters". Project format: unchanged version 2; one optional additive field.

---

# Launch 02B: plug-in parameter automation (branch `launch/02b-plugin-automation`, stacked on 02A)

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Model + format | `crates/daw-core/src/model.rs`, `migrate.rs`, fixtures `v3-current.slate.json`, `schema-v3-keys.txt` | `ClapLiveInsert::uid`, `AutomationTarget::PluginParam { insert_uid, param_id }`, schema 2 → 3 (`legacy_insert_uid`), `Project::ensure_insert_uids` | Working, fixture-tested |
| Engine | `arrangement_schedule.rs`, `engine.rs`, `graph.rs`, `effects.rs`, `live_plugin.rs` | `AutomationParam::Plugin`, `SetPluginParam`/`RampPluginParam`, bridge key + 8 ramps (32-frame pacing, exact end frame) | Working, unit + rt tested |
| UI | `studio_automation.rs`, `studio_plugin_params.rs`, `studio_views.rs`, `studio_track_management.rs`, `studio_live_plugins.rs`, `studio.rs` | Lanes named after the parameter; right-click knob → Show automation; track menu → last-moved parameter; AUTOMATED filter key | Headless-tested; not hand-tested |

Tests: `a_step_reaches_the_plugin_on_its_exact_frame_and_ramps_are_paced`, `a_seek_drops_running_ramps`, `a_plugin_parameter_lane_compiles_to_a_curve_on_the_insert_node`, `plugin_automation_lands_on_its_frame_in_export_and_export_matches_playback` (real worker + test CLAP: the step is in the WAV on its exact frame and export equals device-callback playback sample for sample), fixture migration assertions, rt case `plugin_parameter_automation_lane_plays_chases_and_wraps_without_allocating`.

Format: **changed**, version 2 → 3. Brief 06 also plans a version 3; whichever merges second renumbers its step.
