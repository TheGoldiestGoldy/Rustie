# Changelog

## 29 November 2026: DRUM RACK and SAMPLER

- New native DRUM RACK: 16 pads on notes 36-51 with factory kits (synthesized in memory) or Library samples, per-pad tune, decay, gain, pan, choke group and mute, a pad LED per hit, and pad names on piano-roll rows. Hi-hats share choke group 1 by default.
- New native SAMPLER: one sample across the keyboard with start/end and loop markers, ADSR, low-pass filter, velocity, mono/glide and a playable keyboard. Library samples open in it from the right-click menu.
- Both live in a new DEVICE tab of the bottom editor and in the Library's Instruments list. Samples decode off the audio thread; a missing file shows a warning on its pad and never breaks playback. Saved in projects (old projects load unchanged), undoable, and rendered by WAV export.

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
