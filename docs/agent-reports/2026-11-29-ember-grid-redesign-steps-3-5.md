# 2026-11-29: Ember/Grid redesign, steps 3 to 5

Steps 3, 4 and 5 of the Ember/Grid + Beta 1 sequence. This covers the design foundation, the transport strip and Library, and the Arrangement and device rack.

## What I implemented

### Step 3: foundation (`crates/daw-ui/src/ember_grid.rs`)

- Colour tokens: VOID, CARBON, GRAPHITE, STEEL, LINE, LINE2, BONE, ASH, SMOKE, EMBER (+ HI/LO), AMBER, REC, CHASSIS and CHASSIS_INK, all on an 8 px grid.
- Bundled fonts under `assets/fonts/` (SIL OFL 1.1): Archivo Medium for UI, Archivo Expanded ExtraBold for display, and IBM Plex Mono Regular/Medium for readouts.
- Effect painters:
  - FX-01: glow lines, paths and circles.
  - LEDs.
  - FX-02: 5x7 dot-matrix glyphs.
  - FX-03: LCD backdrop, glare and scanlines.
  - FX-04: `EgMeter` ballistics (instant rise, 1.2 s peak hold, full-scale fall in 0.3 s), plus segment meters.
  - FX-05: playhead with wake and cap.
  - FX-06: dot grid.
  - FX-07: crop marks and hatch.
- Widgets: hardware keys, knob and scope.
- `theme.rs` maps the legacy constants onto these tokens. Sharp note names use "#" because none of the bundled fonts has "♯".

### Step 4: transport strip and Library

- Two-row transport:
  - Brand, ARR/SES/MIX keys, home/stop/play/record/CLICK keys.
  - Dot-matrix position and tempo LCDs. Dragging the tempo LCD changes the BPM, and Shift drags finely.
  - Meter selectors, out-peak meter and scope.
  - Menus, add-track buttons, seek, save, project name, dirty LED and output backend.
- Library: 3x2 category tiles with counts, group rows, and list rows with glyph and tag.

### Step 5: Arrangement and device rack

- Lanes:
  - Pure black, with beats drawn as dots and bars as hairlines (a brighter rule every 4 bars). The time signature drives the bar positions, as before.
- Clips:
  - Graphite body, a header band in the track colour with a black mono uppercase name, and a hairline edge.
  - A selected clip gets an ember band and FX-07 crop marks, not a thick border. A muted clip is hatched.
- Track headers:
  - A number and kind label, a 3 px colour rule, and a truncating left-aligned name.
  - M/S hardware keys with LEDs.
  - Mono VOL/PAN readouts.
- Ruler: carbon, with major ticks every 4 bars, beat ticks, zero-padded bar numbers, and an ember playhead cap with glow.
- Playhead: FX-05 glow line. The wake is drawn only while playing, and not when animations are off.
- Master row: display type plus a segment meter fed by `master_meter`, the same meter as the transport.
- Effect chain: each insert is a black module with an ON key, its index and a display-type name. EQ3 uses knobs. The reverbs get a dot-matrix LCD (decay and mix) and knobs for MIX, DECAY and DAMP. Double-clicking a knob resets it to the effect's default from `BuiltinEffect::new`. Playback still rebuilds only after the pointer is released.
- LNF-1: light chassis (`EG_CHASSIS`) with an LED, display-type title and LCD backdrop. The four positional colour encoders were replaced with light knobs that have ember value arcs, as in the mockup. Shift still drags finely and double-click still resets.

## Verification

- `cargo fmt --all -- --check`: passes.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: passes.
- `cargo test --workspace --locked`: 184 passed, 0 failed, 2 ignored.
  - The 4 Arrangement interaction tests (ruler seek, empty-lane exact-frame seek, clip-body seek, shift-click and drag) failed at first, because UI tests built a bare `egui::Context` without the new font family. UI tests now use `eg_test_context()`, which installs the fonts, and all 4 pass.
- Screenshot of the debug build under Xvfb at 1600x1000: `docs/screenshots/ember-grid-arrangement.png`. It shows the demo project with the first clip selected and the quick-start window open.
- **Not tested:**
  - Driving knobs and keys with a real mouse.
  - The playhead wake while audio plays (the container screenshot is idle).
  - HiDPI rendering.

## Known issues

- The editor area below the timeline (the piano roll, and the mixer tab) still uses the older styling. That is step 6.
- The master segment meter is unlit until playback produces output.

## Git

Commits on `claude/project-thread-3mmu64`, draft PR #4. Not merged.
