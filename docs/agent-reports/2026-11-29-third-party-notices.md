# 2026-11-29: Complete third-party notices (gate 9)

Step 7 of the Ember/Grid + Beta 1 sequence.

## What I implemented

- **`scripts/generate-third-party-notices.py`.** It reads `cargo metadata --locked` for x86_64 Linux and walks only the normal dependency edges from `daw-ui` and `daw-plugin-host`. That gives 283 crates compiled into the shipped binaries (302 packages are locked in total). It writes two files:
  - `THIRD_PARTY_LICENSES.txt`:
    - Part 1: the fonts embedded in the binary.
    - Part 2: every shipped crate with its version, licence expression, repository and licence files.
    - Part 3: every licence or notice text, deduplicated by hash.
    - When a crate has no top-level licence file (42 references: egui/epaint, Symphonia and a few others), it uses the canonical SPDX text from `licenses/`. MIT copyright lines name the crate's declared authors.
    - Nested font licences are also kept, for example OFL, UFL and Hack from `epaint_default_fonts`.
  - `docs/DEPENDENCIES.md`: the full locked inventory with a **Ships** column.
  - `--check` regenerates both in memory and fails when they are stale or when any shipped crate has no licence text.
- **`licenses/`**: unmodified SPDX texts (Apache-2.0, MIT, MPL-2.0, CC0-1.0), taken from the `spdx-license-list` npm package.
- **CI** has a new step that runs the script with `--check`.
- **Installer.** `install-rusty-local.sh` runs `--check` before it builds. It now installs `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_LICENSES.txt` and `THIRD_PARTY_NOTICES.md` next to the binaries, and covers them in `SHA256SUMS`.
- **`THIRD_PARTY_NOTICES.md`** was rewritten. It covers:
  - where the texts are and how they stay current
  - the embedded fonts
  - the MPL-2.0 source availability statement for Symphonia
  - what is not distributed (plug-ins, SoundFonts, samples, the test-only SF2)
  - the remaining owner item
- **`BETA1_RELEASE_DECISION.md`**: gate 9 now reads "NOTICES DONE, owner check open".

## Verification

- `python3 scripts/generate-third-party-notices.py`: 283 crates, and no crate without licence text.
- `python3 scripts/generate-third-party-notices.py --check`: exit 0 right after generation.
- `bash -n scripts/install-rusty-local.sh`: syntax OK.
- **Not tested:** a full run of the installer (release build plus install into `~/.local`). The new CI step will run on the next push.

## Known issues

- This is a licence-text bundle, not a legal opinion. Contributor-rights confirmation is still the owner's job.
- Only x86_64 Linux is covered. Other targets need another run with a different `TARGET`.

## Git

Commit on `claude/project-thread-3mmu64`, draft PR #4. Not merged.
