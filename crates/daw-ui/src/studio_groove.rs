// Groove and swing controls: the SWING block in the top bar, the per-clip
// GROOVE section of the piano roll and COMMIT GROOVE. The timing itself lives
// in daw_core::groove and is applied when playback, Session voices and export
// are compiled, so stored notes stay where the user drew them.
use daw_core::{ClipGroove, GrooveGrid, GroovePlan, GrooveTemplate};

/// Knob position (0..1) for a swing percentage (50..75).
fn swing_to_knob(percent: f32) -> f32 {
    ((percent - daw_core::groove::SWING_STRAIGHT)
        / (daw_core::groove::SWING_MAX - daw_core::groove::SWING_STRAIGHT))
        .clamp(0.0, 1.0)
}

/// Swing percentage for a knob position, in steps of 0.5%.
fn knob_to_swing(value: f32) -> f32 {
    let raw = daw_core::groove::SWING_STRAIGHT
        + value.clamp(0.0, 1.0) * (daw_core::groove::SWING_MAX - daw_core::groove::SWING_STRAIGHT);
    (raw * 2.0).round() / 2.0
}

/// Starting amount when a template is first picked for a clip.
fn default_template_amount(template: GrooveTemplate) -> f32 {
    match template {
        GrooveTemplate::Swing8 | GrooveTemplate::Swing16 | GrooveTemplate::Humanize => 50.0,
        _ => 100.0,
    }
}

impl Studio {
    /// The groove a clip plays with, or None for exactly-as-stored timing.
    fn clip_groove_plan(&self, clip: &Clip) -> Option<GroovePlan> {
        GroovePlan::resolve(&self.project.groove, clip.groove.as_ref())
    }

    /// Song-grid position the clip's groove is measured from: Session clips
    /// swing on their own bar grid, Arrangement clips on the song's.
    fn groove_origin(&self, clip_id: u64) -> i64 {
        self.project
            .tracks
            .iter()
            .find_map(|track| track.clips.iter().find(|clip| clip.id == clip_id))
            .map_or(0, |clip| clip.start.ticks())
    }

    /// Played (start, end) of every note in clip ticks, by note index, when
    /// the groove moves it. Used for the piano roll's ghost markers.
    fn groove_ghosts(&self, clip: &Clip) -> Vec<Option<(i64, i64)>> {
        let ClipKind::Midi(midi) = &clip.kind else {
            return Vec::new();
        };
        let mut ghosts = vec![None; midi.notes.len()];
        let Some(plan) = self.clip_groove_plan(clip) else {
            return ghosts;
        };
        for played in daw_core::groove_clip_notes(
            &midi.notes,
            clip.duration.ticks(),
            self.groove_origin(clip.id),
            Some(&plan),
            &self.project.tempo_map,
        ) {
            if played.start != midi.notes[played.index].start.ticks() {
                ghosts[played.index] = Some((played.start, played.end));
            }
        }
        ghosts
    }

    /// Make a groove edit audible now. Arrangement re-chases the running
    /// schedule without a gap; Session rebuilds its voices.
    fn groove_changed(&mut self) {
        self.dirty = true;
        if !self.playing {
            return;
        }
        if self.playback_view == View::Arrangement {
            self.refresh_arrangement_schedule();
        } else if self.recorder.is_none() && self.midi_take.is_none() {
            self.restart_for_edit();
        }
    }

    /// SWING knob, readout and grid key for the top bar's second row.
    fn groove_transport(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        let swing = self.project.groove.swing();
        let straight = self.project.groove.is_straight();
        ui.label(egui::RichText::new("SWING").font(eg_mono(9.5)).color(EG_ASH))
            .on_hover_text("Project swing for every MIDI clip that follows PROJECT groove.");
        let mut knob = swing_to_knob(swing);
        let response = eg_knob(ui, &mut knob, 28.0, false)
            .on_hover_cursor(egui::CursorIcon::ResizeVertical)
            .on_hover_text("SWING: drag up to delay every second 1/16 or 1/8 note. 50% is straight, 66% is a triplet feel. Double-click resets.");
        if response.changed() {
            self.project.groove.swing_percent = knob_to_swing(knob);
            self.dirty = true;
        }
        if response.double_clicked() {
            self.project.groove.swing_percent = daw_core::groove::SWING_STRAIGHT;
            self.groove_changed();
        } else if response.drag_stopped() {
            self.groove_changed();
        }
        let (rect, readout) = ui.allocate_exact_size(Vec2::new(54.0, 22.0), Sense::hover());
        let painter = ui.painter_at(rect);
        eg_lcd_backdrop(&painter, rect);
        let color = if straight { EG_EMBER.gamma_multiply(0.5) } else { EG_EMBER };
        let shown = self.project.groove.swing();
        let digits = eg_dot_matrix(&painter, rect.left_top() + Vec2::new(7.0, 4.0),
            &format!("{:02}", shown.round() as i32), 2.0, color, !straight);
        painter.text(Pos2::new(digits.right() + 3.0, digits.bottom() + 1.0), egui::Align2::LEFT_BOTTOM,
            "%", eg_mono(10.0), color);
        eg_scanlines(&painter, rect);
        readout.on_hover_text(if straight {
            "Swing is off: 50% is straight timing."
        } else {
            "Project swing: every second grid note is delayed. 66% is a triplet feel."
        });
        let grid = self.project.groove.grid;
        if eg_key(ui, "swing_grid", Vec2::new(44.0, 22.0), grid.label(), grid == GrooveGrid::Eighth,
            EgKeyStyle::Toggle)
            .on_hover_text("Swing grid: switch between swinging 1/16 notes and 1/8 notes.").clicked() {
            self.project.groove.grid = match grid {
                GrooveGrid::Eighth => GrooveGrid::Sixteenth,
                GrooveGrid::Sixteenth => GrooveGrid::Eighth,
            };
            self.groove_changed();
        }
    }

    /// Per-clip GROOVE section in the piano roll toolbar.
    fn clip_groove_section(&mut self, ui: &mut egui::Ui, clip: &Clip) {
        let current = clip.groove;
        ui.label(egui::RichText::new("GROOVE").font(eg_mono(9.0)).color(EG_ASH));
        let selected = current.map_or("PROJECT", |g| g.template.label());
        let mut pick: Option<Option<GrooveTemplate>> = None;
        egui::ComboBox::from_id_salt(("clip_groove", clip.id))
            .selected_text(egui::RichText::new(selected).font(eg_mono(11.0)))
            .width(92.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(current.is_none(), "PROJECT")
                    .on_hover_text("Follow the project SWING knob in the top bar.").clicked() {
                    pick = Some(None);
                }
                for template in GrooveTemplate::ALL {
                    let on = current.is_some_and(|g| g.template == template);
                    if ui.selectable_label(on, template.label())
                        .on_hover_text(template.description()).clicked() {
                        pick = Some(Some(template));
                    }
                }
            })
            .response
            .on_hover_text("Groove template for this clip. PROJECT follows the top-bar swing; any other choice overrides it.");
        let mut changed = None;
        let mut commit_now = false;
        if let Some(choice) = pick && choice != current.map(|g| g.template) {
            changed = Some(choice.map(|template| {
                ClipGroove::new(template, default_template_amount(template), clip.id as u32)
            }));
        }
        if let Some(groove) = current.filter(|g| g.template != GrooveTemplate::Straight) {
            let mut amount = groove.amount_percent.clamp(0.0, 100.0) / 100.0;
            let response = eg_knob(ui, &mut amount, 28.0, false)
                .on_hover_cursor(egui::CursorIcon::ResizeVertical)
                .on_hover_text("Groove amount for this clip: drag up for more. Double-click resets to the default.");
            let mut next = groove;
            if response.changed() {
                next.amount_percent = (amount * 100.0).round();
            }
            if response.double_clicked() {
                next.amount_percent = default_template_amount(groove.template);
            }
            if next != groove {
                self.set_clip_groove(clip.id, Some(next), false);
            }
            if response.drag_stopped() || response.double_clicked() {
                self.groove_changed();
            }
            let readout = match groove.template {
                GrooveTemplate::Swing8 | GrooveTemplate::Swing16 =>
                    format!("{:.0}% = SWING {:.0}%", next.amount_percent, next.swing_equivalent()),
                GrooveTemplate::Humanize => format!("{:.0}% ±{:.0} MS",
                    next.amount_percent,
                    daw_core::groove::HUMANIZE_MAX_MS * next.amount_percent / 100.0),
                _ => format!("{:.0}%", next.amount_percent),
            };
            ui.label(egui::RichText::new(readout).font(eg_mono(10.5)).color(EG_EMBER))
                .on_hover_text("How strongly this clip's groove template is applied.");
            if groove.template == GrooveTemplate::Humanize
                && eg_key(ui, "groove_seed", Vec2::new(64.0, 24.0), &format!("SEED {}", groove.seed % 1000),
                    false, EgKeyStyle::Toggle)
                    .on_hover_text("Roll a new humanize seed. The same seed always plays the same timing.")
                    .clicked() {
                changed = Some(Some(ClipGroove { seed: groove.seed.wrapping_add(1), ..groove }));
            }
        } else if current.is_none() {
            let swing = self.project.groove.swing();
            ui.label(egui::RichText::new(if self.project.groove.is_straight() {
                "STRAIGHT".to_owned()
            } else {
                format!("SWING {swing:.0}% {}", self.project.groove.grid.label())
            }).font(eg_mono(10.5)).color(EG_ASH))
                .on_hover_text("This clip follows the project swing from the top bar.");
        }
        let can_commit = self.clip_groove_plan(clip).is_some()
            && matches!(&clip.kind, ClipKind::Midi(midi) if !midi.notes.is_empty());
        ui.add_enabled_ui(can_commit, |ui| {
            if eg_key(ui, "groove_commit", Vec2::new(112.0, 24.0), "COMMIT GROOVE", false,
                EgKeyStyle::Toggle)
                .on_hover_text("Write the groove into the notes and set this clip to STRAIGHT so it is not applied twice. Ctrl+Z undoes it.")
                .clicked() {
                commit_now = true;
            }
        });
        if let Some(groove) = changed {
            self.set_clip_groove(clip.id, groove, true);
        }
        if commit_now {
            self.commit_clip_groove(clip.id);
        }
    }

    fn set_clip_groove(&mut self, clip_id: u64, groove: Option<ClipGroove>, apply: bool) {
        let Some(target) = self.project.tracks.iter_mut()
            .flat_map(|track| track.all_clips_mut())
            .find(|clip| clip.id == clip_id) else { return };
        if target.groove == groove {
            return;
        }
        target.groove = groove;
        self.dirty = true;
        if apply {
            self.groove_changed();
        }
    }

    /// COMMIT GROOVE: move the stored notes to where they play, then set the
    /// clip to STRAIGHT. One undo step through the project history.
    fn commit_clip_groove(&mut self, clip_id: u64) -> bool {
        let origin = self.groove_origin(clip_id);
        let tempo = self.project.tempo_map.clone();
        let project_groove = self.project.groove;
        let Some(clip) = self.project.tracks.iter_mut()
            .flat_map(|track| track.all_clips_mut())
            .find(|clip| clip.id == clip_id) else { return false };
        let Some(plan) = GroovePlan::resolve(&project_groove, clip.groove.as_ref()) else {
            return false;
        };
        let duration = clip.duration.ticks();
        let ClipKind::Midi(midi) = &mut clip.kind else { return false };
        midi.notes = daw_core::commit_groove(&midi.notes, duration, origin, &plan, &tempo);
        clip.groove = Some(ClipGroove::new(GrooveTemplate::Straight, 100.0, 0));
        self.dirty = true;
        self.groove_changed();
        true
    }
}

#[cfg(test)]
mod groove_ui_tests {
    use super::*;

    fn hat_clip(id: u64, start: i64) -> Clip {
        Clip {
            id,
            start: MusicalTime::from_ticks(start),
            duration: MusicalTime::from_ticks(4 * PPQ),
            kind: ClipKind::Midi(MidiClip {
                notes: (0..16).map(|i| MidiNote {
                    pitch: 42,
                    start: MusicalTime::from_ticks(i * PPQ / 4),
                    duration: MusicalTime::from_ticks(PPQ / 8),
                    velocity: 100,
                    muted: false,
                }).collect(),
                ..Default::default()
            }),
            scale_override: None,
            groove: None,
        }
    }

    fn studio_with_hats() -> Studio {
        let mut studio = Studio::with_sample_rate(48_000);
        studio.view = View::Arrangement;
        studio.project.tracks.retain(|track| track.kind != TrackKind::Midi);
        let mut track = Track::new(77, "HATS", TrackKind::Midi);
        track.clips.push(hat_clip(78, 0));
        studio.project.tracks.push(track);
        studio
    }

    fn note_on_frames(events: &[(u64, EngineCommand)]) -> Vec<u64> {
        events.iter().filter_map(|(frame, command)|
            matches!(command, EngineCommand::NoteOn { .. }).then_some(*frame)).collect()
    }

    #[test]
    fn swing_knob_scale_round_trips() {
        assert_eq!(knob_to_swing(0.0), 50.0);
        assert_eq!(knob_to_swing(1.0), 75.0);
        assert_eq!(knob_to_swing(swing_to_knob(60.0)), 60.0);
        assert_eq!(knob_to_swing(swing_to_knob(66.0)), 66.0);
    }

    #[test]
    fn arrangement_swing_moves_off_beats_and_keeps_pairs() {
        let mut studio = studio_with_hats();
        let straight = studio.compiled_midi_events();
        studio.project.groove.swing_percent = 60.0;
        let swung = studio.compiled_midi_events();
        assert_eq!(straight.len(), swung.len(), "no dropped or doubled notes");
        let (a, b) = (note_on_frames(&straight), note_on_frames(&swung));
        let step = studio.tick_to_frame(PPQ / 4);
        for (i, (s, w)) in a.iter().zip(&b).enumerate() {
            if i % 2 == 0 {
                assert_eq!(s, w);
            } else {
                assert!(w > s && w - s <= step / 5 + 1, "{i}: {s} -> {w}");
            }
        }
    }

    #[test]
    fn per_clip_override_wins_and_commit_writes_played_timing() {
        let mut studio = studio_with_hats();
        studio.project.groove.swing_percent = 70.0;
        studio.set_clip_groove(78, Some(ClipGroove::new(GrooveTemplate::Straight, 100.0, 0)), false);
        let straight_frames = note_on_frames(&studio.compiled_midi_events());
        studio.project.groove.swing_percent = 50.0;
        assert_eq!(straight_frames, note_on_frames(&studio.compiled_midi_events()));

        studio.set_clip_groove(78, Some(ClipGroove::new(GrooveTemplate::Swing16, 40.0, 0)), false);
        let played = studio.compiled_midi_events();
        assert!(studio.commit_clip_groove(78));
        let after = studio.compiled_midi_events();
        assert_eq!(note_on_frames(&played), note_on_frames(&after), "commit keeps the sound");
        let clip = studio.project.tracks.iter().flat_map(|t| t.clips.iter())
            .find(|c| c.id == 78).unwrap();
        assert_eq!(clip.groove.map(|g| g.template), Some(GrooveTemplate::Straight));
        let ClipKind::Midi(midi) = &clip.kind else { unreachable!() };
        assert_ne!(midi.notes[1].start.ticks(), PPQ / 4, "the off-beat moved");
    }

    #[test]
    fn export_render_uses_the_same_swung_events_as_playback() {
        // Export and playback both play compiled_arrangement_schedule, which
        // is built from compiled_midi_events: the swung notes must be in it.
        let mut studio = studio_with_hats();
        studio.project.groove.swing_percent = 62.0;
        let schedule = studio.compiled_arrangement_schedule();
        let ons: Vec<u64> = schedule.events().iter().filter_map(|(frame, command)|
            matches!(command, EngineCommand::NoteOn { .. }).then_some(*frame)).collect();
        assert_eq!(ons, note_on_frames(&studio.compiled_midi_events()));
    }

    #[test]
    fn exported_drum_rack_hit_lands_on_the_swung_off_beat() {
        let first_sound = |swing: f32| {
            let mut studio = Studio::with_sample_rate(48_000);
            studio.view = View::Arrangement;
            studio.load_native_device(None, DRUM_RACK_BANK);
            studio.project.groove.swing_percent = swing;
            studio.project.tempo_map = daw_core::TempoMap::new(Tempo::from_bpm(120.0).unwrap());
            let track_id = studio.selected_track.unwrap();
            let track = studio.project.track_mut(track_id).unwrap();
            track.solo = true;
            track.clips[0].start = MusicalTime::ZERO;
            let ClipKind::Midi(midi) = &mut track.clips[0].kind else { panic!("midi clip") };
            midi.notes.clear();
            midi.notes.push(MidiNote {
                pitch: 36,
                velocity: 120,
                muted: false,
                start: MusicalTime::from_ticks(PPQ / 4),
                duration: MusicalTime::from_ticks(PPQ / 8),
            });
            let graph = studio.compiled_graph_with_live(false).unwrap();
            let schedule = studio.compiled_arrangement_schedule();
            let file = std::env::temp_dir()
                .join(format!("rusty-swing-export-{}-{swing}.wav", std::process::id()));
            render_mix_to_wav(graph, &schedule, 24_000, &file, 48_000).unwrap();
            let samples: Vec<f32> = hound::WavReader::open(&file).unwrap()
                .into_samples::<f32>().map(Result::unwrap).collect();
            let _ = fs::remove_file(file);
            samples.iter().position(|x| x.abs() > 1e-4).map(|i| (i / 2) as u64)
        };
        let straight = first_sound(50.0).expect("straight hit is audible");
        let swung = first_sound(60.0).expect("swung hit is audible");
        // 120 BPM at 48 kHz: a 1/16 is 6000 frames; 60% swing moves it 1/5.
        assert!(straight.abs_diff(6000) <= 2, "{straight}");
        assert!(swung.abs_diff(7200) <= 2, "{swung}");
    }

    #[test]
    fn swung_loop_wrap_never_double_triggers_or_drops_a_hat() {
        let mut studio = studio_with_hats();
        // Legato hats: each lasts a full 1/16, so swing must shorten them.
        for track in &mut studio.project.tracks {
            for clip in &mut track.clips {
                if let ClipKind::Midi(midi) = &mut clip.kind {
                    for note in &mut midi.notes {
                        note.duration = MusicalTime::from_ticks(PPQ / 4);
                    }
                }
            }
        }
        studio.project.groove.swing_percent = 66.0;
        let schedule = studio.compiled_arrangement_schedule();
        let bar = studio.tick_to_frame(4 * PPQ);
        // Walk three laps the way the engine drives the sequencer: at each
        // wrap release what is held, chase the loop start, then dispatch.
        let mut sequencer = ArrangementSequencer::new(&schedule);
        let mut held = false;
        let mut ons = 0;
        let mut apply = |command: EngineCommand| match command {
            EngineCommand::NoteOn { .. } => {
                assert!(!held, "double trigger");
                held = true;
                ons += 1;
            }
            EngineCommand::NoteOff { .. } => held = false,
            _ => {}
        };
        for _lap in 0..3 {
            sequencer.release_all(&mut apply);
            sequencer.chase(0, &mut apply);
            for frame in 0..bar {
                sequencer.dispatch_until(frame, &mut apply);
            }
        }
        assert_eq!(ons, 48, "16 hats in each of three laps");
    }

    #[test]
    fn ghosts_mark_only_moved_notes() {
        let mut studio = studio_with_hats();
        let clip = hat_clip(78, 0);
        assert!(studio.groove_ghosts(&clip).iter().all(Option::is_none));
        studio.project.groove.swing_percent = 66.0;
        let ghosts = studio.groove_ghosts(&clip);
        assert!(ghosts.iter().step_by(2).all(Option::is_none));
        assert!(ghosts.iter().skip(1).step_by(2).all(Option::is_some));
    }

    #[test]
    fn old_projects_load_with_groove_off() {
        let mut project = Project::new("old", Tempo::from_bpm(120.0).unwrap());
        let mut track = Track::new(1, "MIDI", TrackKind::Midi);
        track.clips.push(hat_clip(2, 0));
        project.tracks.push(track);
        let json = serde_json::to_string(&project).unwrap();
        assert!(!json.contains("groove"), "default groove is not written");
        let loaded: Project = serde_json::from_str(&json).unwrap();
        assert!(loaded.groove.is_straight());
        assert!(loaded.tracks[0].clips[0].groove.is_none());
        let mut swung = loaded.clone();
        swung.groove.swing_percent = 58.0;
        swung.tracks[0].clips[0].groove = Some(ClipGroove::new(GrooveTemplate::Humanize, 30.0, 9));
        let back: Project = serde_json::from_str(&serde_json::to_string(&swung).unwrap()).unwrap();
        assert_eq!(back, swung);
    }
}
