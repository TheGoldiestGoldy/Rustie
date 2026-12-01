# UI B: SETTINGS window (2026-12-01)

## What changed
- New **SETTINGS** window (`studio_settings.rs`), Ember/Grid keys on the left (AUDIO, DEVICES, PLUG-INS, GENERAL), section on the right. Opened by the top-bar **Settings** key (replaces "Devices" at the same place), **Ctrl+,** and **F3** (F3 opens DEVICES). View menu: "Audio / MIDI devices… F3" opens Settings > DEVICES; new "Settings… Ctrl+,".
- **AUDIO**: ALSA / PULSEAUDIO / PIPEWIRE-JACK keys (same `backend` as the row-2 OUTPUT combo; both now save `~/.config/rustie/audio-backend` and restart the stream the old way). SAMPLE RATE AUTO / 44100 / 48000 / 88200 / 96000, saved in `sample-rate`; a fixed rate is what `play_sample_rate()` returns, so the next stream opens at it (PulseAudio and ALSA; JACK keys disabled, "JACK sets the rate."). The engine now also accepts 88200. BUFFER combo (`set_buffer_frames`), RESTART AUDIO, live LCD line: backend · rate · buffer · output delay ms · XRUN; amber with "SERVER RUNS AT X HZ" when the device opened at another rate or PulseAudio's server runs at another rate.
- **DEVICES**: audio recording input and MIDI input (`draw_hardware_inputs`, split out of `draw_hardware_controls`), plus OPEN DEVICE WINDOW for the instrument editors (the Devices window stays; it is still opened from the Library/CHANNEL as before).
- **PLUG-INS**: one shared `plugin_scan_roots()` (boot scan, Rescan, Library and Settings all use it) with user folders from `plugin-folders` (one path per line). Each folder shows BUILT-IN/USER and a found count; ADD FOLDER… (zenity, same picker as Open), × removes a user folder, SCAN NOW, formats found. The old "Plug-in folders" window is gone; its menu item opens this section.
- **GENERAL**: hover help READOUT / TOOLTIPS / BOTH, AUTOSAVE KEEP 3/5/10/20 (`autosave-keep`, replaces the const; passed to the autosave thread), SHOW GUIDE AGAIN (deletes `tutorial-seen`, opens the guide). No reopen-last-project setting: that feature does not exist yet.

## Files
`crates/daw-ui/src/studio_settings.rs` (new), `studio.rs`, `studio_views.rs`, `studio_audio_health.rs`, `studio_plugins_menu.rs`, `studio_browser.rs`, `studio_boot.rs`, `studio_devices.rs`, `studio_persistence.rs`, `studio_durability_tests.rs`, `studio_instruments.rs`, `studio_output.rs`, `crates/daw-engine/src/driver.rs` (88200 allowed), `docs/FEATURE_MATRIX.md`.

## Tests added
`settings_opens_from_key_shortcut_and_f3_opens_devices_section`, `user_plugin_folder_is_added_persisted_and_scanned`, `plugin_roots_are_shared_and_deduplicated`, `preferred_sample_rate_is_used_for_the_next_stream`, `backend_choice_persists`, `autosave_keep_pref_is_used_by_rotation`, `show_guide_again_clears_the_marker_and_opens_the_guide`. Existing buffer-size tests pass unchanged.

## Manual test (Johnny)
1. Press Ctrl+, : SETTINGS opens on AUDIO. Click 48000, press Play: the status line shows 48000 HZ (amber if the server runs at 44100).
2. Click PIPEWIRE-JACK, then PULSEAUDIO; restart Rusty: the OUTPUT combo shows the last choice.
3. Press F3: Settings shows DEVICES with the microphone and MIDI keyboard choices; OPEN DEVICE WINDOW opens the instrument editors.
4. PLUG-INS > ADD FOLDER…, pick a folder holding a .clap: it appears as USER with a count and the plug-in is in the Library. Click × to remove it.
5. GENERAL: click TOOLTIPS (readout disappears), 10 under AUTOSAVE KEEP, then SHOW GUIDE AGAIN: the guide opens.

## Known limits
- Fixed rates and 88200 are not yet heard on the AIR 192|6. ALSA either opens at the chosen rate or reports an error; PulseAudio resamples and the line turns amber.
- ADD FOLDER needs zenity, like Open/Save.
- The Devices window keeps its own "Audio / MIDI" tab (same controls as Settings).
