// SPDX-License-Identifier: GPL-3.0-or-later
// Sends, return channels and the master chain (launch 06).
//
// Returns are `TrackKind::Return` tracks: bus nodes like groups, routed to
// the master, kept below every other track. Every Audio, MIDI and group
// channel gets a route to every return when the graph compiles, silent until
// its send knob is turned, so a knob move is a ramped `SetRouteGain` and
// never a recompile. A pre-fader send changes the route's shape (it taps the
// post-effects, pre-fader signal) and so rebuilds, keeping node state.
//
// The master is `Project.master`: a fader and a built-in effect chain on the
// master node, before the output clamp. Selecting the MASTER strip shows that
// chain in the CHANNEL tab.

/// One route of the playing graph that mixer controls move live.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LiveRoute {
    from: u32,
    to: u32,
    /// `(track, return)` for a send; `None` for a channel's direct path to
    /// the master (cut while only a return is soloed).
    send: Option<(u64, u64)>,
    /// The gain the graph has now: compiled, or last sent.
    gain: f32,
}

/// Audio, MIDI and group channels send; returns and the master never do, so
/// sends cannot loop.
fn sends_to_returns(kind: TrackKind) -> bool {
    matches!(kind, TrackKind::Audio | TrackKind::Midi | TrackKind::Group)
}

/// Bottom of the send knob, shown as -INF: the send is off.
const SEND_OFF_DB: f32 = -60.0;

/// Send level (linear 0..=1) as the knob's dB value.
fn send_db(level: f32) -> f32 {
    if level.is_finite() && level > 0.0 {
        (20.0 * level.log10()).clamp(SEND_OFF_DB, 0.0)
    } else {
        SEND_OFF_DB
    }
}

/// The knob's dB value as a linear send level; the bottom is off.
fn send_level(db: f32) -> f32 {
    if !db.is_finite() || db <= SEND_OFF_DB + 0.05 {
        0.0
    } else {
        10_f32.powf(db.min(0.0) / 20.0)
    }
}

/// Short knob label of a return: "A" for "A Return", else its number.
fn return_letter(name: &str, index: usize) -> String {
    match name.split_once(' ') {
        Some((letter, "Return")) if letter.chars().count() == 1 => letter.to_uppercase(),
        _ => format!("{}", index + 1),
    }
}

impl Studio {
    /// Gain of the graph route from `node` (one of `track`'s nodes) to the
    /// node of return `return_id`.
    fn send_route_gain(project: &Project, track: &Track, return_id: u64, node: u32) -> f32 {
        let Some(send) = track.sends.iter().find(|send| send.return_id == return_id) else {
            return 0.0;
        };
        // An audio track's input monitor is gated by arm at its fader. A
        // pre-fader send taps before that, so the arm gate applies here.
        if send.pre_fader
            && track.kind == TrackKind::Audio
            && !track.armed
            && Self::monitor_node(track.id).ok() == Some(node)
        {
            return 0.0;
        }
        project.send_gain(track, send)
    }

    /// Bring the playing graph's master fader, send routes and solo cuts in
    /// line with the project. Sends only the route gains that changed; each
    /// glides (at most 0.1 dB per sample), nothing recompiles.
    fn push_mixer_routes(&mut self) {
        let cut = self.project.direct_outputs_cut();
        let mut commands = Vec::new();
        for route in &mut self.live_routes {
            let wanted = match route.send {
                Some((track_id, return_id)) => self
                    .project
                    .tracks
                    .iter()
                    .find(|track| track.id == track_id)
                    .map_or(0.0, |track| {
                        Self::send_route_gain(&self.project, track, return_id, route.from)
                    }),
                None if cut => 0.0,
                None => 1.0,
            };
            if wanted != route.gain {
                route.gain = wanted;
                commands.push(EngineCommand::SetRouteGain {
                    from: route.from,
                    to: route.to,
                    gain: wanted,
                });
            }
        }
        let master = master_gain(&self.project.master);
        let Some(driver) = self.driver.as_mut() else {
            return;
        };
        let _ = driver.controller().immediate(EngineCommand::RampGain {
            node: MASTER_ID,
            target_gain: master,
            duration_frames: 128,
        });
        for command in commands {
            let _ = driver.controller().immediate(command);
        }
    }

    /// Set one send. Live: no recompile, the route glides to the new level.
    fn set_send_level(&mut self, track_id: u64, return_id: u64, level: f32) {
        let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
        let Some(track) = self.project.track_mut(track_id) else {
            return;
        };
        if !sends_to_returns(track.kind) {
            return;
        }
        match track.sends.iter().position(|send| send.return_id == return_id) {
            // An off post-fader send is no send at all.
            Some(index) if level == 0.0 && !track.sends[index].pre_fader => {
                track.sends.remove(index);
            }
            Some(index) => track.sends[index].level = level,
            None if level > 0.0 => track.sends.push(daw_core::TrackSend::post_fader(return_id, level)),
            None => return,
        }
        self.dirty = true;
        self.push_mixer_routes();
    }

    /// Switch one send between post-fader and pre-fader. The route changes
    /// shape, so the graph rebuilds (other nodes keep their state).
    fn toggle_send_pre_fader(&mut self, track_id: u64, return_id: u64) {
        let Some(track) = self.project.track_mut(track_id) else {
            return;
        };
        if !sends_to_returns(track.kind) {
            return;
        }
        match track.sends.iter().position(|send| send.return_id == return_id) {
            Some(index) => {
                let send = &mut track.sends[index];
                send.pre_fader = !send.pre_fader;
                if !send.pre_fader && send.level == 0.0 {
                    track.sends.remove(index);
                }
            }
            None => track.sends.push(daw_core::TrackSend {
                return_id,
                level: 0.0,
                pre_fader: true,
            }),
        }
        self.dirty = true;
        self.restart_for_edit();
    }

    /// Mixer header and track menus: a new return below every track, with
    /// VOCAL REVERB fully wet, selected so its chain shows at once.
    fn add_return_track(&mut self) {
        if self.recorder.is_some() || self.midi_take.is_some() {
            self.status = "Finish the take before adding a return".into();
            return;
        }
        if self.project.tracks.len() >= MAX_TRACKS {
            self.error = Some(format!("Maximum {MAX_TRACKS} tracks and groups"));
            return;
        }
        let Some(name) = self.project.next_return_name() else {
            self.status = format!("A project has at most {} returns", daw_core::MAX_RETURNS);
            return;
        };
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        let mut channel = Track::new(id, name.clone(), TrackKind::Return);
        let mut reverb = BuiltinEffect::new(BuiltinEffectKind::VocalReverb);
        reverb.wet = 1.0;
        channel.effects.push(reverb);
        self.project.tracks.push(channel);
        self.project.keep_returns_last();
        self.selected_track = Some(id);
        self.selected_tracks = vec![id];
        self.master_focus = None;
        self.dirty = true;
        self.status = format!("Added {name}. Turn a channel's send knob to feed it.");
        self.restart_for_edit();
    }

    /// The MASTER strip was clicked: its chain shows in the CHANNEL tab.
    fn select_master(&mut self) {
        self.master_focus = Some(self.selected_track);
        self.detail = Detail::Channel;
        self.status = "Master: channel".into();
    }

    fn master_selected(&self) -> bool {
        self.master_focus.is_some()
    }

    /// Whose effect chain the CHANNEL tab and Library clicks act on.
    fn chain_owner(&self) -> Option<u64> {
        if self.master_selected() {
            Some(MASTER_CHANNEL_KEY)
        } else {
            self.selected_track
        }
    }

    /// Built-in effects of a track, or of the master for `MASTER_CHANNEL_KEY`.
    fn effect_chain(&self, owner: u64) -> Option<&Vec<BuiltinEffect>> {
        if owner == MASTER_CHANNEL_KEY {
            Some(&self.project.master.effects)
        } else {
            self.project
                .tracks
                .iter()
                .find(|track| track.id == owner)
                .map(|track| &track.effects)
        }
    }

    fn effect_chain_mut(&mut self, owner: u64) -> Option<&mut Vec<BuiltinEffect>> {
        if owner == MASTER_CHANNEL_KEY {
            Some(&mut self.project.master.effects)
        } else {
            self.project.track_mut(owner).map(|track| &mut track.effects)
        }
    }

    /// A Library item dropped on the MASTER strip or the master's CHANNEL tab.
    fn apply_master_drop(&mut self, item: LibraryItem) {
        if self.recorder.is_some() || self.midi_take.is_some() {
            self.status = "Finish the take before changing devices".into();
            return;
        }
        match item {
            LibraryItem::Effect(kind) => {
                self.select_master();
                self.add_builtin_effect(kind);
            }
            LibraryItem::Plugin(_) => {
                self.status =
                    "The master takes built-in effects. Put plug-ins on a return or group.".into();
            }
            _ => self.status = "Drop effects onto the master".into(),
        }
    }

    /// The CHANNEL tab while the MASTER strip is selected.
    fn master_channel_panel(&mut self, ui: &mut egui::Ui) {
        let zone = ui.available_rect_before_wrap();
        if let Some(item) = library_drop_on(ui, zone, Some(TrackKind::Master)) {
            self.apply_master_drop(item);
        }
        let mut volume = self.project.master.volume;
        eg_panel_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("MASTER").font(eg_display(13.0)).color(EG_BONE));
                ui.label(
                    egui::RichText::new("STEREO OUT · EFFECTS BEFORE THE OUTPUT CLAMP")
                        .font(eg_mono(9.0))
                        .color(EG_ASH),
                );
                ui.add_space(8.0);
                if eg_device_knob(
                    ui,
                    "master-volume",
                    "LEVEL",
                    &mut volume,
                    0.0..=1.5,
                    1.0,
                    |v| format!("{:.0}%", v * 100.0),
                    "Master fader. 100% is unity gain. Double-click resets.",
                ) {
                    self.project.master.volume = volume;
                    self.dirty = true;
                    self.push_mixer_routes();
                }
            });
        });
        if self.project.master.effects.is_empty() {
            ui.add_space(6.0);
            ui.weak("Drop an effect from the Library, for example LIMITER");
        } else {
            ui.label(egui::RichText::new("↓").font(eg_mono(12.0)).color(EG_ASH));
            self.draw_effect_chain(ui);
        }
    }
}

/// Send knobs per row on a mixer strip, and the height of one row.
const SEND_KNOBS_PER_ROW: usize = 4;
const SEND_ROW_H: f32 = 44.0;

/// What a strip's send knobs asked for this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SendEdit {
    /// New linear level of the send to this return.
    Level(u64, f32),
    /// Flip this send between post-fader and pre-fader.
    TogglePre(u64),
}

/// One small knob per return (A, B, …) above a channel's fader. The knob
/// reads in dB from -INF to 0 dB; right-click switches it to pre-fader.
fn mixer_send_knobs(
    ui: &mut egui::Ui,
    track_id: u64,
    sends: &[daw_core::TrackSend],
    returns: &[(u64, String)],
) -> Option<SendEdit> {
    let mut edit = None;
    ui.label(egui::RichText::new("SENDS").font(eg_mono(8.5)).color(EG_ASH));
    for row in returns.chunks(SEND_KNOBS_PER_ROW) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (return_id, letter) in row {
                let send = sends.iter().find(|send| send.return_id == *return_id);
                let level = send.map_or(0.0, |send| send.clamped_level());
                let pre = send.is_some_and(|send| send.pre_fader);
                ui.allocate_ui_with_layout(
                    Vec2::new(26.0, SEND_ROW_H - 4.0),
                    egui::Layout::top_down(egui::Align::Center),
                    |ui| {
                        ui.set_width(26.0);
                        let db = send_db(level);
                        let mut normal = (db - SEND_OFF_DB) / -SEND_OFF_DB;
                        let response = ui
                            .push_id(("mixer-send", track_id, *return_id), |ui| {
                                eg_knob(ui, &mut normal, 22.0, false)
                            })
                            .inner;
                        if response.double_clicked() {
                            edit = Some(SendEdit::Level(*return_id, 0.0));
                        } else if response.changed() {
                            let db = SEND_OFF_DB - normal * SEND_OFF_DB;
                            edit = Some(SendEdit::Level(*return_id, send_level(db)));
                        }
                        let readout = if level > 0.0 {
                            format!("{:.1} dB", send_db(level))
                        } else {
                            "-INF (off)".to_string()
                        };
                        let response = response.help(
                            &format!("SEND {letter}"),
                            format!(
                                "{readout}, {}. Feeds return {letter}. Drag to set, double-click turns it off, right-click for pre-fader.",
                                if pre { "pre-fader" } else { "post-fader" }
                            ),
                        );
                        response.context_menu(|ui| {
                            let mut checked = pre;
                            if ui
                                .checkbox(&mut checked, "Pre-fader")
                                .help(
                                    "PRE-FADER",
                                    "Send the signal before this channel's fader, so the fader does not change the send. Mute and solo still apply.",
                                )
                                .clicked()
                            {
                                edit = Some(SendEdit::TogglePre(*return_id));
                                ui.close();
                            }
                        });
                        ui.label(
                            egui::RichText::new(if pre {
                                format!("{letter}·PRE")
                            } else {
                                letter.clone()
                            })
                            .font(eg_mono(8.0))
                            .color(if pre { EG_EMBER } else if level > 0.0 { EG_BONE } else { EG_ASH }),
                        );
                    },
                );
            }
        });
    }
    edit
}

/// The master fader as the graph applies it.
fn master_gain(master: &daw_core::MasterChannel) -> f32 {
    if master.volume.is_finite() {
        master.volume.clamp(0.0, 4.0)
    } else {
        1.0
    }
}

#[cfg(test)]
mod send_return_tests {
    use super::*;

    fn project_with_send(level: Option<f32>, volume: f32, through_group: bool) -> Project {
        let mut project = Project::new("Send test", Tempo::default());
        let mut source = Track::new(1, "Source", TrackKind::Midi);
        source.volume = volume;
        let mut return_track = Track::new(3, "A Return", TrackKind::Return);
        return_track.volume = 1.0;
        if through_group {
            source.group_id = Some(2);
            let mut group = Track::new(2, "Bus", TrackKind::Group);
            if let Some(level) = level {
                group.sends.push(daw_core::TrackSend::post_fader(3, level));
            }
            project.tracks = vec![group, source, return_track];
        } else {
            if let Some(level) = level {
                source.sends.push(daw_core::TrackSend::post_fader(3, level));
            }
            project.tracks = vec![source, return_track];
        }
        project
    }

    fn render_tone(project: Project, frames: usize) -> Vec<StereoFrame> {
        let mut studio = Studio::with_sample_rate(48_000);
        studio.project = project;
        let mut graph = studio.compiled_graph_with_live(false).unwrap();
        graph.note_on(Studio::track_midi_node(1).unwrap(), 60, 100);
        (0..frames)
            .map(|frame| graph.render_frame(frame as u64))
            .collect()
    }

    #[test]
    fn half_level_post_fader_send_adds_half_the_source_and_follows_fader() {
        let dry = render_tone(project_with_send(None, 0.4, false), 512);
        let sent = render_tone(project_with_send(Some(0.5), 0.4, false), 512);
        let quieter = render_tone(project_with_send(Some(0.5), 0.2, false), 512);
        for ((dry, sent), quieter) in dry.iter().zip(&sent).zip(&quieter).skip(1) {
            assert!((sent.left - dry.left * 1.5).abs() < 1e-6);
            assert!((sent.right - dry.right * 1.5).abs() < 1e-6);
            assert!((quieter.left - sent.left * 0.5).abs() < 1e-6);
            assert!((quieter.right - sent.right * 0.5).abs() < 1e-6);
        }
    }

    #[test]
    fn group_output_renders_before_its_return_send() {
        let dry = render_tone(project_with_send(None, 0.25, true), 512);
        let sent = render_tone(project_with_send(Some(0.5), 0.25, true), 512);
        assert!(dry.iter().any(|frame| frame.left.abs() > 0.01));
        for (dry, sent) in dry.iter().zip(&sent).skip(1) {
            assert!((sent.left - dry.left * 1.5).abs() < 1e-6);
            assert!((sent.right - dry.right * 1.5).abs() < 1e-6);
        }
    }

    #[test]
    fn native_master_limiter_holds_a_hot_track_below_its_ceiling() {
        let mut project = project_with_send(None, 4.0, false);
        let mut limiter = BuiltinEffect::new(BuiltinEffectKind::Limiter);
        limiter.beat.limiter_gain_db = 24.0;
        limiter.beat.ceiling_db = -6.0;
        project.master.effects.push(limiter);
        let rendered = render_tone(project, 8_000);
        let peak = rendered
            .iter()
            .map(|frame| frame.left.abs().max(frame.right.abs()))
            .fold(0.0, f32::max);
        let ceiling = 10_f32.powf(-6.0 / 20.0);
        assert!(peak > 0.2, "master output should remain audible: {peak}");
        assert!(peak <= ceiling + 1e-6, "{peak} exceeds {ceiling}");
    }

    #[test]
    fn reverb_return_keeps_rendering_after_the_source_stops() {
        let render_tail = |level| {
            let mut project = project_with_send(level, 0.3, false);
            let mut reverb = BuiltinEffect::new(BuiltinEffectKind::VocalReverb);
            reverb.wet = 1.0;
            reverb.decay_s = 1.5;
            project.tracks[1].effects.push(reverb);
            let mut studio = Studio::with_sample_rate(48_000);
            studio.project = project;
            let mut graph = studio.compiled_graph_with_live(false).unwrap();
            let node = Studio::track_midi_node(1).unwrap();
            graph.note_on(node, 60, 100);
            for frame in 0..4_800 {
                let _ = graph.render_frame(frame);
            }
            graph.note_off(node, 60);
            (4_800..28_800)
                .map(|frame| graph.render_frame(frame))
                .skip(9_600)
                .map(|frame| frame.left.abs().max(frame.right.abs()))
                .fold(0.0, f32::max)
        };
        let dry_tail = render_tail(None);
        let wet_tail = render_tail(Some(1.0));
        assert!(dry_tail < 1e-6, "source did not stop: {dry_tail}");
        assert!(wet_tail > 0.001, "return tail disappeared: {wet_tail}");
    }

    #[test]
    fn deleting_a_return_removes_every_send_to_it() {
        let mut studio = Studio::with_sample_rate(48_000);
        studio.project = project_with_send(Some(0.5), 0.4, false);
        studio.remove_track_confirmed(3);
        assert!(studio.project.tracks.iter().all(|track| track.sends.is_empty()));
    }

    #[test]
    fn export_matches_playback_with_a_return_and_master_chain() {
        let mut studio = Studio::with_sample_rate(48_000);
        studio.project = project_with_send(Some(0.35), 0.35, false);
        let source = studio.project.track_mut(1).unwrap();
        source.clips.push(Clip {
            id: 10,
            start: MusicalTime::ZERO,
            duration: MusicalTime::from_ticks(4 * PPQ),
            kind: ClipKind::Midi(MidiClip::new(vec![MidiNote {
                pitch: 60,
                start: MusicalTime::ZERO,
                duration: MusicalTime::from_ticks(2 * PPQ),
                velocity: 100,
                muted: false,
            }])),
            scale_override: None,
            groove: None,
        });
        let mut reverb = BuiltinEffect::new(BuiltinEffectKind::VocalReverb);
        reverb.wet = 1.0;
        reverb.decay_s = 1.0;
        studio.project.track_mut(3).unwrap().effects.push(reverb);
        let mut limiter = BuiltinEffect::new(BuiltinEffectKind::Limiter);
        limiter.beat.limiter_gain_db = 6.0;
        studio.project.master.effects.push(limiter);

        let frames = studio.tick_to_frame(4 * PPQ);
        let schedule = studio.compiled_arrangement_schedule();
        let file = std::env::temp_dir().join(format!(
            "rustie-send-export-parity-{}.wav",
            std::process::id()
        ));
        let graph = studio.compiled_graph_with_live(false).unwrap();
        render_mix_to_wav(graph, &schedule, frames, &file, 48_000).unwrap();
        let exported: Vec<f32> = hound::WavReader::open(&file)
            .unwrap()
            .into_samples::<f32>()
            .map(Result::unwrap)
            .collect();
        let _ = fs::remove_file(&file);

        let mut graph = studio.compiled_graph_with_live(false).unwrap();
        graph.set_sequencer(ArrangementSequencer::new(&schedule));
        let (mut controller, mut engine) = daw_engine::create_engine(graph);
        controller
            .immediate(EngineCommand::SetGain {
                node: METRONOME_ID,
                gain: 0.0,
            })
            .unwrap();
        controller.seek_arrangement(0, 1).unwrap();
        controller.immediate(EngineCommand::Play).unwrap();
        let mut played = Vec::new();
        let mut buffer = vec![0.0_f32; 257 * 2];
        while played.len() < exported.len() {
            engine.process_interleaved(&mut buffer, 2);
            played.extend_from_slice(&buffer);
        }
        played.truncate(exported.len());

        assert!(exported.iter().any(|sample| sample.abs() > 0.01));
        assert_eq!(exported, played);
    }
}
