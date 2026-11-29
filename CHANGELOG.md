# Changelog

## Wave 1, lane B: sidechain — 29 November 2026

- COMP can now be keyed from another track (KEY selector, KEY HPF, KEY GAIN, LISTEN, key LED). Typical use: put COMP on the bass, set KEY to the kick, lower THRESH until the needle moves.
- Engine: `GraphBuilder::sidechain` / `sidechain_slot` key routes, separate from audio routes; they take part in render ordering and cycle checks. `EffectRack::process_keyed` feeds the key to the compressor's detector (peak hold plus branching fall, then the existing attack/release ballistics), so gain moves smoothly with no zipper noise. Graphs without keys run the unchanged path.
- Model: `BuiltinEffect.sidechain: Option<SidechainConfig>` (serde default, omitted when unset); older projects load unchanged.
- Telemetry: per-node `node_key_level` for the key LED.

## Development snapshot — 22 November 2026

- Published the integrated native DAW source accumulated since the initial public scaffold: Arrangement editing, independent Session persistence/launches, recording, native effects, SoundFont support and tested isolated CLAP/VST3 paths.
- Included the mic-workflow follow-up and unfinished Arrangement seek working state with explicit acceptance status.
- Added current native screenshots, pitch, motivation, fair DAW/AI-assisted-development comparisons, development chronology, architecture, research context, evidence and roadmap.
- Preserved existing GitHub history and license texts. No personal audio, commercial sound banks or installed plug-in binaries included.
- Beta 1 remains NO-GO; see [status](docs/PROJECT_STATUS.md) and [verification](docs/VERIFICATION.md).

## Earlier development

- [21 November integration change log](docs/CHANGELOG_2026-11-21.md)
- [17 November UI change log](docs/CHANGELOG_2026-11-17.md)
- [Chronology and report index](docs/DEVELOPMENT_STORY.md)
