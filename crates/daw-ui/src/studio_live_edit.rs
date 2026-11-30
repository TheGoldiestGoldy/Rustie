// SPDX-License-Identifier: GPL-3.0-or-later
// Live edits (maturity 1, first stage): while the Arrangement plays, an edit
// compiles a new graph and hands it to the running stream with
// `replace_graph_live`. The engine crossfades from the old graph over about
// 5 ms, keeps playing, keeps the loop, and rebases its arrangement clock at
// the swap point; the UI then reschedules MIDI from there (chasing held
// notes and automation). Nothing stops or restarts.
//
// Not yet incremental: every node is rebuilt, so instrument voices and
// effect tails restart at the swap (held notes are chased, not continued),
// and live plug-in workers are respawned as before. Session playback and
// anything during a recording still take the full restart path.

impl Studio {
    /// Try a live swap for the current edit. Returns false when the caller
    /// must fall back to a full restart.
    fn live_rebuild(&mut self) -> bool {
        if !self.playing
            || self.playback_view != View::Arrangement
            || self.recorder.is_some()
            || self.midi_take.is_some()
            || self.driver.is_none()
        {
            return false;
        }
        let visible = self.view;
        self.view = self.playback_view;
        let compiled = self.compiled_graph();
        self.view = visible;
        let Ok(graph) = compiled else {
            return false;
        };
        let revision = self.arrangement_seek_revision.wrapping_add(1);
        let loop_command = self.arrangement_loop_command();
        let Some(driver) = self.driver.as_mut() else {
            return false;
        };
        if driver.replace_graph_live(graph, revision).is_err() {
            return false;
        }
        // The loop bracket may be part of the edit.
        let _ = driver.controller().immediate(loop_command);
        self.arrangement_seek_revision = revision;
        self.pending_arrangement_seek = None;
        self.schedule = self.compiled_arrangement_schedule();
        self.live_swap_pending = true;
        true
    }
}

#[cfg(test)]
mod live_edit_tests {
    use super::*;

    /// Plays the demo project headlessly by driving the engine by hand.
    fn playing_studio() -> Option<Studio> {
        let mut studio = Studio::with_sample_rate(48_000);
        studio.start_playback();
        // No audio device in CI: nothing to test live swaps against. Set
        // RUSTIE_REQUIRE_AUDIO=1 (for example with a PulseAudio null sink)
        // to make a missing device a failure instead of a skip.
        if studio.driver.is_none() {
            assert!(std::env::var_os("RUSTIE_REQUIRE_AUDIO").is_none(), "{:?}", studio.error);
            return None;
        }
        Some(studio)
    }

    #[test]
    fn edits_while_playing_swap_live_and_never_stop_the_transport() {
        let Some(mut studio) = playing_studio() else { return };
        let frame_before = studio.driver.as_ref().unwrap().telemetry().project_frame.load(Ordering::Relaxed);
        studio.add_midi_track();
        assert!(studio.playing, "adding a track keeps playing");
        assert!(studio.live_swap_pending);
        let track = studio.project.tracks[0].id;
        studio.selected_track = Some(track);
        studio.add_builtin_effect(BuiltinEffectKind::Eq3);
        assert!(studio.playing, "adding an effect keeps playing");
        let frame_after = studio.driver.as_ref().unwrap().telemetry().project_frame.load(Ordering::Relaxed);
        assert!(frame_after >= frame_before, "the engine clock never goes back");
    }

    #[test]
    fn without_playback_edits_take_the_normal_path() {
        let mut studio = Studio::with_sample_rate(48_000);
        assert!(!studio.live_rebuild(), "nothing is playing");
        studio.playing = true;
        assert!(!studio.live_rebuild(), "no stream: fall back to a restart");
        studio.playing = false;
        assert!(!studio.live_swap_pending);
    }
}
