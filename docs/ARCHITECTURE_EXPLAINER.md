# Rusty — Architecture Explainer

**Edition 01 · 1 December 2026 · 27 pages**

[Read the original illustrated PDF](rusty-architecture-explainer.pdf)

The guide describes the five architectural layers, crate boundaries, real-time rules, audio graph, timing, project persistence, plug-in isolation, recording, built-in devices and Ember/Grid interface. It includes screenshots, a glossary and contributor guidance.

## Snapshot and current development

The PDF is preserved unchanged. Its baseline is commit `3f9cbd8`; some screenshots depict a combined preview rather than that exact main revision. The following update is based on main at `f64a7e6` on 1 December 2026.

| Area | Subsequent status |
|---|---|
| Workflow, durability, devices | Combined integration [#21](https://github.com/TheGoldiestGoldy/Rustie/pull/21) merged |
| Sequencing and export | [#22](https://github.com/TheGoldiestGoldy/Rustie/pull/22), MIDI timing [#25](https://github.com/TheGoldiestGoldy/Rustie/pull/25) merged |
| Cleanup | [#26](https://github.com/TheGoldiestGoldy/Rustie/pull/26) merged |
| Plug-ins | Multiple inserts [#27](https://github.com/TheGoldiestGoldy/Rustie/pull/27), worker reuse [#30](https://github.com/TheGoldiestGoldy/Rustie/pull/30) merged; compatibility remains partial |
| Interface | Master meter #28, clip trim #29, channel clipboard #31, top bar #32, pad swing #33 and Settings #35 merged |
| Pending | Factory library #12 and state-preserving live edits #34 remain open at this snapshot |

PR #35 reports 498 passing tests, zero failures and five ignored. This is reported CI/agent evidence, not fresh independent verification. Physical listening, hardware latency, long-session stability and release acceptance remain outstanding. Native plug-in editors and live plug-in export are not claimed complete.

See [feature matrix](FEATURE_MATRIX.md), [known limitations](KNOWN_LIMITATIONS.md), [audio engine](AUDIO_ENGINE.md) and [release decision](BETA1_RELEASE_DECISION.md) for current technical detail.
