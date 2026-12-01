# Rustie Agent Report: 2026-12-01 / Maturity 3 stage 03c export through plug-ins

> **Status:** Implemented and headless-render verified for named fixtures; required commit blocked by read-only shared Git metadata. Broad compatibility and heard-audio parity remain unverified.
> **Workspace:** `/home/johnny/Projects/Rustie-resume-03c`
> **Agent and date:** Codex, 1 December 2026 (Europe/Lisbon)

## 1. What I implemented

| Area | Exact files | Change | Status |
| --- | --- | --- | --- |
| Offline bridge | `crates/daw-engine/src/live_plugin.rs`, `crates/daw-ui/src/studio_live_plugins.rs` | Added an offline-only mode that waits for each fresh isolated worker block with a five-second deadline. Realtime instances retain their lock-free bounded reads and aligned dry fallback. Offline state decode/identity errors are fatal instead of silently loading defaults. | Working in synthetic and real headless tests |
| Playback-graph export | `crates/daw-ui/src/studio.rs`, `crates/daw-ui/src/studio_export.rs` | Arrangement export captures current running opaque state, compiles fresh CLAP/VST3 instrument/effect workers into the same track/group/sidechain graph as playback, preserves the playback worker maps, and fails if any enabled insert cannot load. | Working in tests; GUI click-through not performed |
| Latency and tails | `crates/daw-ui/src/studio_export.rs`, `crates/daw-plugin-host/src/clap_stream.rs` | Sums every enabled insert's 512-frame bridge plus reported latency along a track and its group, retains graph PDC for parallel/key paths, discards the longest latency path from the WAV head, and extends the file by the longest summed finite tail. Added CLAP `clap.tail` reporting. Infinite tails and missed blocks fail and remove the partial WAV. | Working in synthetic tests and Surge VST3 tail test |
| Worker lookup for fixtures | `crates/daw-ui/src/main.rs` | Added a validated `RUSTY_PLUGIN_WORKER` developer/test override; installed and normal developer sibling lookup is unchanged. | Working |
| Toolchain gate repair | `crates/daw-engine/src/native/mda_piano.rs` | Replaced `chunks_exact(2)` with the Rust 1.100 Clippy-preferred `as_chunks::<2>()`; remainder behavior is unchanged. | Working; unrelated mechanical gate fix |
| Documentation | `AGENTS.md`, `README.md`, `CHANGELOG.md`, `docs/AUDIO_ENGINE.md`, `docs/FEATURE_MATRIX.md`, `docs/KNOWN_LIMITATIONS.md` | Recorded stage 03c behavior, evidence, compatibility boundary and later-stage sequence. | Updated |

No plug-in parameter controls/automation, editor windows, host transport extensions or deep-clean profiling were started.

## 2. Current state and real screenshots

This stage has no UI presentation change, so no screenshot was created. Observable evidence is rendered PCM and worker telemetry:

- Installed `/usr/lib/clap/lsp-plugins.clap`, class `in.lsp-plug.limiter_stereo`: fresh offline bridge and full enabled-insert Arrangement export both passed with zero fallback.
- Official Surge XT 1.3.4 `pluginsonly` archive: downloaded only to `/tmp`, matched the release MD5 `0180f06ec7a8445b1c749471e29c702b`, and supplied CLAP class `org.surge-synth-team.surge-xt` plus VST3 class `ABCDEF019182FAEB566D624153675854`.
- Surge XT CLAP and VST3 instrument instances produced nonzero finite PCM with zero fallback. The full VST3 Arrangement export reported and wrote a 96,000-frame tail at 48 kHz (two seconds).
- The temporary official fixture was not installed into system or user plug-in paths and is not part of the repository.

These are headless render checks. No speaker/headphone output was heard, no perceptual comparison was made, and “audio parity” is not claimed.

## 3. Verification

| Check | Exact command or procedure | Observed result |
| --- | --- | --- |
| Rust format | `cargo fmt --all -- --check` | Passed |
| Strict Clippy | `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed on Rust 1.100 after the mechanical MDA decoder lint fix |
| Workspace tests | `cargo test --workspace --locked` | 502 passed, 0 failed, 10 ignored |
| Release realtime allocation guard | `cargo test -p daw-engine --release --locked --test rt_no_alloc` | 26 passed, 0 failed |
| Notices | `python3 scripts/generate-third-party-notices.py --check` | Passed |
| Whitespace | `git diff --check` | Passed |
| Focused synthetic export | `cargo test -p daw-ui --locked export_tests -- --nocapture`; `cargo test -p daw-engine --locked offline_wait_tests -- --nocapture` | 6 export tests and 1 offline-wait test passed at the time of the focused run; later workspace run included all non-opt-in additions |
| Real LSP worker | `RUSTY_PLUGIN_WORKER="$PWD/target/debug/daw-plugin-host" cargo test -p daw-ui --locked real_lsp_clap_limiter_processes_non_realtime_without_fallback -- --ignored --nocapture` | 1 passed; zero fallback |
| Real LSP full export | same worker override, test `real_lsp_enabled_insert_exports_through_arrangement_graph` | 1 passed; nonzero exported PCM |
| Official Surge CLAP | disposable `HOME`, explicit Cargo/Rustup homes, worker override and fixture env; test `real_surge_xt_clap_instrument_processes_non_realtime_without_fallback` | 1 passed; zero fallback, nonzero PCM |
| Official Surge VST3 | same isolation, test `real_surge_xt_vst3_instrument_processes_non_realtime_without_fallback` | 1 passed; zero fallback, nonzero PCM |
| Official Surge VST3 full export | same isolation, test `real_surge_vst3_instrument_export_includes_reported_tail` | 1 passed; nonzero PCM and exactly 96,000 reported tail frames at 48 kHz |
| App launch/UI | Not run; no UI behavior/layout changed | Not tested |
| Physical audio | No sound device used | Not tested |

During development, the first real LSP invocation correctly failed because a Cargo test executable has no sibling worker; the explicit validated worker override was then added and the test passed. The first Surge tail assertion expected the earlier 44.1 kHz inspection value (88,200); the 48 kHz test correctly reported 96,000, the assertion was corrected to be rate-appropriate, and the rerun passed.

## 4. Known issues and limitations

- Compatibility is established only for the named LSP CLAP and Surge XT 1.3.4 CLAP/VST3 classes. It is not a universal CLAP/VST3 claim.
- CLAP/VST3 tail length is sampled at activation. A plug-in that changes its tail later without another activation is not observed yet.
- Infinite tails are deliberately refused because this stage has no user-selected maximum tail duration.
- Each offline worker block has a five-second deadline. A miss fails the complete export; there is no partial/dry success mode.
- Export captures active workers' state before compiling fresh instances. If capture fails, export stops and keeps the previous project state rather than claiming the fresh instance is current. With no running driver, the project’s stored state is used.
- Playback and export use the same Rusty graph semantics, but fresh third-party instances may be nondeterministic. No bit-identical or perceptual parity claim is made for plug-in projects.
- One-level groups are supported because nested groups are not a project feature. Parameter automation, editor windows and tempo/transport host extensions remain absent.
- The GUI export gesture/status flow was not manually clicked, and no physical output was heard.

## 5. What remains: next priorities

- **Next gate (preserve original order):** plug-in parameter discovery/control and automation, with state/identity and sample-timing tests. Do not start it as part of stage 03c.
- **Then:** native editor windows and remaining host extensions.
- **Last:** isolated deep-clean profiling with before/after measurements.
- Broaden offline compatibility only with named reproducible plug-ins, including failure, latency and tail evidence; never infer support from scan success.

## 6. Git state and deliverables

- Branch: `resume/03c-export`, isolated from `main` and the installed Rusty worktree.
- The remote live-state branch `origin/claude/project-thread-7mrvtd-05-live-state` was inspected with `git log`/`git diff` only. It overlaps graph/effect state-transfer files, so no commit, merge, checkout or code import from it was performed.
- Committed: no. The authorized commit attempt failed before staging with `Unable to create '/home/johnny/Projects/Rustie/.git/worktrees/Rustie-resume-03c/index.lock': Read-only file system`. This environment can write the source worktree but not its shared Git metadata. Pushed: no. Merged: no. Installed app changed: no.
- Source/docs changed: `AGENTS.md`, `CHANGELOG.md`, `README.md`, `crates/daw-engine/src/live_plugin.rs`, `crates/daw-engine/src/native/mda_piano.rs`, `crates/daw-plugin-host/src/clap_stream.rs`, `crates/daw-ui/src/main.rs`, `crates/daw-ui/src/studio.rs`, `crates/daw-ui/src/studio_export.rs`, `crates/daw-ui/src/studio_live_plugins.rs`, `docs/AUDIO_ENGINE.md`, `docs/FEATURE_MATRIX.md`, `docs/KNOWN_LIMITATIONS.md`, and this report.
- Repository artifacts: none beyond source/docs. No WAV, plug-in binary, downloaded archive or screenshot is committed.
- Privacy/secret review: searched the authored diff for credential/token/private-key patterns and inspected paths; only public plug-in class IDs, official fixture checksum and generic local workspace paths are documented.
- Commit handoff once metadata is writable: stage the exact paths listed above and commit with message `Export arrangements through fresh plugin instances`. Do not push, merge, install or include unrelated files.

## 7. Next-agent handoff

Read this report, `docs/AUDIO_ENGINE.md` (Offline export), the stage 03a report, and `docs/KNOWN_LIMITATIONS.md` before touching plug-in code. Preserve `PluginGraphMode::Offline` as a fresh-instance path and never enable `LivePluginEffect::enable_offline_wait` in a playback graph. A timeout/fallback must remain a failed export, not a silently dry file.

The live-state remote branch modifies graph/effect state transfer and overlaps future work; compare it read-only and integrate only under a separately authorized stage. Stage 03c is complete here. Continue in the requested sequence: parameters/automation, then editor windows, then deep-clean profiling. Update `AGENTS.md`, feature/limitation docs and a new agent report with every later milestone.

## 8. ChatGPT continuation — 1 December, 16:09 UTC
The previously blocked commit was recovered locally as 745a4bc9910f9e8399e7aec1335b14d7f2d7851c. This supersedes the earlier uncommitted status. No tests were rerun by the recovery agent; the results above are the original Codex evidence. Main observed at 27a8354; reconcile newer live-state and factory-library changes before merge. PR 39 has passing returned checks but merge state DIRTY; PR 41 has passing returned checks and merge state CLEAN. Existing remote effects and step-sequencer branches have commits 98444df and c9e2766; review rather than duplicate. Preserve original briefs and do not claim physical audio parity. Claude should review this branch, resolve integration conflicts, rerun gates and open/merge its PR only after validation.

## 9. Claude review and integration — 1 December, 22:30 UTC

- Rebased the two commits above onto `main` at f6a69d6 (marathon merged) as branch `claude/project-thread-85wwbu-03c-export-through-plugins`. Conflicts resolved in `crates/daw-ui/src/studio.rs` (marathon 05 live effect parameters plus the session lane, combined with `PluginGraphMode`; native effect knobs stay shared only in realtime graphs), `README.md` and `docs/FEATURE_MATRIX.md`.
- Added `real_lsp_export_matches_paced_playback_capture` (opt-in, like the other real-plug-in tests): a 0.5 s 220 Hz stereo sine through the installed LSP Limiter Stereo CLAP, exported through fresh offline instances and compared with a paced realtime playback capture after removing playback's 512-frame plug-in latency. Result on this PC: non-silent (peak 0.90) and bit-identical (max difference 0).
- Gates rerun on the rebased branch: `cargo fmt --all -- --check` passed; `cargo clippy --workspace --all-targets --locked -- -D warnings` passed; `cargo test --workspace --locked` 593 passed, 0 failed, 12 ignored (opt-in real-plug-in tests); `cargo test -p daw-engine --release --locked --test rt_no_alloc` 31 passed; notices check passed; `git diff --check` passed. With `RUSTY_PLUGIN_WORKER` set, the three real LSP tests passed.
- No new audio-thread path was added in this review: the offline wait mode is only enabled on export graphs, so no new `rt_no_alloc` case was needed beyond the existing ones.
- Not rerun here: the Surge XT CLAP/VST3 tests. Surge XT is not installed on this PC, and I did not download it without the owner confirming in their own words. Their evidence above is from the earlier Codex run.
