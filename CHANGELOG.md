# Changelog

## 29 November 2026: Velocity editor, controller lanes and MIDI files

- New VELOCITY lane under the piano roll, with a resizable height. Drag a stem to set one note, or drag through the stems with DRAW on to paint. Shift-drag draws a ramp, and Alt-drag on a note in the grid sets its velocity with a VEL readout. Notes in a chord spread apart so each stem can be grabbed.
- Note selection: Ctrl- or Shift-click, a rubber band on empty grid, Ctrl+A, and Delete. The velocity tools act on the selection, or the whole clip when nothing is selected: SET, -10%/+10%, RAND within a range (repeatable), RAMP, COMP and EXP. Each gesture is one undo step. Note brightness follows velocity.
- Controller lanes in the same area with one selector: PITCH BEND, MOD CC1, EXPR CC11, SUSTAIN CC64, AFTERTOUCH and any CC. Draw freehand, add, move or delete points, and Shift-drag for lines. Pitch bend has a per-track RANGE (default ±2 semitones), sent as RPN 0.
- Controller lanes play in the Arrangement (also after a seek), in Session clips and in WAV export, and are never swung. Bend, mod and pedal return to rest at the clip end and on Stop. SAMPLER and SoundFont instruments respond to bend and mod wheel (the sampler adds vibrato), DRUM RACK responds to bend, and live plug-ins get CC, bend and aftertouch.
- MIDI recording now also captures pitch bend, mod wheel, sustain, aftertouch and CC into lanes.
- Standard MIDI files: import from File > Import MIDI file…, by dropping a .mid, or from the Library's midi files group. Drum and piano files open on new tracks with the file's tempo and meter, and channel 10 goes to a DRUM RACK. Export the selected clip or all MIDI tracks from the File menu. Uses `midly` (Unlicense).
- Old projects load unchanged.

## 29 November 2026: Groove and swing

- SWING in the top bar: a knob and readout from 50% (straight) to 75%, where 66% is a triplet feel, and a 1/16 or 1/8 grid key. It swings every MIDI clip: drum rack, sampler, LNF-1, SoundFonts and live plug-in instruments, because it moves note times, not sounds.
- Per-clip GROOVE in the piano roll: PROJECT (follow the knob) or Straight, Swing 8, Swing 16, Shuffle, Push, Lazy and Humanize (seeded, repeatable timing and velocity), with an amount knob. A clip's template wins over the project swing.
- Playback, Session clips and WAV export play the same swung timing; the stored notes stay where you drew them. Ember ghost markers in the piano roll show where each note plays. COMMIT GROOVE writes the timing into the notes and sets the clip to Straight; Ctrl+Z undoes it.
- Same-pitch notes never overlap after swing, so nothing double-triggers or drops at loop wraps and clip edges. Old projects load straight.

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
