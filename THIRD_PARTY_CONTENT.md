# Third-party content

Rusty's factory sound library is made of sample packs published by other people under
Creative Commons licences. None of this audio is stored in this repository: each pack is
downloaded from its original publisher by `tools/content/rusty_content.py`, pinned to an exact
commit or checksum, and installed under `~/.local/share/rusty/content/<pack>/`. Every installed
pack carries its own `LICENSE` and `ATTRIBUTION.md`, and Rusty shows the licence of each sound
in the Factory browser.

The machine-readable registry is [`CONTENT_SOURCES.json`](CONTENT_SOURCES.json). The licence
policy is in [`FACTORY_CONTENT_LICENSES.md`](FACTORY_CONTENT_LICENSES.md).

| Pack | Publisher | Licence | Source |
|---|---|---|---|
| Stargate DAW Sample Pack | Stargate DAW contributors (Fugue State Audio, Karoryfer Samples, microlag, Versilian Studios, Freesound CC0 uploaders, Stargate DAW team) | CC0-1.0 | https://github.com/stargatedaw/stargate-sample-pack |
| Phazite Sounds | Phazite contributors (sources: Versilian Studios, Karoryfer Samples, FreePats, Sonic Pi/Freesound CC0 uploaders, EatMe, Kenney) | CC0-1.0 | https://github.com/august-byrne/phazite-sounds |
| Octal Samples: house-core | Octal contributors | CC0-1.0 | https://github.com/octalmusic/octal-samples |
| Meta Piano | Meta Creative Audio team | CC0-1.0 | https://github.com/facebookincubator/Meta-open-sound |
| Meta Nylon Guitar | Meta Creative Audio team | CC0-1.0 | https://github.com/facebookincubator/Meta-open-sound |
| Meta Steel Guitar | Meta Creative Audio team | CC0-1.0 | https://github.com/facebookincubator/Meta-open-sound |
| Oculus Audio Pack 1 | Oculus VR, LLC | CC-BY-4.0 | https://github.com/facebookincubator/Meta-open-sound/tree/main/corpora/oculus-audio-pack |
| Salamander Grand Piano V3 | Alexander Holm | CC-BY-3.0 | https://archive.org/details/SalamanderGrandPianoV3 |
| Salamander Drumkit | Alexander Holm | CC-BY-SA-3.0 | https://archive.org/details/SalamanderDrumkit |

## Required credits

Paste these lines into the credits of anything you release that uses these sounds
(Rusty's Credits window builds the list for just the packs a project uses).

- Stargate DAW Sample Pack (https://github.com/stargatedaw/stargate-sample-pack), CC0 1.0. Contributors: Fugue State Audio, Karoryfer Samples, microlag, Versilian Studios (Sam Gossner), Freesound CC0 uploaders and the Stargate DAW team.
- Phazite Sounds (https://github.com/august-byrne/phazite-sounds), CC0 1.0. Sources credited per sound in sources.json: Versilian Studios, Karoryfer Samples, FreePats (Roberto), Sonic Pi / Freesound users soneproject, Halgrimm, EcoDTR and maqsim, EatMe, Kenney.
- Octal house-core (https://github.com/octalmusic/octal-samples), CC0 1.0, by the Octal contributors.
- Meta Piano from Meta Open Sound (https://github.com/facebookincubator/Meta-open-sound), CC0 1.0, by Meta's Creative Audio team.
- Meta Nylon Guitar from Meta Open Sound (https://github.com/facebookincubator/Meta-open-sound), CC0 1.0, by Meta's Creative Audio team.
- Meta Steel Guitar from Meta Open Sound (https://github.com/facebookincubator/Meta-open-sound), CC0 1.0, by Meta's Creative Audio team.
- "Oculus Audio Pack 01" by Oculus VR, LLC (https://developers.meta.com/vr/downloads/package/oculus-audio-pack-1/), licensed under CC BY 4.0. Files renamed to the UCS naming convention by Meta Open Sound.
- Salamander Grand Piano V3 by Alexander Holm (https://archive.org/details/SalamanderGrandPianoV3), licensed under CC BY 3.0.
- Salamander Drumkit by Alexander Holm (https://archive.org/details/SalamanderDrumkit), licensed under CC BY-SA 3.0.

CC0 packs need no credit; the lines above credit their contributors voluntarily.

## ShareAlike content

The **Salamander Drumkit** is CC BY-SA 3.0. Its pack is marked `sharealike: true` and its sounds
carry a BY-SA badge in the browser. ShareAlike applies to the samples themselves and to modified
versions of them that you distribute (for example a re-edited sample pack). It does not put a
licence on music you make by playing them; Rusty never adds a licence to your songs.

## How each licence was checked

Each source was verified on its own, not inferred from a repository's software licence. The
`license_evidence` field of each registry entry names the file or archive.org metadata field the
fetch tool reads, and the text it must contain; a fetch stops if the text is missing or if the
licence mentions NonCommercial or NoDerivatives terms.

- **Stargate DAW Sample Pack**: `LICENSE` must contain “CC0 1.0 Universal”.
- **Phazite Sounds**: `pack/LICENSE.txt` must contain “CC0 1.0 Universal”.
- **Octal Samples: house-core**: `LICENSE` must contain “CC0 1.0 Universal”.
- **Meta Piano**: `LICENSE` must contain “CC0 1.0 Universal”.
- **Meta Nylon Guitar**: `LICENSE` must contain “CC0 1.0 Universal”.
- **Meta Steel Guitar**: `LICENSE` must contain “CC0 1.0 Universal”.
- **Oculus Audio Pack 1**: `LICENSE` must contain “Attribution 4.0 International”.
- **Salamander Grand Piano V3**: archive.org item `SalamanderGrandPianoV3` licenseurl contains `creativecommons.org/licenses/by/3.0`.
- **Salamander Drumkit**: archive.org item `SalamanderDrumkit` licenseurl contains `creativecommons.org/licenses/by-sa/3.0`.
