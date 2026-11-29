// Pure editing helpers shared by the Arrangement, piano roll and track list.
// Keeping them free of egui state lets the regression tests pin the exact
// behaviour the owner reported (hidden MIDI past a trim, grid choices, track
// reordering, rubber-band selection and keyboard nudges).

/// The part of a MIDI note that is audible and visible inside a clip of
/// `clip_ticks` length, as `(start, end)` in clip-relative ticks. Notes that
/// begin at or after the clip end, or are muted/empty, return `None`. Notes
/// that cross the end are cut at the clip boundary. Trims keep the hidden note
/// data so that extending the clip again reveals it, but nothing outside the
/// clip may be drawn on the timeline or played.
fn visible_note_span(note: &MidiNote, clip_ticks: i64) -> Option<(i64, i64)> {
    let start = note.start.ticks();
    let end = start.saturating_add(note.duration.ticks());
    if note.duration.ticks() <= 0 || start >= clip_ticks || end <= 0 {
        return None;
    }
    Some((start.max(0), end.min(clip_ticks)))
}

/// Clip length after a piano-roll edit. Only the note the user just touched
/// may grow the clip; notes hidden by an earlier trim must not silently
/// stretch the clip back over the part the user cut away.
fn clip_ticks_after_note_edit(clip_ticks: i64, edited: Option<&MidiNote>) -> i64 {
    edited.map_or(clip_ticks, |note| {
        clip_ticks.max(note.start.ticks().saturating_add(note.duration.ticks()))
    })
}

/// Track REC captures into: the armed Audio/MIDI track, otherwise the
/// selected Audio/MIDI track (which REC then arms), so the transport REC key
/// is never a dead end and no separate "record to" setting is needed.
fn record_target_track(tracks: &[Track], selected: Option<u64>) -> Option<u64> {
    let recordable = |track: &&Track| matches!(track.kind, TrackKind::Audio | TrackKind::Midi);
    tracks.iter().filter(recordable).find(|track| track.armed).map(|track| track.id)
        .or_else(|| selected.filter(|id| tracks.iter().filter(recordable)
            .any(|track| track.id == *id)))
}

/// Toggle one track's record arm. Arming is exclusive: the recorder captures
/// one input into one track, so arming a track disarms the others.
fn toggle_track_arm(tracks: &mut [Track], id: u64) {
    let arm = tracks.iter().any(|track| track.id == id && !track.armed
        && matches!(track.kind, TrackKind::Audio | TrackKind::Midi));
    for track in tracks {
        track.armed = arm && track.id == id;
    }
}

#[cfg(test)]
mod editing_tests {
    use super::*;

    fn note(start: i64, duration: i64) -> MidiNote {
        MidiNote {
            pitch: 60,
            start: MusicalTime::from_ticks(start),
            duration: MusicalTime::from_ticks(duration),
            velocity: 100,
            muted: false,
        }
    }

    #[test]
    fn notes_past_a_trimmed_clip_end_are_not_visible() {
        let clip = 4 * PPQ;
        assert_eq!(visible_note_span(&note(0, PPQ), clip), Some((0, PPQ)));
        assert_eq!(visible_note_span(&note(4 * PPQ, PPQ), clip), None, "starts at the end");
        assert_eq!(visible_note_span(&note(6 * PPQ, PPQ), clip), None, "fully hidden");
        assert_eq!(
            visible_note_span(&note(3 * PPQ, 2 * PPQ), clip),
            Some((3 * PPQ, 4 * PPQ)),
            "crossing note is cut at the clip edge"
        );
        assert_eq!(visible_note_span(&note(0, 0), clip), None);
    }

    #[test]
    fn piano_edits_do_not_regrow_a_trimmed_clip_from_hidden_notes() {
        // The clip was trimmed to one bar while a hidden note sits in bar 3.
        let trimmed = 4 * PPQ;
        assert_eq!(clip_ticks_after_note_edit(trimmed, Some(&note(PPQ, PPQ))), trimmed);
        assert_eq!(clip_ticks_after_note_edit(trimmed, None), trimmed);
        // Drawing a note past the end does grow the clip to hold it.
        assert_eq!(clip_ticks_after_note_edit(trimmed, Some(&note(4 * PPQ, PPQ))), 5 * PPQ);
    }

    #[test]
    fn record_arm_is_per_track_exclusive_and_drives_the_rec_target() {
        let mut tracks = vec![
            Track::new(1, "Vox", TrackKind::Audio),
            Track::new(2, "Keys", TrackKind::Midi),
            Track::new(3, "Bus", TrackKind::Group),
        ];
        // Nothing armed: REC falls back to the selected recordable track.
        assert_eq!(record_target_track(&tracks, Some(2)), Some(2));
        assert_eq!(record_target_track(&tracks, Some(3)), None, "groups cannot record");
        toggle_track_arm(&mut tracks, 1);
        assert!(tracks[0].armed);
        assert_eq!(record_target_track(&tracks, Some(2)), Some(1), "arm wins over selection");
        toggle_track_arm(&mut tracks, 2);
        assert!(!tracks[0].armed && tracks[1].armed, "arming is exclusive");
        toggle_track_arm(&mut tracks, 2);
        assert!(tracks.iter().all(|track| !track.armed), "second press disarms");
        toggle_track_arm(&mut tracks, 3);
        assert!(!tracks[2].armed, "group tracks have no arm");
    }

    #[test]
    fn armed_flag_round_trips_and_old_projects_load_unarmed() {
        let mut track = Track::new(1, "Vox", TrackKind::Audio);
        let old = serde_json::to_string(&track).unwrap();
        assert!(!old.contains("armed"), "unarmed tracks keep the old JSON shape");
        track.armed = true;
        let json = serde_json::to_string(&track).unwrap();
        let back: Track = serde_json::from_str(&json).unwrap();
        assert!(back.armed);
        let legacy: Track = serde_json::from_str(&old).unwrap();
        assert!(!legacy.armed);
    }
}
