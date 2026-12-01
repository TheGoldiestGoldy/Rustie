# Rustie Agent Report: 2026-12-01 / Maturity 3, stage 1 (several plug-ins per track)

> **Status:** Partial. Brief 3 ships in stages. Done here: scope item 7 (multiple inserts per track, with migration). Not done: shared-memory IPC (1), editor windows (2), parameters (3), parameter automation (4), tempo and transport to plug-ins (5), host extensions (6), plug-ins in export (8), menu items (9).
> **Workspace:** `~/Projects/Rustie`
> **Agent and date:** Claude, maturity run, 1 December 2026 (UTC)

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Model | `crates/daw-core/src/model.rs` | `Track::live_clap: Option<ClapLiveInsert>` becomes `live_inserts: Vec<ClapLiveInsert>` (serialized as `live_inserts`, still reads `live_clap` as one object or a list). `live_clap()` / `live_clap_mut()` return the first insert. On a MIDI track insert 0 is the instrument. | Working |
| Migration | `crates/daw-core/src/migrate.rs`, fixtures | Schema version 2; `v1_to_v2` turns the old `live_clap` object into a one-item list. New fixture `v2-current.slate.json` and key list; the v1 fixture stays and is checked to keep its insert and state blob. | Working |
| Graph | `crates/daw-ui/src/studio.rs` | Audio tracks and groups load every enabled insert into one bus in order, latency summed; MIDI tracks load the instrument then any plug-in effects. Controls are kept per insert (`live_clap_controls` keyed by track and index) with the runtime slot, so state capture saves each insert's own state. | Working (compiles, model tests; not run against real plug-ins in the cloud) |
| UI | `studio_channel.rs`, `studio_plugins_menu.rs`, `studio_plugin_render.rs`, `studio_devices.rs`, `studio_drum_rack.rs`, `studio_export.rs` | One CHANNEL card per insert (`ChannelCard::Plugin(index)`); adding a plug-in to an audio track or group appends, a MIDI instrument replaces; export still refuses when any insert is enabled. | Working |
| Snapshot size | `crates/daw-core/src/snapshot.rs` | Counts every insert's state blob. | Working |

## 2. Before and after

| Measure | Before | After |
| --- | --- | --- |
| Plug-ins per audio track | 1 | Any number, in order |
| Tests | 453 | 455 |

## 3. Verification

| Check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| `cargo test --workspace --locked` (null sink) | 455 passed, 5 ignored |
| `cargo test -p daw-engine --release --locked --test rt_no_alloc` | 26 passed |
| Third-party notices | Passed |
| Real plug-ins | Not tested: the cloud has none. Needs Surge XT and LSP on the PC (`rusty --probe-live-clap`, then two plug-ins on one track). |
| Audio output | Not heard |

## 4. Known issues and limitations

- Any edit that rebuilds the graph still restarts every plug-in worker (a request from the other thread: reuse unchanged runtimes and expose a stable runtime identity; planned for the next stage).
- Each insert is its own worker process with 512 frames of delay, so a long chain adds latency (compensated).
- The Plug-ins menu offers instruments only for MIDI tracks, so plug-in effects after an instrument cannot be added yet.
- Everything else in brief 3 is open.

## Addendum: stable plug-in identity

`ClapLiveInsert::runtime_key(track_id, index)` (daw-core) is a fixed FNV-1a hash of the track, the insert's place in its chain, the bundle and the class. Settings and saved state are not part of it. A graph rebuild can use it to keep a running worker instead of respawning it. The engine-side carry-over at graph adoption belongs to the live-state work in the other thread; this stage only provides the key.

## 5. What remains

- P1: reuse workers across edits with a stable runtime identity.
- P1: shared-memory IPC and a smaller `LIVE_DELAY`; export through plug-ins.
- P2: editor windows, parameters, automation, transport.

## 6. Git state

- Branch `claude/project-thread-85wwbu-03a-plugin-inserts`, from main after PR 26.
