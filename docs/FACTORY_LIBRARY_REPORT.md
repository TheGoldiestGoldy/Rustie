# Factory sound library: acquisition report

Status on 2026-11-30 (starter packs, then expansion packs below). Every number below was measured; anything not measured yet says so.
Packs were downloaded and built on the maintainer's Linux PC (16 cores, 31 GB RAM) with
`tools/content/rusty_content.py`; instrument figures come from `rusty-sfz-check` on the same PC.

## Installed packs

| Pack | Licence | Sounds | Kits | SFZ instruments | Installed size |
|---|---|---:|---:|---:|---:|
| Meta Nylon Guitar | CC0 1.0 | 348 | 0 | 1 | 550 MB |
| Meta Piano | CC0 1.0 | 352 | 0 | 1 | 892 MB |
| Meta Steel Guitar | CC0 1.0 | 375 | 0 | 1 | 845 MB |
| Octal Samples: house-core | CC0 1.0 | 42 | 3 | 0 | 2 MB |
| Oculus Audio Pack 1 | CC BY 4.0 | 508 | 0 | 0 | 416 MB |
| Phazite Sounds | CC0 1.0 | 85 | 2 | 0 | 10 MB |
| Salamander Drumkit | CC BY-SA 3.0 | 536 | 0 | 8 | 502 MB |
| Salamander Grand Piano V3 | CC BY 3.0 | 641 | 0 | 2 | 1,961 MB |
| Stargate DAW Sample Pack | CC0 1.0 | 348 | 11 | 0 | 271 MB |
| **Total** | | **3,235** (3,231 unique) | **16** | **13** | **5.45 GB** |

Unique sounds by licence: CC0 1,546 · CC BY 4.0 508 · CC BY 3.0 641 · CC BY-SA 3.0 536.
54 sounds are tagged as loops. Fetching and building all nine packs took about 6 minutes;
the download cache (`~/.local/share/rusty/content-work`) holds 9.1 GB.

## Instruments (rusty-sfz-check, 48 kHz)

| Instrument | Regions loaded | Decoded memory | Load time | Render speed | Peak voices | Ignored opcodes |
|---|---:|---:|---:|---:|---:|---|
| Meta Piano | 352 | 591 MB | 331 ms | 323× realtime | 16 | none |
| Meta Nylon Guitar | 264 ¹ | 135 MB | 88 ms | 241× | 16 | none |
| Meta Steel Guitar | 135 ¹ | 212 MB | 133 ms | 884× | 5 | none |
| Salamander Grand Piano V3 | 641 | 1,307 MB | 682 ms | 163× | 30 | none |
| Salamander Grand Piano V3 (retuned) | 641 | 1,307 MB | 719 ms | 164× | 30 | none |
| Salamander Drumkit, ALL | 532 | 332 MB | 196 ms | 197× | 27 | none |
| Salamander Drumkit, crashes/FX | 90 | 93 MB | 54 ms | 244× | 23 | none |
| Salamander Drumkit, snare | 129 | 34 MB | 20 ms | 1,586× | 5 | none |
| Salamander Drumkit, hi-hat | 143 | 81 MB | 47 ms | 1,787× | 3 | none |
| Salamander Drumkit, kick | 64 | 14 MB | 35 ms | 2,178× | 2 | none |
| Salamander Drumkit, ride | 51 | 84 MB | 50 ms | 1,131× | 4 | none |
| Salamander Drumkit, high tom | 31 | 16 MB | 10 ms | 2,138× | 1 | none |
| Salamander Drumkit, low tom | 24 | 10 MB | 8 ms | 2,090× | 1 | none |

¹ The guitars also ship per-string layers on MIDI channels 2-7 (696 and 378 regions). A
track plays channel 1, so those layers are not loaded; the device panel says so.

The drum rows were measured with the later test phrase that also plays every mapped key once
(the Salamander drum files map keys outside the piano phrase).

## Expansion packs (added 2026-11-30)

| Pack | Licence | Zones | SFZ instruments | Installed size |
|---|---|---:|---:|---:|
| VCSL (sfz branch) | CC0 1.0 | 4,256 | 179 ² | 6,156 MB |
| VSCO 2 CE (SFZ branch) | CC0 1.0 | 3,174 | 75 | 3,181 MB |
| Karoryfer Fashionbass | CC0 1.0 | 426 | 4 | 345 MB |
| Karoryfer Growlybass | CC0 1.0 | 380 | 7 | 191 MB |
| Karoryfer Swagbass | CC0 1.0 | 341 | 5 | 174 MB |
| Ganjo (itsclipping) | CC0 1.0 | 61 | 1 | 25 MB |

² VCSL's sfz branch also has four Psaltery mappings whose audio is not in the repository;
they are listed under `skipped_instruments` and not offered.

With these, the library holds 11,873 files (11,103 unique), 15.5 GB, 16 kits and 284
playable SFZ instruments. Unique files by licence: CC0 9,418 · CC BY 4.0 508 · CC BY 3.0 641
· CC BY-SA 3.0 536.

`rusty-sfz-check` over every expansion instrument on the same PC:

| Pack | Instruments checked | Silent | Missing samples | Largest instrument | Slowest load | Slowest render | Most voices | Ignored opcodes |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| VCSL | 179 | 0 | 0 | 893 MB | 490 ms | 99× realtime | 67 | none |
| VSCO 2 CE | 75 | 0 | 0 | 169 MB | 228 ms | 130× | 49 | none |
| Fashionbass | 4 | 0 | 0 | 172 MB | 100 ms | 429× | 15 | none |
| Growlybass | 7 | 0 | 0 | 126 MB | 89 ms | 145× | 45 | none |
| Swagbass | 5 | 0 | 0 | 98 MB | 63 ms | 340× | 20 | none |
| Ganjo | 1 | 0 | 0 | 11 MB | 7 ms | 865× | 5 | none |

The "unison" and "excessive" bass mappings stack several round robins at once and peak
above full scale (up to 3.5× on Growlybass Excessive) at the default 0.7 gain; turn GAIN down
on the device for those.

## Real-time safety

`crates/daw-engine/tests/rt_no_alloc.rs` plays notes, the sustain pedal, pedal-noise regions
and release triggers through the MULTI-SAMPLER under an allocation trap; it passes. Samples
are decoded on a loader thread before the instrument is handed to the audio thread.

## Browser

In a 475-sound test library the Factory index loaded in 1 ms (shown under the list). A unit
test searches a synthetic 20,000-sound index. The full 3,235-sound index time on the PC has
not been measured yet.

## Sources rejected or excluded

| Source | Decision | Reason |
|---|---|---|
| Octal Samples `samples/cymbals` | Excluded | Derived from an Unlicense drum kit; a software licence is not accepted for audio |

## Checked but held back

These are CC0 and pass the licence check, but they rely on SFZ controller features the
MULTI-SAMPLER does not have yet (mic-mix and articulation controls driven by CCs, filters,
LFOs). Shipping them now would make them sound wrong, so they wait for that support.

| Source (sfzinstruments) | Pinned commit | What it needs |
|---|---|---|
| Karoryfer Black and Blue Basses | 6e7d674 | CC-gated layers, `amplitude_oncc`, second filter |
| Karoryfer Black and Green Guitars | b3b3249 | LFO vibrato on CCs, CC-gated layers |
| Karoryfer Pastabass | 90135cd | `amplitude_oncc` mic mixing |
| Karoryfer Sneakybass | cc1a67e | CC mix and filter |
| Karoryfer War Tuba | 5b62dd6 | CC tuning, filters, CC envelopes |
| Karoryfer Gogodze Phu Vol II | 69a0274 | CC offsets, filters |
| Karoryfer Horse Pulse | 6f4749d | CC offsets, `width`, CC envelopes |

## Not yet fetched

DrumGizmo kits (CC BY 4.0), FreePats, the OLPC sound library and Virtuosity Drums are next.
Each is checked against the policy in
[`FACTORY_CONTENT_LICENSES.md`](../FACTORY_CONTENT_LICENSES.md) before it is added.
