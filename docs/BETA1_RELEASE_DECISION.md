# Rusty Beta 1 release decision

**NO-GO · updated 29 November 2026 (owner checks open)**

On branch `claude/project-thread-3mmu64` (draft PR #4, release build `08aac89ab2b7`), no gate is marked FAIL any more. Gates 1 and 8 are still not fully tested. Beta 1 stays NO-GO until the owner completes these checks:

1. Hear beat 1 immediately on Play, on the AIR 192|6 (gate 2).
2. Hear playback resume at the new position after clicking the ruler or a lane (gate 2).
3. Check recorded takes on headphones, and check acoustic alignment (gate 3).
4. Do the owner smoke test, and measure XRUNs and deadlines on the real backend (gate 8).
5. ~~Confirm the rights to all contributed code (gate 9).~~ Owner confirmed on 29 November 2026 ([record](CONTRIBUTOR_RIGHTS.md)).

[QA report for 29 November](agent-reports/2026-11-29-beta1-qa.md). The 21 November baseline below was verified on `028e2b1a8cd530af99fcc5e0910a930b075e1167`.

## Mandatory roadmap gates

| # | Criterion | Status | Evidence |
|---|---|---|---|
| 1 | Create, open, save and reopen projects with safe asset and plug-in recovery | **NOT TESTED in full** | Started a new song with three MIDI tracks, imported stereo WAV through Library and saved through the native dialog. Legacy and new formats passed preflight. Native state, clip and Session data survived cold reopen. Missing WAV preflight returned a specific error. Full autosave recovery was not repeated on this revision. |
| 2 | Audible MIDI/WAV transport, mixer routing, metronome and stable playhead | **FIXED IN SOURCE, owner check open** | Root cause of the ~2 s start: every Play opened a new output stream, and a fresh PulseAudio stream is not pulled by the server for ~1.95 s (reproduced on native PulseAudio and ALSA-pulse, 44.1/48 kHz, 64/128/512 frames). Play now reuses the open stream and swaps in the compiled graph without allocation; a silent stream opens at startup. `--probe-transport` warm Play: 20/20 runs advanced in 8–15 ms on every rate/buffer combination (virtual null sink); the 29 November release build measured 2.3–12.5 ms worst case, and repeated seeks 2.3–12.4 ms. Owner must confirm beat 1 is heard immediately on the AIR 192\|6. [Report](agent-reports/2026-11-29-warm-stream-playback-start.md) |
| 3 | Physical take of at least ten seconds, monitoring, waveform, save/reopen, export and alignment | **PARTIAL** | The AIR 192\|6 native test captured an 11.27-second take with zero drops, showed capture progress, and passed save, reopen, digital playback and export. The owner confirmed pre-REC metering and saved a 13.84-second mono take. Headphone clarity and acoustic reference-transient alignment remain open. [Mic workflow report](agent-reports/2026-11-22-mic-workflow.md) |
| 4 | Non-destructive audio/MIDI editing, undo/redo, snapping and shortcuts | **PASS** | Native Shift-click split across MIDI and WAV at 127 BPM in 6/8, with saved counts 8 → 10 → 8 → 10. Widget tests covered drag capture, source offsets and note/velocity edits. Audible continuity awaits listening. |
| 5 | Live CLAP/VST3 effects and external instrument, state and bounded failure | **PASS for tested combinations** | Four named combinations passed paced probes at both rates. Two Surge instruments and the Surge VST3 effect survived cold reopen with identical state. Both formats preserved dry PCM and reaped faulted workers. Arrangement export requires bypass or printed audio. The installed LSP VST3 bundle still fails class inspection. |
| 6 | Compact Devices and Library, persisted native EQs/reverbs | **PASS** | Native 980×640 Devices saved EQ8 gain, reordered the chain, bypassed EQ3 and kept both reverbs. Native SoundFont mouse and computer-key audition produced PCM on the private sink. |
| 7 | Persistent independent Session slots and atomic quantized launches | **PASS** | Four slots switched to scene 2 on the Quarter grid. Saved Arrangement and Session counts stayed independent. Tests cover queue saturation, rejection, cancellation, loop phase and Session clipboard behavior. |
| 8 | Quality gate, 10+ minute synthetic playback/recording, realtime guard and owner smoke | **NOT TESTED in full** | 154 workspace tests, eight realtime allocation checks, format, strict Clippy, release build and Git checks passed. Virtual capture recorded 615.816 seconds with zero dropped frames, survived a cold reopen, and exported to a 616.320-second WAV. Owner smoke and backend XRUN/deadline measurement remain open. |
| 9 | Reproducible launcher, matched worker, legal notices, checksums, sample project and help | **NOTICES DONE, rights confirmed** | Both executable checksums passed, and the isolated launcher, sample project and tutorial Skip worked. Complete notices now ship: `THIRD_PARTY_LICENSES.txt` lists all 283 crates in the shipped binaries with their published licence texts, plus the embedded fonts. It is generated from `Cargo.lock`, checked in CI and by the installer, and installed under `SHA256SUMS` ([report](agent-reports/2026-11-29-third-party-notices.md)). The owner confirmed contributor rights on 29 November 2026 ([record](CONTRIBUTOR_RIGHTS.md)). |

The [integration report](agent-reports/2026-11-21-beta-integration-followup-report.md) gives exact commands, measurements, screenshots and merge history. The [follow-up handoff](beta-plan/10-AGENT-DISPATCH.md) lists remaining checks and defect reproductions.
