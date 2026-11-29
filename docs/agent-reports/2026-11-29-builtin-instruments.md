# 2026-11-29 · Built-in instruments (wave 2, item 7)

**Ask:** built-in pianos, electric pianos, drum kits and synths, ideally from MIT/Apache Rust projects, fully credited, redesigned for Ember/Grid.

## Source decision

No Rust project offered production-quality piano or e-piano engines with redistributable samples. culsynth (MIT) and Yazz (MIT) were reviewed and not used. The mda plug-ins are MIT from their copyright holders (Paul Kellett; JUCE edition by Matthijs Hollemans, commit 5527024), and that repository also holds the piano and e-piano sample tables. Four were ported faithfully to Rust. GPL-licensed VSTs from the linked video were not needed. Drum kits are original synthesis code, so no sample licensing is involved.

## Delivered

- `daw-engine::native`: PNO-1 (mda Piano), EPN-1 (mda ePiano), SYN-1 (mda JX10, 52 presets), FM-1 (mda DX10, 32 presets), and a 16-voice drum synthesiser with five kits feeding wave 1's Drum Rack via `drum_synth::factory_kits()`.
- Lock-free `NativeParamStore`, parameter polling every 64 samples, per-device output trim (four-note chords at velocity 96 now peak at about -6 dBFS on every device).
- daw-core registry entries and an optional saved `native_params` field. Old projects load unchanged.
- Ember/Grid panel with an OLED preset display, paged knobs and a keyboard strip. Library block with presets, and drag and drop.
- Credits: `THIRD_PARTY_NOTICES.md`, `LICENSE-mda.txt` beside the code and the samples, the LEGAL_AND_ASSETS source register, and an in-app credit line.

## Verification

- `cargo fmt --check`, strict Clippy (`-D warnings`, all targets) and `cargo test --workspace` all pass, including a realtime no-allocation test for every device and a 440 Hz tuning test (measured 441.5, 440.1, 440.1 and 440.2 Hz).
- Xvfb screenshots of the Library block and the SYN-1 panel.
- Audition WAVs rendered with the `native_demo` example.

## Not verified

Listening on real speakers, and mouse use on the owner's machine.
