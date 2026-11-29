# Contributor rights confirmation

**Recorded:** 29 November 2026, from the project owner's own message to the cloud agent session.

## What the owner confirmed

- In the owner's words: "as far as I know, I have all of the rights to everything that I wrote here", with open-source parts as the exception. This covers the source written for the owner in this repository, including by AI agents working on their behalf.
- The exception is third-party open-source software. It keeps its own licence and copyright, and is listed in [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md) and [`THIRD_PARTY_LICENSES.txt`](../THIRD_PARTY_LICENSES.txt), generated from `Cargo.lock`.
- Rusty is to be open source, not closed code.

## Licence

The repository licence stays **MIT OR Apache-2.0** (`LICENSE-MIT`, `LICENSE-APACHE`, `license` in `Cargo.toml`). This is already an open-source licence.

No dependency requires a change. A scan of all 283 crates in `Cargo.lock` on 29 November 2026 found none under GPL or LGPL alone; the only LGPL mention (`r-efi`) is one choice among `MIT OR Apache-2.0 OR LGPL-2.1-or-later`. The GPL question raised earlier came from the GPL-3.0 Lost N' Found / mda piano, which was deliberately **not** imported (see [`LNF1.md`](LNF1.md)). Importing that code or its samples later would require the whole app to be distributed under GPL-3.0-or-later.

A switch to GPL-3.0-or-later remains the owner's choice. If chosen, replace the licence files and the `license` field in one commit and update this page.

## What this closes

This closes the "confirm contributor rights" item of Beta 1 gate 9 in [`BETA1_RELEASE_DECISION.md`](BETA1_RELEASE_DECISION.md) and pre-publication gate 1 in [`LEGAL_REVIEW.md`](LEGAL_REVIEW.md). These are engineering notes, not a legal opinion.
