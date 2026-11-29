# Third-party notices

Rustie / Rusty is licensed under the GNU General Public License, version 3 or (at your option) any later version (`GPL-3.0-or-later`, see [`LICENSE`](LICENSE)). Every third-party licence listed here is compatible with it. The released binaries also contain the third-party software and assets listed here.

## Where the full texts are

- **[`THIRD_PARTY_LICENSES.txt`](THIRD_PARTY_LICENSES.txt)** lists every crate compiled into `rusty` (daw-ui) and `rusty-plugin-host` (daw-plugin-host) on x86_64 Linux, with its declared licence and the full licence and notice files it publishes. It also covers the fonts embedded in the binary.
- **[`docs/DEPENDENCIES.md`](docs/DEPENDENCIES.md)** is the complete locked inventory. It marks which packages ship and which are development or build-time only.

Both files are generated from `Cargo.lock` by `scripts/generate-third-party-notices.py`.
- CI runs the script with `--check` and fails when either file is out of date.
- `scripts/install-rusty-local.sh` refuses to install when they are out of date.
- Every installed build carries `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_LICENSES.txt` and this file, all covered by `SHA256SUMS`.

After changing dependencies, run:

```sh
python3 scripts/generate-third-party-notices.py
```

## Assets embedded in the binary

| Asset | Licence | Source | Licence file |
|---|---|---|---|
| Archivo Medium, Archivo Expanded ExtraBold | SIL OFL 1.1 | The Archivo Project Authors (Omnibus-Type), via Google Fonts | `assets/fonts/OFL-Archivo.txt` |
| IBM Plex Mono Regular and Medium | SIL OFL 1.1 | IBM Corp., via Google Fonts | `assets/fonts/OFL-IBMPlexMono.txt` |
| egui default fonts (Hack, Ubuntu Light, Noto Emoji, emoji-icon-font) | MIT/Apache-2.0, OFL-1.1, Ubuntu Font Licence 1.0 | `epaint_default_fonts` crate | in `THIRD_PARTY_LICENSES.txt` |

The fonts are unmodified, and none is sold on its own. See `assets/fonts/README.md`.

## MPL-2.0 components

Rusty uses the Symphonia audio decoders (`symphonia` and `symphonia-*` 0.5.5), which are licensed under MPL-2.0. They are used unmodified from crates.io. Their source is available at https://github.com/pdeljanov/Symphonia and on crates.io at the exact versions pinned in `Cargo.lock`. The MPL-2.0 text is included in `THIRD_PARTY_LICENSES.txt`.

## Public-domain components

Standard MIDI file import and export use `midly` 0.5.3 (https://github.com/negamartin/midly), released under the Unlicense (public domain dedication). It is used unmodified from crates.io with default features off. The Unlicense text is in `THIRD_PARTY_LICENSES.txt` and `licenses/Unlicense.txt`.

## Design references (no code copied)

- The SAMPLER's low-pass filter follows the trapezoidal-integrated state-variable filter described in Andrew Simper, "Linear Trapezoidal Integrated SVF" (Cytomic technical paper, 2013, https://cytomic.com/technical-papers). The paper is a public description of the method; Rusty's implementation in `crates/daw-engine/src/sampler.rs` is written from it.
- DRUM RACK and SAMPLER interpolation uses the standard four-point, third-order Hermite formula (public domain mathematics).

## Not distributed

- No third-party plug-in (CLAP, VST3 or VST2), SoundFont bank or sample library is distributed. Plug-ins and SoundFonts are found on the user's own system at run time.
- The QA SoundFont in `crates/daw-engine/tests/fixtures/` is used only by tests and is not compiled into the shipped binaries.
- No copied Ableton or Teenage Engineering assets are in the codebase. The Ember/Grid interface is original work, drawn in code.

## Still open for Beta 1

- The project owner still needs to confirm the rights to all contributed code (gate 9).
