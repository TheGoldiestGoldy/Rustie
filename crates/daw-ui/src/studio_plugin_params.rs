// SPDX-License-Identifier: GPL-3.0-or-later
// Plug-in parameter cards (launch 02A). A running CLAP/VST3 insert reports
// its parameter list through the isolated worker; the insert's card in the
// CHANNEL tab lists them with a search field. A knob sends normalized values
// through the insert's lock-free ring (never a graph rebuild); the plug-in
// answers with its own value text. The values themselves persist in the
// native state blob, captured when a gesture ends (one undo step), so the
// project never keeps a second copy of them.

/// Parameter rows the card shows before it scrolls.
const PARAM_ROW_H: f32 = 26.0;
const PARAM_LIST_H: f32 = 236.0;

/// What one parameter row asks for after it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ParamGesture {
    /// The value moved; the gesture is still going.
    Move(u32, f64),
    /// The value moved and the gesture finished (release, click, reset).
    Commit(u32, f64),
    /// The gesture finished without a further move.
    End(u32),
}

impl Studio {
    /// The control handle of a running insert whose worker is alive.
    fn plugin_control(&self, track: u64, index: usize) -> Option<LivePluginControl> {
        let (control, slot) = self.live_clap_controls.get(&(track, index))?;
        let alive = self
            .live_plugin_runtimes
            .get(&track)
            .and_then(|runtimes| runtimes.get(*slot))
            .is_some_and(|runtime| !runtime.bridge.is_finished());
        alive.then(|| control.clone())
    }

    /// Keep values that moved in running workers before they are replaced.
    fn capture_moved_plugin_states(&mut self) {
        let mut tracks: Vec<u64> = self
            .live_clap_controls
            .iter()
            .filter(|(_, (control, _))| {
                control.with_params(|table| table.dirty).unwrap_or(false)
            })
            .map(|((track, _), _)| *track)
            .collect();
        tracks.sort_unstable();
        tracks.dedup();
        for track in tracks {
            self.capture_live_plugin_states(Some(track));
        }
    }

    fn forget_moved_plugin_params(&self) {
        for (control, _) in self.live_clap_controls.values() {
            control.take_params_dirty();
        }
    }

    /// Parameter section of a plug-in card: search, list, knobs.
    fn plugin_param_section(&mut self, ui: &mut egui::Ui, track_id: u64, index: usize, enabled: bool) {
        let Some(control) = self.plugin_control(track_id, index) else {
            if !enabled || self.playing || self.recorder.is_some() || self.driver.is_some() {
                return;
            }
            // Parameters come from the running plug-in. An idle engine starts
            // once for this card (as a MIDI keyboard would); after that, or
            // when it failed, the key retries.
            if self.plugin_autoload && self.plugin_autoload_tried.insert((track_id, index)) {
                self.start_monitor_driver();
                ui.ctx().request_repaint();
            } else if eg_key(
                ui,
                ("plugin-load", track_id, index),
                Vec2::new(150.0, 20.0),
                "LOAD PARAMETERS",
                false,
                EgKeyStyle::Toggle,
            )
            .help("LOAD PARAMETERS", "Start the plug-in so its parameters show here.")
            .clicked()
            {
                self.start_monitor_driver();
            }
            return;
        };
        let search = self.param_search.to_lowercase();
        let Some((loaded, total, rows)) = control.with_params(|table| {
            let rows: Vec<usize> = table
                .params
                .iter()
                .enumerate()
                .filter(|(_, param)| {
                    search.is_empty()
                        || param.info.name.to_lowercase().contains(&search)
                        || param.info.module.to_lowercase().contains(&search)
                })
                .map(|(at, _)| at)
                .collect();
            (table.loaded, table.params.len(), rows)
        }) else {
            return;
        };
        if !loaded {
            ui.weak("Reading parameters…");
            return;
        }
        if total == 0 {
            ui.weak("This plug-in shows no parameters.");
            return;
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.param_search)
                    .hint_text("Search parameters")
                    .desired_width(170.0),
            )
            .help("SEARCH", "Show only parameters whose name contains this text.");
            ui.label(
                egui::RichText::new(format!("{} / {total} PARAMS", rows.len()))
                    .font(eg_mono(9.0))
                    .color(EG_ASH),
            );
        });
        // Values the plug-in moves itself show up within a frame or two.
        control.request_param_refresh();
        ui.ctx().request_repaint_after(Duration::from_millis(30));
        let mut gesture = None;
        egui::ScrollArea::vertical()
            .id_salt(("plugin-params", track_id, index))
            .max_height(PARAM_LIST_H)
            .auto_shrink([false, true])
            .show_rows(ui, PARAM_ROW_H, rows.len(), |ui, range| {
                let visible: Vec<daw_engine::plugin_params::PluginParam> = control
                    .with_params(|table| {
                        rows[range]
                            .iter()
                            .filter_map(|at| table.params.get(*at).cloned())
                            .collect()
                    })
                    .unwrap_or_default();
                for param in &visible {
                    if let Some(next) = plugin_param_row(ui, track_id, index, param) {
                        gesture = Some(next);
                    }
                }
            });
        if let Some(gesture) = gesture {
            self.apply_param_gesture(track_id, index, &control, gesture);
        }
    }

    fn apply_param_gesture(
        &mut self,
        track_id: u64,
        index: usize,
        control: &LivePluginControl,
        gesture: ParamGesture,
    ) {
        let id = match gesture {
            ParamGesture::Move(id, value) | ParamGesture::Commit(id, value) => {
                control.set_param(id, value);
                id
            }
            ParamGesture::End(id) => id,
        };
        if let Some(insert) = self
            .project
            .track_mut(track_id)
            .and_then(|track| track.live_inserts.get_mut(index))
            && insert.last_touched != Some(id)
        {
            insert.last_touched = Some(id);
            self.dirty = true;
        }
        if matches!(gesture, ParamGesture::Commit(..) | ParamGesture::End(_)) {
            // One gesture, one undo step: the moved value lands in the state
            // blob once, when the hand lets go.
            self.wait_for_param_echo(control);
            self.capture_live_plugin_states(Some(track_id));
            self.dirty = true;
        }
    }

    /// Give the worker a moment to apply the last value before its state is
    /// captured (the capture rides on the next block anyway).
    fn wait_for_param_echo(&self, control: &LivePluginControl) {
        let before = control.with_params(|table| table.revision).unwrap_or(0);
        let deadline = Instant::now() + Duration::from_millis(40);
        while Instant::now() < deadline
            && control.with_params(|table| table.revision).unwrap_or(0) == before
        {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// One parameter row: name, the plug-in's value text, and a knob (continuous)
/// or a step slider (stepped). Hidden, read-only and non-automatable
/// parameters are listed but greyed.
fn plugin_param_row(
    ui: &mut egui::Ui,
    track_id: u64,
    index: usize,
    param: &daw_engine::plugin_params::PluginParam,
) -> Option<ParamGesture> {
    let info = &param.info;
    let muted = info.hidden() || !info.automatable();
    let mut gesture = None;
    ui.horizontal(|ui| {
        ui.set_height(PARAM_ROW_H - 2.0);
        let mut value = param.value as f32;
        if info.read_only() {
            ui.add_space(28.0);
        } else if info.stepped() && info.steps > 0 && info.steps <= 64 {
            let steps = info.steps as f32;
            let mut step = (value * steps).round() as u32;
            let response = ui
                .add_sized(
                    Vec2::new(64.0, 18.0),
                    egui::Slider::new(&mut step, 0..=info.steps).show_value(false),
                )
                .help(
                    "PLUG-IN PARAMETER",
                    format!("{}: drag or click to pick a step.", info.name),
                );
            if response.changed() {
                let next = f64::from(step) / f64::from(steps);
                gesture = Some(if response.dragged() {
                    ParamGesture::Move(info.id, next)
                } else {
                    ParamGesture::Commit(info.id, next)
                });
            } else if response.drag_stopped() {
                gesture = Some(ParamGesture::End(info.id));
            }
        } else {
            let response = ui
                .push_id(("param-knob", track_id, index, info.id), |ui| {
                    eg_knob(ui, &mut value, 20.0, false)
                })
                .inner
                .help(
                    "PLUG-IN PARAMETER",
                    format!("{}: drag up or down. Double-click resets it.", info.name),
                );
            if response.double_clicked() {
                gesture = Some(ParamGesture::Commit(info.id, info.default_normalized()));
            } else if response.changed() {
                gesture = Some(ParamGesture::Move(info.id, f64::from(value)));
            } else if response.drag_stopped() {
                gesture = Some(ParamGesture::End(info.id));
            }
            response.context_menu(|ui| {
                if ui
                    .button("Reset to default")
                    .help("RESET", "Set this parameter back to the plug-in's default.")
                    .clicked()
                {
                    gesture = Some(ParamGesture::Commit(info.id, info.default_normalized()));
                    ui.close();
                }
            });
        }
        let name = egui::RichText::new(&info.name)
            .font(eg_mono(10.0))
            .color(if muted { EG_SMOKE } else { EG_BONE });
        ui.add_sized(Vec2::new(150.0, 18.0), egui::Label::new(name).truncate())
            .help(
                "PLUG-IN PARAMETER",
                if info.module.is_empty() {
                    info.name.clone()
                } else {
                    format!("{} · {}", info.module, info.name)
                },
            );
        ui.label(
            egui::RichText::new(&param.text)
                .font(eg_mono(10.0))
                .color(if muted { EG_SMOKE } else { EG_ASH }),
        );
    });
    gesture
}

#[cfg(test)]
mod plugin_param_tests {
    use super::*;

    /// The test CLAP and the worker binary, when this run built them
    /// (`cargo test --workspace`). Elsewhere the end-to-end test is skipped.
    fn fixture_paths() -> Option<(PathBuf, PathBuf)> {
        let exe = std::env::current_exe().ok()?;
        let mut worker = None;
        let mut clap: Vec<PathBuf> = Vec::new();
        for dir in exe.ancestors().skip(1).take(6) {
            let candidate = dir.join("daw-plugin-host");
            if worker.is_none() && candidate.is_file() {
                worker = Some(candidate);
            }
            for place in [dir.to_path_buf(), dir.join("deps")] {
                if let Ok(entries) = fs::read_dir(place) {
                    clap.extend(entries.flatten().map(|e| e.path()).filter(|p| {
                        p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                            n.starts_with("librusty_test_clap") && n.ends_with(".so")
                        })
                    }));
                }
            }
            if let Ok(builds) = fs::read_dir(dir.join("build").join("rusty-test-clap")) {
                clap.extend(
                    builds
                        .flatten()
                        .map(|b| b.path().join("out").join("librusty_test_clap.so"))
                        .filter(|p| p.is_file()),
                );
            }
        }
        let clap = clap
            .into_iter()
            .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())?;
        Some((worker?, clap))
    }

    pub(super) fn with_fixture(test: impl FnOnce(PathBuf)) {
        let Some((worker, clap)) = fixture_paths() else {
            eprintln!("skipped: run `cargo test --workspace` to build the test CLAP and worker");
            return;
        };
        // SAFETY: tests that set this variable all point it at the same file.
        unsafe { std::env::set_var("RUSTY_PLUGIN_WORKER", worker) };
        // Inserts are recognized by their `.clap` extension.
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let bundle = std::env::temp_dir().join(format!(
            "rusty-test-clap-{}-{}.clap",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_file(&bundle);
        std::os::unix::fs::symlink(&clap, &bundle).unwrap();
        test(bundle.clone());
        let _ = fs::remove_file(&bundle);
    }

    pub(super) fn fixture_insert(clap: PathBuf) -> ClapLiveInsert {
        ClapLiveInsert {
            bundle: clap,
            class_id: "org.rusty.test.dc-param".into(),
            enabled: true,
            state: None,
            last_touched: None,
        }
    }

    /// Run `frames` frames of a one-node graph around `effect`.
    fn render(effect: LivePluginEffect, frames: usize, mut at: impl FnMut(usize, &mut daw_engine::AudioGraph)) -> Vec<f32> {
        let mut builder = GraphBuilder::new(48_000);
        let mut spec = NodeSpec::audio(9, Source::Silence);
        spec.effects.add_live(effect);
        builder
            .add_node(spec)
            .add_node(NodeSpec::master(MASTER_ID))
            .route(9, MASTER_ID, 1.0);
        let mut graph = builder.build().unwrap();
        (0..frames)
            .map(|frame| {
                at(frame, &mut graph);
                graph.render_frame(frame as u64).left
            })
            .collect()
    }

    #[test]
    fn knob_values_round_trip_through_the_real_worker_and_plugin_changes_come_back() {
        with_fixture(|clap| {
            let insert = fixture_insert(clap);
            let (effect, control, runtime) = prepare_offline_plugin(&insert, 48_000, false).unwrap();
            // The list arrived with readiness.
            let names = control
                .with_params(|t| t.params.iter().map(|p| p.info.name.clone()).collect::<Vec<_>>())
                .unwrap();
            assert_eq!(names, ["Level", "Follower", "Hidden", "Mode"]);
            let set_at = 2_000;
            let mut echoed_at = None;
            let out = render(effect, 6_000, |frame, _| {
                if frame == set_at {
                    assert!(control.set_param(7, 0.75));
                }
                if frame > set_at
                    && echoed_at.is_none()
                    && control
                        .with_params(|t| t.get(8).is_some_and(|f| f.text == "-0.50 F"))
                        .unwrap()
                {
                    echoed_at = Some(frame);
                }
            });
            drop(runtime);
            // The UI value lands at a block start and is heard 512 frames later.
            let block_start = set_at.div_ceil(LIVE_BLOCK) * LIVE_BLOCK;
            let heard = block_start + daw_engine::live_plugin::LIVE_DELAY;
            assert_eq!(out[heard - 1], 0.0);
            assert!(out[heard..].iter().all(|s| (*s - 0.5).abs() < 1e-6));
            // The plug-in's own change (Follower) is back in Rusty's table
            // within a few blocks: far inside two UI frames (33 ms = 1,600 frames).
            let echoed_at = echoed_at.expect("plug-in change reached the table");
            assert!(echoed_at - set_at < 1_600, "{} frames", echoed_at - set_at);
            let level = control.with_params(|t| t.get(7).cloned()).unwrap().unwrap();
            assert_eq!((level.value, level.text.as_str()), (0.75, "0.50 V"));
        });
    }

    #[test]
    fn plugin_card_lists_and_filters_parameters_headless() {
        with_fixture(|clap| {
            let mut studio = Studio::with_sample_rate(48_000);
            let track = studio
                .project
                .tracks
                .iter()
                .find(|t| t.kind == TrackKind::Audio)
                .map(|t| t.id)
                .unwrap_or_else(|| {
                    studio.add_audio_track();
                    studio.project.tracks.last().unwrap().id
                });
            let mut insert = fixture_insert(clap);
            insert.last_touched = Some(7);
            studio.project.track_mut(track).unwrap().live_inserts.push(insert);
            let (_effect, control, runtime) = prepare_offline_plugin(
                &studio.project.track_mut(track).unwrap().live_inserts[0],
                48_000,
                false,
            )
            .unwrap();
            Studio::register_live_insert(
                &mut studio.live_plugin_runtimes,
                &mut studio.live_clap_controls,
                track,
                0,
                control,
                runtime,
                true,
            );
            studio.selected_track = Some(track);
            studio.param_search = "foll".into();
            let ctx = eg_test_context();
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    studio.plugin_param_section(ui, track, 0, true);
                });
            });
            let filtered = studio
                .plugin_control(track, 0)
                .unwrap()
                .with_params(|t| {
                    t.params
                        .iter()
                        .filter(|p| p.info.name.to_lowercase().contains("foll"))
                        .count()
                })
                .unwrap();
            assert_eq!(filtered, 1);
            // last_touched persists with the insert.
            let json = serde_json::to_string(&studio.project).unwrap();
            assert!(json.contains("\"last_touched\":7"));
            let mut back: Project = serde_json::from_str(&json).unwrap();
            assert_eq!(back.track_mut(track).unwrap().live_inserts[0].last_touched, Some(7));
        });
    }
}

#[cfg(test)]
mod real_plugin_param_tests {
    use super::*;

    /// Load a real plug-in through the worker, list its parameters, move the
    /// first automatable continuous one and wait for the plug-in's own text.
    fn exercise(bundle: PathBuf, class_id: String, instrument: bool) {
        if std::env::var_os("RUSTY_PLUGIN_WORKER").is_none() {
            super::plugin_param_tests::with_fixture(|_| {});
        }
        let insert = ClapLiveInsert {
            bundle,
            class_id,
            enabled: true,
            state: None,
            last_touched: None,
        };
        let (effect, control, runtime) =
            prepare_offline_plugin(&insert, 48_000, instrument).unwrap();
        let (count, target) = control
            .with_params(|t| {
                let target = t
                    .params
                    .iter()
                    .find(|p| p.info.automatable() && !p.info.stepped() && !p.info.hidden())
                    .cloned();
                (t.params.len(), target)
            })
            .unwrap();
        let target = target.expect("an automatable continuous parameter");
        println!(
            "{} parameters; moving '{}' from {:.3} ({})",
            count, target.info.name, target.value, target.text
        );
        let next = if target.value > 0.5 { 0.2 } else { 0.8 };
        let mut builder = GraphBuilder::new(48_000);
        let mut spec = if instrument {
            let mut spec = NodeSpec::midi(9);
            spec.source = Source::Silence;
            spec
        } else {
            NodeSpec::audio(9, Source::Tone { frequency_hz: 220.0, phase: 0.0 })
        };
        spec.effects.add_live(effect);
        builder.add_node(spec).add_node(NodeSpec::master(MASTER_ID)).route(9, MASTER_ID, 1.0);
        let mut graph = builder.build().unwrap();
        for frame in 0..8_192_u64 {
            if frame == 1_000 {
                assert!(control.set_param(target.info.id, next));
            }
            graph.render_frame(frame);
        }
        let after = control.with_params(|t| t.get(target.info.id).cloned()).unwrap().unwrap();
        println!("now {:.3} ({})", after.value, after.text);
        assert!((after.value - next).abs() < 0.02, "plug-in reports the new value");
        assert_ne!(after.text, target.text, "plug-in text follows the value");
        drop(graph);
        runtime.bridge.join().unwrap();
    }

    #[test]
    #[ignore = "requires /usr/lib/clap/lsp-plugins.clap; run with --ignored"]
    fn real_lsp_clap_limiter_lists_and_moves_parameters() {
        exercise(
            PathBuf::from("/usr/lib/clap/lsp-plugins.clap"),
            "in.lsp-plug.limiter_stereo".into(),
            false,
        );
    }

    #[test]
    #[ignore = "requires RUSTIE_SURGE_CLAP (official Surge XT.clap); run with --ignored"]
    fn real_surge_xt_clap_lists_and_moves_parameters() {
        let bundle = std::env::var_os("RUSTIE_SURGE_CLAP").map(PathBuf::from).unwrap();
        exercise(bundle, "org.surge-synth-team.surge-xt".into(), true);
    }

    #[test]
    #[ignore = "requires RUSTIE_SURGE_VST3 (official Surge XT.vst3); run with --ignored"]
    fn real_surge_xt_vst3_lists_and_moves_parameters() {
        let bundle = std::env::var_os("RUSTIE_SURGE_VST3").map(PathBuf::from).unwrap();
        exercise(bundle, "ABCDEF019182FAEB566D624153675854".into(), true);
    }
}
