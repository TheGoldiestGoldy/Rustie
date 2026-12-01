# Marathon 05: live parameters and state-preserving swaps (2026-12-01)

Branch `claude/project-thread-7mrvtd-05-live-state`.

## What changed

**Part A: knobs without recompiles.**
- `daw_core::BuiltinEffect::uid` (serde default, skipped when 0). `Project::ensure_effect_uids` gives missing or duplicate ids fresh ones. It runs on every load path and before each compile. No schema bump: the field is additive. The v2 fixture was regenerated with fixed uids.
- `daw_core::params`: `ParamId { track, device, index }`, the fixed `EffectParam` layout, `effect_params(kind)` and `track_params(track)`. The list covers mixer, instrument values (generic names) and each effect by uid.
- `daw_engine::params`: `EffectParams` (atomics plus generation) and the `Linear`/`Geometric` glides.
- `effects.rs`: every native unit holds its bank and retargets in `begin_block` when the generation moves. EQ3 gains, COMP makeup and key gain glide in equal dB steps per sample over 20 ms. EQ8 glides over 40 ms with coefficients every 32 frames. Reverb mix glides per sample, and decay and damp reshape the combs every 32 frames. Attack, release, key HPF and LISTEN apply at once. `copy_state_from` copies state by uid without allocating.
- UI (`studio_live_params.rs`): one bank per `(track, uid)` shared with all racks; private banks for export. The FX card and Undo send knob-only changes to the banks. Structural edits rebuild as before.

**Part B: state-preserving swaps.** `NodeSpec::state_key` is derived by the engine for clip lanes, monitors, tones and the sine synth. The UI sets it for native devices; SoundFont sources and Session voices are never inherited. The design and fade rendering are in `docs/AUDIO_ENGINE.md`.

## Deviations
- State moves at the **start** of the fade, not at its end: sources are swapped into the new graph, and effect and delay state is copied. The old graph plays the moved sources' frames from the new graph, which renders first (the order today). This also gives granular inheritance (5) with tails continuous through the fade. Moving state at the end would leave the fresh new-graph render audibly different by fade end.
- The crossfade formula is now `old + (new - old)·(1 - t)`, so signals that are equal in both graphs pass bit-exactly.

## Tests added
- daw-core `params`: 4 tests.
- effects: 5 tests (live within one block, under 1 dB per sample on sweeps, EQ8 glide equals rebuild, bit-identical when unchanged, tail copy).
- params: 2 tests.
- UI `live_param_tests`: 4 tests (no compile in a 120-step drag; structural edits rebuild; knob Undo/Redo restores the value and the bank without a compile; bank sharing and pruning).
- `rt_no_alloc`: every knob of 4 units swept during render.
- `tests/live_state.rs`: tests a-e. Test (f) is the existing export-identity test, which still passes.

## Numbers
- Compiles during a 2 s knob drag: before, 1 (on release, which also restarted every tail and voice); after, 0.
- UI-thread time per knob event (release, demo project): before, 6.3 µs to compile plus a full swap; after, 0.35 µs.
- Workspace after merging main: 503 passed, 0 failed, 6 ignored.

## Manual test for Johnny
1. Loop a beat with a reverb on the snare track and press Play.
2. Turn MIX, DECAY and DAMP while it plays. The change is smooth, with no click and no tail restart.
3. Add an EQ8 on another track while it plays. The snare tail and held synth notes continue.
4. Add an EQ3 before the snare's reverb. The tail continues and the EQ fades in.
5. Ctrl+Z the knob move. The sound returns at once and playback continues.

## Known limits
- Live plug-in workers are respawned on every compile, so plug-in nodes never keep state. The next step is to reuse the runtime when `ClapLiveInsert::runtime_key` is unchanged and to include it in `state_key`.
- SoundFont-preset tracks restart their voices on a structural edit, because their preset handle belongs to the newly built synth.
- Undo of an instrument knob still recompiles, as before.
- If the old graph sent a newer sequencer than the incoming graph (a rare trade), the old fallback applies: held notes are struck again.
