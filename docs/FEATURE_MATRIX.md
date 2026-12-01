# Feature matrix — development snapshot, 23 November 2026

The 21 November baseline and 22 November follow-ups have different verification scopes. See [current status](PROJECT_STATUS.md) and [verification](VERIFICATION.md). Later dated notes below are historical.

Legend: Implemented = functional in source and compiled; Partial = usable but with a defined limit; Discovery only = listed but not loadable; Planned = not implemented.

| Feature | Status | Evidence / constraints |
|---|---|---|
| Rust native launch / ALSA/Pulse/JACK backend selector | Implemented | `studio.rs`, `daw-engine`, backend health depends on machine |
| Live edits during Arrangement playback | Implemented / listening pending | `replace_graph_live`: whole-graph swap with a 256-frame crossfade, transport and loop kept, MIDI rescheduled from the swap point. Engine tests and a PulseAudio null-sink app test; not yet heard on hardware. Not incremental yet (all nodes rebuilt). |
| Tracks as engine nodes (Arrangement audio) | Implemented | `Source::ClipLane`: one node per audio track, effects once per track. 128 tracks, 4,096 Arrangement clips, 512 graph nodes. Session clips keep per-clip nodes (48). |
| Block rendering | Implemented | `AudioGraph::render_block`: node-major blocks of up to 128 frames, split at command frames and the loop end; per-frame fallback during ramps and crossfades. Multi-core since stage 4. |
| Multi-core rendering | Implemented / listening pending | `parallel::RenderPool`: real-time workers render the independent nodes of each graph level; bit-identical to single-core; off when workers cannot get real-time priority. Not yet run on real hardware. |
| Audio stream health (xruns, panic guard, device loss, buffer size) | Implemented / hardware check pending | XRUN counter in the status bar, RESTART AUDIO after a caught engine panic, clean stop and auto-detected return when the output device is unplugged, buffer 32..2048 frames in Audio / MIDI devices. Unit, panic and allocation tests; not yet tried on the AIR 192|6. |
| Imported-file rate conversion | Implemented | rubato FFT resampler, −134.7 dB THD+N at 1 kHz 44.1 → 48 kHz (linear was −62.4 dB); previous-rate media kept for fast switching back. |
| Loading window | Implemented / Wayland pending | 420 x 140 undecorated window driven by real startup stages (fonts, audio buffers, library, plug-in folders, project decode, SoundFonts) on worker threads, with per-stage timeouts and RETRY / CONTINUE. Opens the main window by viewport commands in the same process. Verified under Xvfb/X11; resize and decorations under Wayland await owner check. |
| Global transport, BPM, project save/open | Implemented | `studio_views.rs`, `studio.rs` |
| Project file versions, migrations, background save, rotating autosaves | Implemented / owner check pending | `schema_version` with a migration chain and fixtures (`daw-core/src/migrate.rs`, `tests/project_fixtures.rs`); newer files open read-only and are never overwritten. Save and autosave serialize a shared snapshot on a background thread (UI blocked ~0.4 ms on an 80-track test project). Last 5 autosaves listed in File → Recover. |
| Undo/redo history | Implemented / owner check pending | `studio_history.rs`: Arc-shared track snapshots, checked only after input or every 250 ms, bounded by 256 MB instead of 64 steps; 64 note-move steps use ~1 MB instead of ~92 MB. Undo still rebuilds the audio graph. |
| Hover-help readout | Implemented | LCD box in the top bar, left of the output scope, describing whatever the pointer is over (short uppercase title and plain sentence; knobs show their live value). Reads `.help(TITLE, body)`, any plain `.on_hover_text` tooltip (titled by panel) and, failing that, a button's own label. Floating tooltips are hidden while the readout shows the whole text; View menu or right-click picks Readout / Tooltips / Both (`~/.config/rustie/hover-help`). Shrinks with the window and hides below 168 px; layout tested at 1280 px. |
| Arrangement scroll, timeline seek, zoom, clip move, selected-clip trim/split/copy and undo | Verified in current GUI for seek, split, undo and redo | Native pointer and keyboard input at 127 BPM and 6/8 verified the split and saved clip counts. Audible continuity during edits awaits owner acceptance. |
| Arrangement multi-clip editing and history | Implemented / playback review pending | Shift-click to select clips across tracks. Move, copy/paste, duplicate, split and delete a selection. Undo/redo restores its clips. Trim works on individual edges. |
| Track mute, solo, gain, pan, delete via context menu | Implemented | `studio_views.rs`, graph controller |
| Arrangement loop bracket | Implemented / listening pending | Engine wraps the project clock on the exact end frame; notes and automation are rescheduled per pass on an unwrapped clock (`arrangement_schedule.rs`). Disabled while recording. Render and UI tests only; the wrap has no crossfade, so a click at the seam is possible on sustained audio. |
| Track volume and pan automation | Implemented / listening pending | Breakpoint lanes under each track, one engine ramp per segment, chase on play, seek and every loop start. Arrangement only; Session ignores automation. |
| Built-in COMP compressor | Implemented / listening pending | Stereo-linked feed-forward peak compressor with soft knee, gain-reduction needle fed by per-node engine telemetry. |
| COMP sidechain | Implemented / listening pending | KEY selector on COMP (any audio, MIDI or group track), key HPF (off/30-500 Hz), key gain, LISTEN and a key LED. Key is the source track's post-effects, pre-fader signal (a muted ghost kick still ducks). Graph key routes order the render and reject loops; a missing or looping source falls back to the self key. Same graph in offline export. Detector design credited to `dasp_envelope` (MIT/Apache). |
| Library categories and text search | Implemented | `studio_browser.rs` |
| Sample folder chooser, bounded indexing, audio import | Implemented | Up to 2,400 indexed audio files / 180 visited directories per refresh; runtime folders not persisted |
| Native CLAP / VST2 / VST3 discovery and offline rendering | Partial | Isolated CLAP, VST2 and VST3 clip rendering and bounded discovery. The browser exposes role and inspection errors. The LSP VST3 bundle fails metadata validation. |
| LV2 discovery | Discovery only | Indexed but no DSP host |
| Built-in 16-voice sine instrument | Implemented | Default for legacy and unassigned MIDI tracks. |
| Built-in SoundFont instrument | Implemented / bank-dependent | Local GM bank and per-track preset, mouse and computer-key audition, audio-thread swap regression and legacy fallback. No bank is distributed with the app. |
| 16-channel SoundFont engine (sf-16) | Engine foundation / dedicated UI incomplete | Per-channel program, controllers, tuning, sustain, pitch bend and mute/solo; allocation-guarded render path. No production bank is bundled. |
| LNF-1 native piano device | Partial / experimental | Original 32-voice engine, 20 persisted per-track parameters and atomic live updates. No sample parity, general host automation/undo, telemetry or manual GUI/audio acceptance. |
| DRUM RACK native device | Implemented / listening pending | 16 pads (notes 36-51), factory kits or Library samples, Hermite-interpolated tune, decay, gain, pan, choke groups, mute, 4 voices per pad with 3 ms steal fades, pitch bend ±2 st, CC 7/10/11. Knob edits are lock-free; sample swaps rebuild. DEVICE tab in the bottom editor; pad names label the piano roll. Saved, undoable, exported. Render and allocation tests only; no speaker check. |
| SAMPLER native device | Implemented / listening pending | One sample across the keyboard: root, tune/fine, start/end, sustain loop with seam crossfade, ADSR, resonant low-pass (TPT SVF), velocity, 16 voices or mono legato with glide, sustain pedal. Draggable S/E/L markers. Library right-click Open in Sampler, or drop a sample on the panel. Render and allocation tests only. |
| Groove and swing | Implemented / listening pending | Project SWING knob (50% straight .. 75%, 66% triplet) on a 1/16 or 1/8 grid in the top bar's second row, plus a per-clip GROOVE override in the piano roll: Straight, Swing 8, Swing 16, Shuffle, Push, Lazy, Humanize (seeded). Non-destructive: Arrangement schedule, Session voices (precomputed off the audio thread) and WAV export share one `daw_core::groove` path; ghost markers show played positions; COMMIT GROOVE writes it into the notes (undoable). Render, schedule and allocation tests only; no speaker check. |
| Piano root/mode across 12 scales, key highlighting and fold | Implemented | `studio_piano.rs`, `daw-core/src/scales.rs` |
| MIDI note creation, move, resize, delete, duplicate, velocity | Partial / GUI test pending | Integrated `studio_piano.rs` and `studio_history.rs` have bounded document undo/redo and velocity-lane manipulation; code tests passed, manual gesture proof absent |
| Velocity editor (VELOCITY lane) | Implemented / owner feel test pending | Resizable lane under the piano roll that shares one selector with the CC lanes. Drag stems (chords spread apart), paint across stems with DRAW, Shift-drag for a ramp, Alt-drag a note in the grid; selection by Ctrl/Shift-click, rubber band and Ctrl+A. Tools act on the selection, or the whole clip when nothing is selected: SET, ±10%, RANDOM range (seeded), RAMP, COMPRESS/EXPAND. One gesture is one undo step. `studio_midi_lanes.rs`; math and hit-test unit tests. |
| Controller lanes: pitch bend, mod wheel, CC, aftertouch | Implemented / listening pending | Per-clip lanes (`daw-core/src/controllers.rs`) for PITCH BEND, MOD CC1, EXPR CC11, SUSTAIN CC64, AFTERTOUCH (channel pressure) and any CC 0-127. Draw, point edit, line and delete. Per-track bend range (RPN 0, default ±2). Played by the Arrangement schedule (chased on seek, not swung), Session clips and WAV export. Controllers reset at the clip end and on Stop. SAMPLER and SoundFont respond to bend and mod (the sampler adds vibrato); DRUM RACK to bend. Live plug-ins get CC, bend and pressure. LNF-1 ignores bend. Hardware recording captures bend, mod, sustain, pressure and CC. Render, schedule and no-allocation tests. |
| Standard MIDI file import/export | Implemented | `midly` 0.5.3 (Unlicense). Import through File menu, drag and drop, or the Library's midi files group. Type 0/1 files are split per track and channel, with tempo, meter, program (GM preset when a SoundFont is installed; channel 10 goes to DRUM RACK) and controller lanes. Export writes the selected clip or all MIDI tracks as Type 1 at 960 PPQ. Round-trip and malformed-input tests. |
| Snap granularity 1/4..1/32, note length, in-key restriction | Implemented | `studio_piano.rs` |
| Audio Session loop source | Implemented | `graph.rs::Source::LoopedSamples`; RAM-based |
| MIDI Session rolling loop events | Implemented | `daw-engine/src/session.rs` schedules note events and loop phase on the render clock. |
| Clip launch / scene launch / stop track / stop all | Implemented | Quarter, sixteenth and bar grids. Track stop, Stop all and cancellation use the bounded scene path. Transport Stop is immediate. |
| Create MIDI/add audio into next Session slot | Implemented | `studio_session.rs` |
| Session slots independent of arrangement clips | Implemented | Sparse cells belong to ordered, persisted scene IDs. Legacy migration copies old row content and preserves Arrangement clip IDs and offsets. |
| Live quantized launch and gapless hot swap | Render-verified | Atomic queue admission, replacement, cancellation, engine-owned loops and 128-frame gain ramps. Physical transition quality and external instruments under Session load still need testing. |
| Realtime CLAP / VST3 audio-effect inserts | Partial | LSP Limiter Stereo CLAP and Surge XT Effects VST3 passed paced 400-block tests at 44.1 and 48 kHz with zero fallback on baseline runs. CLAP worker kill/hang used dry fallback and cleaned up. Arrangement export requires bypass or printed audio for live inserts. |
| Realtime CLAP / VST3 MIDI instruments | Partial | Surge XT CLAP and VST3 passed paced 550-block tests at both rates with zero misses. Native state is bound to its worker class on explicit Save. Supported plug-in MIDI input includes channel, sustain and pitch bend. Hardware MIDI remains to be tested. |
| Native metronome | Implemented / live audition pending | Sample-aligned tone clicks, accented beat one, top-transport toggle, persisted on/off and independent volume control with ramped live updates; BPM/time-signature-linked bar grid; engine source+tests passed. |
| Four native insert effects | Implemented | Current native GUI saved EQ3, EQ8 and two reverbs on the same track with a reordered chain and bypassed EQ3. Changes use actual DSP; audition awaits physical playback. |
| CHANNEL tab, Library-driven devices, Plug-ins menu | Implemented (2026-11-30, maturity 6) | Bottom CHANNEL tab shows only what is on the selected track in signal order (input or instrument, effects, plug-in insert). Devices are added from the Library on the right by click or drag; CLAP/VST3 plug-ins insert directly (class picker only when several classes fit). Top-bar Plug-ins menu: rescan, insert, offline render window, folders/scan report. Audio / MIDI devices in the View menu; F3 still opens Devices. |
| Input recording / WAV takes / always-on monitoring | Owner listening pending | Per-track input drop-down on the track (Arrangement, Mixer, Session, empty-track panel): PulseAudio device and Mono 1, Mono 2 or Stereo 1–2. An armed audio track is always heard through its own channel, stopped or playing, with no setting; several audio tracks can be armed at once. Arming is a 128-frame gain ramp, never a restart. Input meter, capture-driven REC timer and waveform. Finalized mono WAVs play centered at neutral pan. |
| Arrangement WAV mixdown | Partial | Native instruments, imported audio and built-in FX render. The export refuses projects with an enabled live CLAP/VST3 insert. It covers Arrangement clips and built-in effects. |
| Hardware MIDI input, editable MIDI take recording and audition | Partial | `midir` ALSA port tested, selected-track audition while transport stopped, note-to-clip capture and undo; real keyboard and human listening unverified. |
| Live plug-in sustain, pitch bend, CC and aftertouch | Partial | CC64 and pitch bend use the instrument input dialect or VST3 controller mapping when available; other CCs and channel pressure are forwarded too. MIDI takes store notes and controller lanes. CLAP plug-ins that take only the note dialect get no CC or bend. |
| Warp, .als projects | Planned | Not implemented |
| GPU backdrop blur / liquid shaders | Planned | UI is faux glass only |
| High-quality resampler and streamed audio | Planned | Audio decoded into RAM |

| Right-click track management (both views) | Implemented | Create MIDI/empty audio; add media to existing audio track; rename; group via actual return bus; move/ungroup/remove with confirmation. Nested groups and multi-selection not supported |
| Dedicated lower mixer panel | Implemented | Visible when switching to Session, manual Mixer tab/button; actual track/group VOL/PAN/M/S and master peak; no fake per-track telemetry |
| Timeline/piano drag-drift mitigation | Implemented (awaiting UX retest) | Disable egui content drag-to-pan; wheel and scrollbar kept; simulated headless regression passed |
| Arrangement release-click seek | Implemented working state; final acceptance incomplete | Ruler, empty lane and clip-body clicks target the tempo map; live seeks queue on the existing stream. Agent stopped before desktop/audio acceptance. |
| Output sink clock negotiation | Partial; startup failures remain | Baseline probes intermittently failed to advance within one second; physical output delay and XRUNs await measurement. |

| Stable Library width and explicit resize | Implemented, manual retest pending | Video revealed panel width growth shifting center workspace; explicit browser width and 120-frame stability test; ‹/› resizing instead of mouse edge dragging |
| Context menu on Arrangement lanes/clips and Session slots | Implemented, manual retest pending | Whole track lane and clip responses get track-specific menu; synthetic secondary-click test passed |
| Upright mixer strips and real master meter | Implemented, manual visual retest pending | Distinct vertical track faders, pan, M/S, group bus styling; real master peak only; no fake per-track meters |

## 2026-11-19 verified engineering pass
- `cargo test --workspace --quiet`: **74 passing tests**, none failed (18 core, 29 engine, 3 real-time integration, 1 plugin-host, 22 UI).
- `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `git diff --check`, `cargo build --release -p daw-ui -p daw-plugin-host`: passed.
- Actual CLAP worker scanned LSP classes/Surge XT and rendered two synthetic files: Surge MIDI 2.0s/48kHz, peak 0.333; LSP limiter effect 1.5s/48kHz, peak 0.275. Both verified by ffprobe as stereo float WAV.
- `daw-ui --probe-recording`: actual physical AIR source @44100Hz, 15038 captured stereo frames with 0 dropped queue frames; tested storage, not microphone signal fidelity or monitoring audibility.
- New GUI build ran 6 seconds with no stderr until intentional `timeout` exit 124; no actual pointer screenshot or physical audio/mic inspection.
- See 19 November report (referenced in the original handoff; file unavailable in the supplied checkout).


**Further input-clock root-cause correction:** CPAL's default PulseAudio capture buffering was reporting ~1010 ms input latency and captured ~1s of audio during a nominal 350ms test. Changed PulseAudio input requests to a 512-frame fixed buffer and added a stream-ready plus capture-timestamp gate, keeping stale pre-roll out of WAV takes. Verified three additional 350ms tests on the real AIR 192|6 input: **339, 342, 342 ms recorded**, opening **5-6 ms**, **0 dropped queue frames**; no temp audio retained. This measures file/callback alignment only, not real analogue input-to-speaker round-trip latency.

## Validation log
- `cargo fmt --all` applied.
- `cargo test --workspace` passed.
- `cargo clippy --workspace --all-targets -- -D warnings` passed.
- `cargo build --release -p daw-ui` passed, so the launcher uses an updated binary.
- These checks do **not** prove correct speaker routing, visual polish at every DPI, reliable live gig performance, or plugin compatibility.

Additional verification (23:00 UTC pass): 40 workspace tests passed, strict Clippy and release build passed. New egui simulated pointer drag tests cover editor-height persistence; physical mouse and audio not tested. See `docs/DAW_READINESS_AUDIT_2026-11-17.md`.

Round 2 verification: `cargo test --workspace` 43 passed; strict Clippy, format, release build and `git diff --check` passed. Temp grouped review JSON (5 tracks) preflighted and the GUI process survived 6 seconds. Physical mouse sound/group listening remains unverified. See `docs/agent-reports/2026-11-17-ux-round2-track-management-report.md`.

## Relevant source files
- New: `crates/daw-ui/src/studio_browser.rs`, `studio_piano.rs`, `studio_session.rs`
- Modified: `crates/daw-ui/src/studio.rs`, `studio_views.rs`, `crates/daw-engine/src/graph.rs`
