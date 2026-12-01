// Track meters fed by the engine's per-node block peaks (EngineTelemetry::
// node_peaks). A track's level is the loudest of the graph nodes it owns, so a
// meter only moves when that track really produces output. Nothing is simulated.

impl Studio {
    /// Graph nodes whose post-fader output belongs to `track`.
    fn track_meter_nodes(track: &daw_core::Track) -> Vec<u32> {
        let mut nodes = Vec::new();
        match track.kind {
            TrackKind::Midi => {
                nodes.extend(Self::track_midi_node(track.id).ok());
                nodes.extend(Self::live_audio_bus_node(track.id).ok());
                for clip in track.session_slots.values() {
                    nodes.extend(Self::track_midi_node(clip.id).ok());
                }
            }
            TrackKind::Group => nodes.extend(Self::group_node(track.id).ok()),
            _ => {
                nodes.extend(Self::track_audio_node(track.id).ok());
                for clip in track.session_slots.values() {
                    nodes.extend(Self::clip_audio_node(clip.id).ok());
                }
            }
        }
        nodes
    }

    /// Read the latest block peaks and advance every track meter's ballistics.
    fn update_track_meters(&mut self, dt: f32) {
        let peaks: HashMap<u32, f32> = self
            .driver
            .as_ref()
            .map(|driver| driver.telemetry().node_peaks.iter().collect())
            .unwrap_or_default();
        let live = self.driver.is_some();
        let mut active = false;
        for track in &self.project.tracks {
            let level = if live {
                Self::track_meter_nodes(track)
                    .iter()
                    .filter_map(|node| peaks.get(node))
                    .fold(0.0_f32, |loudest, peak| loudest.max(*peak))
            } else {
                0.0
            };
            let meter = self.track_meters.entry(track.id).or_default();
            meter.update(eg_meter_position(level), dt);
            active |= !meter.is_idle();
        }
        let tracks = &self.project.tracks;
        self.track_meters
            .retain(|id, _| tracks.iter().any(|track| track.id == *id));
        if active {
            self.meters_need_repaint = true;
        }
    }

    #[cfg(test)]
    fn track_meter(&self, track_id: u64) -> EgMeter {
        self.track_meters.get(&track_id).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod track_meter_tests {
    use super::*;

    #[test]
    fn audio_tracks_meter_their_track_node_and_groups_their_bus() {
        let mut studio = Studio::with_sample_rate(44_100);
        let midi = studio
            .project
            .tracks
            .iter()
            .find(|track| track.kind == TrackKind::Midi)
            .cloned()
            .expect("demo project has a MIDI track");
        let nodes = Studio::track_meter_nodes(&midi);
        assert!(nodes.contains(&Studio::track_midi_node(midi.id).unwrap()));

        studio.add_audio_track();
        let audio = studio.project.tracks.last().unwrap().clone();
        assert_eq!(
            Studio::track_meter_nodes(&audio),
            vec![Studio::track_audio_node(audio.id).unwrap()],
            "an audio track meters its one Arrangement node"
        );

        // Without a running driver every meter stays at rest.
        studio.update_track_meters(1.0 / 60.0);
        assert!(studio.track_meter(midi.id).is_idle());
    }
}
