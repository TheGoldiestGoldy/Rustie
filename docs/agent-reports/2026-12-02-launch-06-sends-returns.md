# Rustie Agent Report: 2026-12-02 / Launch 06 sends, returns and master chain

> **Status:** Implemented. Engine, model, graph compile, mixer/CHANNEL/Arrangement UI and tests are done; Johnny's listening and hands-on check are pending.
> **Workspace:** `~/Projects/Rustie-wt/06-sends-claude`, branch `launch/06-sends-returns`
> **Agent and date:** Claude (Opus 5.5), 2026-12-02 UTC, building on phase A by ChatGPT/Codex (`docs/agent-reports/2026-12-02-launch-06-sends-phase-a.md`)

## 1. What I implemented

Phase A (ChatGPT/Codex) added project format v3 (Return channels, `Track.sends`, `Project.master`), the v2→v3 migration and fixtures, post-fader send routes and the master native chain in the graph compiler, and the first regression tests. I verified it (all its tests pass) and built the rest on it.

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Engine | `crates/daw-engine/src/graph.rs` | `set_route_gain` sets a target each route glides to, at most 0.1 dB per sample (snap below -80 dB), same in frame and block paths. `GraphBuilder::route_pre_fader` reads the post-effects, pre-fader tap (`key_out`). | Working, tested |
| Model | `crates/daw-core/src/model.rs` | Return solo semantics (`track_audible`, `direct_outputs_cut`), `send_gain`, `next_return_name`, `keep_returns_last`, `MAX_RETURNS`. | Working, tested |
| Graph compile | `crates/daw-ui/src/studio.rs` | Returns compile with groups (node id from track id, plug-in inserts load); a silent route from every sending channel to every return; pre-fader routes; direct-out cut on return solo; live route list for knob moves. | Working, tested |
| Live mixer | `crates/daw-ui/src/studio_sends.rs`, `studio_history.rs`, `studio_live_params.rs` | `push_mixer_routes` sends only changed route gains plus the master fader; undo of send/master-fader moves is live. | Working, tested |
| Mixer UI | `crates/daw-ui/src/studio_track_management.rs` | `+ RETURN`, "Add return track" in menus, send knobs per return (right-click PRE), return strips, MASTER strip with fader, FX list, click-to-select and Library drop. | Renders headless; not hand-tested |
| CHANNEL tab | `studio_channel.rs`, `studio_devices.rs` | Master chain shown and edited when MASTER is selected; Library effects go to the master. | Tested headless |
| Other UI | `studio_views.rs`, `studio_session.rs`, `ember_grid.rs`, `studio_library_dnd.rs`, `studio_plugins_menu.rs`, `studio_plugin_discovery.rs`, `studio_channel_clipboard.rs`, `studio_automation.rs`, `studio_meters.rs` | RET tags, return colour, return automation and meters, plug-ins allowed on returns and refused on the master, channel copy keeps sends. | Working |

## 2. Current state and real screenshots

No screenshots: I did not open the app on a display, and heard nothing. Evidence is render and headless-UI tests only.

## 3. Verification

See the PR body for the exact summary lines (fmt, clippy, workspace tests, rt_no_alloc). Toolchain: cargo 1.100.0 (1.97.0 is not installed on this PC).

## 4. Known issues and limitations

- The master takes built-in effects only (no `live_inserts` on `MasterChannel`, a deviation from the brief's model line). Plug-ins go on returns or groups.
- On an audio track with live plug-in inserts, a pre-fader send taps before the plug-ins.
- Every channel has a silent route to every return, so a return with latency delays the master by it even with all sends off.
- Send levels are not automatable yet (brief 07).

## 5. What remains: next priorities

- P0: Johnny's listening test and the five Try-this steps.
- P1: master plug-in inserts if wanted; send automation (brief 07).

## 6. Git state and deliverables

Branch `launch/06-sends-returns`, pushed; one PR. Project format changes, so the PR waits for Johnny (CONFIRMATIONS B1).

## 7. Found, not fixed

- The delete-track confirmation still says "Undo is not yet available" although track deletion is undoable through the project history.
