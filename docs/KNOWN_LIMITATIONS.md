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
- Monitoring (30 Nov 2026): an armed track's input reaches the output through a 16,384-frame ring with no clock-drift correction. If the input and output clocks drift, monitoring latency can grow until the ring trims it back (at most about 8,192 frames). Hardware round-trip monitoring latency has not been measured. A laptop mic with laptop speakers can feed back; use headphones.
- Library drops onto the CHANNEL tab append the device to the end of the chain; dropping between two cards at a chosen position is not implemented yet. Audio tracks and groups chain several live plug-ins (maturity 3, stage 1); each costs its own worker process and 512 frames of delay, and any edit that rebuilds the graph still restarts every plug-in worker. A MIDI track has one plug-in instrument; the menus do not yet offer plug-in effects after it (the project format and engine already support them). Plug-in editor windows, parameters, automation, tempo to plug-ins and export through plug-ins are not done.
- Adding a track from the Mixer tab can leave the Arrangement scrolled sideways so the track headers are off screen (seen on `main` too, 30 Nov 2026; not yet fixed).

[Release decision](BETA1_RELEASE_DECISION.md) · [Current follow-ups](PROJECT_STATUS.md) · [Verification](VERIFICATION.md)
- Edits during Arrangement playback swap the engine live, but every node is rebuilt: held notes are re-struck from the edit point, reverb and delay tails restart, and live plug-ins restart (a short dropout on plug-in tracks). Edits during Session playback or recording still restart playback.
- Projects hold up to 128 tracks and 4,096 Arrangement clips; the Session view still holds 48 clips. Multi-core rendering needs real-time priority for its worker threads; without it Rusty renders on one core. A single heavy track cannot be split across cores.
- Undo and redo use shared track snapshots, not per-edit commands. Each step is exact and cheap and rebuilds the audio graph, which during Arrangement playback is a live swap (no stop).
- The version 0 fixtures were generated from today's model with fields removed, not saved by old app builds.
- A project from a newer Rusty opens read-only; Save As keeps only the fields this build understands.
- There is no native PipeWire backend yet; on PipeWire systems Rusty uses PulseAudio or JACK through PipeWire's compatibility layers.
- The xrun counter cannot see dropouts that the backend hides (some PulseAudio setups absorb them in a large server buffer).
- Device return is detected by name; a device that comes back under a different name needs a manual choice.
- Arrangement notes and automation play from the audio engine, and WAV export uses that same engine (maturity 2, stages 1 and 2). Live MIDI input is stamped and played one buffer after each key press (stage 3). Still to come in brief 2: controller lanes are still pre-expanded into steps every 1/128 note. Editing automation or swing while playing re-applies controller and automation values at the playhead; a note that the edit makes held at the playhead starts there. Moving the loop bracket while playing re-seeks at the playhead, which resets voices and effect tails. The loop crossfade covers audio clips only; instruments and effect tails still jump at the wrap.
