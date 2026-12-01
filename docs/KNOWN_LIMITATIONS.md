# Known limitations

**22 November 2026: development preview; Beta 1 remains NO-GO.**

- PulseAudio startup sometimes failed to advance in one-second probes. Longer baseline retries first advanced after roughly 0.85–2.0 seconds. New seek behavior must not be described as fixing initial device startup without a specific retest.
- Physical headphone acceptance, reference-transient recording alignment, analogue round-trip latency and backend XRUN/deadline coverage remain separate gates.
- Live-insert Arrangement export is guarded: enabled inserts block export. Use verified printed audio and bypass inserts; native-state recall does not mean offline export renders that chain.
- Plug-in compatibility is limited to named combinations. The installed LSP VST3 bundle has a class-metadata failure. Worker isolation is process fault containment, not an OS security sandbox or a promise of inaudible failure.
- Long audio is still decoded fully into RAM (about 1.4 GB per hour of stereo at 48 kHz); disk streaming is future work. Rate conversion is now band-limited.
- SoundFont functionality needs a local bank. The repository's tiny self-created test fixture is not a musical sound library.
- Full production automation, warp/time stretch, comprehensive routing/PDC, broad interchange and long-session recovery need further work. Reserved parser/client crates do not imply completed `.als` support.
- Autonatural is a separate offline research workflow. Its synthetic evidence does not establish natural-sounding vocals; its experimental CLAP latency is unsuitable for live vocal monitoring at the reported 400 ms setting.
- Distribution notices and contributor-rights confirmation remain open. This source publication does not declare Beta 1 shippable.

[Release decision](BETA1_RELEASE_DECISION.md) · [Current follow-ups](PROJECT_STATUS.md) · [Verification](VERIFICATION.md)
- Edits during Arrangement playback swap the engine live, but every node is rebuilt: held notes are re-struck from the edit point, reverb and delay tails restart, and live plug-ins restart (a short dropout on plug-in tracks). Edits during Session playback or recording still restart playback.
- Projects hold up to 128 tracks and 4,096 Arrangement clips; the Session view still holds 48 clips. Multi-core rendering needs real-time priority for its worker threads; without it Rusty renders on one core. A single heavy track cannot be split across cores.
- There is no native PipeWire backend yet; on PipeWire systems Rusty uses PulseAudio or JACK through PipeWire's compatibility layers.
- The xrun counter cannot see dropouts that the backend hides (some PulseAudio setups absorb them in a large server buffer).
- Device return is detected by name; a device that comes back under a different name needs a manual choice.
