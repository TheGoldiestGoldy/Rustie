// SPDX-License-Identifier: GPL-3.0-or-later
// SETTINGS window: every app preference in one place (AUDIO, DEVICES,
// PLUG-INS, ARRANGEMENT, GENERAL). Preferences are small text files in ~/.config/rustie,
// one per setting, like hover-help and audio-buffer-frames. They are app
// state, not project state, so they are not undoable.

/// Fixed rates offered in Settings > AUDIO (AUTO follows the sound server).
const SETTINGS_SAMPLE_RATES: [u32; 4] = [44_100, 48_000, 88_200, 96_000];
/// Autosave counts offered in Settings > GENERAL.
const AUTOSAVE_KEEP_CHOICES: [usize; 4] = [3, 5, 10, 20];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SettingsSection {
    #[default]
    Audio,
    Devices,
    Plugins,
    Arrangement,
    General,
}

/// Which window edge the Library is pinned to (Settings > ARRANGEMENT).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LibrarySide {
    #[default]
    Left,
    Right,
}

impl LibrarySide {
    fn key(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

/// The saved Library side. A missing, unreadable or unknown file means LEFT.
fn load_library_side(dir: Option<&Path>) -> LibrarySide {
    match read_pref(dir, "library-side").as_deref().map(str::trim) {
        Some("right") => LibrarySide::Right,
        _ => LibrarySide::Left,
    }
}

impl SettingsSection {
    const ALL: [Self; 5] = [Self::Audio, Self::Devices, Self::Plugins, Self::Arrangement, Self::General];

    fn label(self) -> &'static str {
        match self {
            Self::Audio => "AUDIO",
            Self::Devices => "DEVICES",
            Self::Plugins => "PLUG-INS",
            Self::Arrangement => "ARRANGEMENT",
            Self::General => "GENERAL",
        }
    }

    fn help(self) -> &'static str {
        match self {
            Self::Audio => "Driver, sample rate, buffer size and the live stream status.",
            Self::Devices => "Recording input of the audio track and the MIDI keyboard.",
            Self::Plugins => "Folders Rusty searches for plug-ins, your own folders and what the scan found.",
            Self::Arrangement => "Where the Library menu sits: left or right of the arrangement.",
            Self::General => "Hover help, how many autosaves to keep, and the quick-start guide.",
        }
    }
}

/// App preferences and the window that edits them.
struct AppSettings {
    open: bool,
    section: SettingsSection,
    /// Folder holding the preference files. None in unit tests, so tests
    /// never write to the real home folder unless they point it at a
    /// temporary folder.
    config_dir: Option<PathBuf>,
    /// None = AUTO: follow the sound server.
    preferred_sample_rate: Option<u32>,
    autosave_keep: usize,
    /// Plug-in folders the user added, scanned after the standard ones.
    plugin_folders: Vec<PathBuf>,
    /// Window edge the Library panel is pinned to.
    library_side: LibrarySide,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            open: false,
            section: SettingsSection::default(),
            config_dir: None,
            preferred_sample_rate: None,
            autosave_keep: AUTOSAVE_KEEP_DEFAULT,
            plugin_folders: Vec::new(),
            library_side: LibrarySide::default(),
        }
    }
}

/// ~/.config/rustie, or None in unit tests.
fn default_config_dir() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config/rustie"))
}

fn read_pref(dir: Option<&Path>, name: &str) -> Option<String> {
    fs::read_to_string(dir?.join(name)).ok()
}

fn write_pref(dir: Option<&Path>, name: &str, contents: &str) -> Result<(), String> {
    let Some(dir) = dir else { return Ok(()) };
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fs::write(dir.join(name), contents).map_err(|e| e.to_string())
}

fn backend_key(backend: Backend) -> &'static str {
    match backend {
        Backend::Alsa => "alsa",
        Backend::PulseAudio => "pulseaudio",
        Backend::Jack => "jack",
    }
}

/// The saved audio driver, if any.
fn load_backend(dir: Option<&Path>) -> Option<Backend> {
    match read_pref(dir, "audio-backend")?.trim() {
        "alsa" => Some(Backend::Alsa),
        "pulseaudio" => Some(Backend::PulseAudio),
        "jack" => Some(Backend::Jack),
        _ => None,
    }
}

impl AppSettings {
    fn load(config_dir: Option<PathBuf>) -> Self {
        let dir = config_dir.as_deref();
        let preferred_sample_rate = read_pref(dir, "sample-rate")
            .and_then(|text| text.trim().parse().ok())
            .filter(|rate| SETTINGS_SAMPLE_RATES.contains(rate));
        let autosave_keep = read_pref(dir, "autosave-keep")
            .and_then(|text| text.trim().parse().ok())
            .filter(|keep| AUTOSAVE_KEEP_CHOICES.contains(keep))
            .unwrap_or(AUTOSAVE_KEEP_DEFAULT);
        let plugin_folders = read_pref(dir, "plugin-folders")
            .map(|text| {
                text.lines()
                    .map(str::trim)
                    .filter(|line| !line.is_empty())
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_default();
        let library_side = load_library_side(dir);
        Self { config_dir, preferred_sample_rate, autosave_keep, plugin_folders, library_side, ..Self::default() }
    }

    fn save(&self, name: &str, contents: &str) -> Result<(), String> {
        write_pref(self.config_dir.as_deref(), name, contents)
    }
}

/// Ask for a folder with the desktop's folder chooser.
fn pick_folder(title: &str) -> Option<PathBuf> {
    let output = Command::new("zenity")
        .args(["--file-selection", "--directory", &format!("--title={title}")])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    path.is_dir().then_some(path)
}

impl Studio {
    fn open_settings(&mut self, section: SettingsSection) {
        self.settings.open = true;
        self.settings.section = section;
    }

    /// The top-bar SETTINGS key, Ctrl+, and F3 (which goes to DEVICES).
    fn toggle_settings(&mut self, section: Option<SettingsSection>) {
        match section {
            Some(section) if !self.settings.open || self.settings.section != section => {
                self.open_settings(section);
            }
            None if !self.settings.open => self.settings.open = true,
            _ => self.settings.open = false,
        }
    }

    fn settings_shortcuts(&mut self, ctx: &egui::Context) {
        let (comma, f3) = ctx.input(|input| {
            (
                input.modifiers.command && input.key_pressed(egui::Key::Comma),
                !input.modifiers.any() && input.key_pressed(egui::Key::F3),
            )
        });
        if comma {
            self.toggle_settings(None);
        }
        if f3 {
            self.toggle_settings(Some(SettingsSection::Devices));
        }
    }

    /// Change the audio driver, remember it and reopen the stream.
    fn set_backend(&mut self, backend: Backend) {
        if backend == self.backend {
            return;
        }
        if self.recorder.is_some() {
            self.error = Some("Finish the take before changing the audio driver".into());
            return;
        }
        self.backend = backend;
        if let Err(error) = self.settings.save("audio-backend", backend_key(backend)) {
            self.error = Some(format!("Could not save the audio driver: {error}"));
        }
        self.restart_stream();
    }

    /// AUTO (None) or a fixed rate. The stream restarts the same way as for
    /// a buffer change; media is re-decoded through `switch_sample_rate`.
    fn set_preferred_sample_rate(&mut self, rate: Option<u32>) {
        if rate == self.settings.preferred_sample_rate
            || rate.is_some_and(|rate| !SETTINGS_SAMPLE_RATES.contains(&rate))
        {
            return;
        }
        if self.recorder.is_some() {
            self.error = Some("Finish the take before changing the sample rate".into());
            return;
        }
        self.settings.preferred_sample_rate = rate;
        let text = rate.map_or("auto".to_string(), |rate| rate.to_string());
        if let Err(error) = self.settings.save("sample-rate", &format!("{text}\n")) {
            self.error = Some(format!("Could not save the sample rate: {error}"));
        }
        self.drop_all_drivers();
        if self.follows_stream_rate() {
            let next = self.play_sample_rate();
            self.switch_sample_rate(next);
        }
        self.restart_for_edit();
        self.status = match rate {
            Some(rate) => format!("Sample rate {rate} Hz"),
            None => "Sample rate follows the sound server".into(),
        };
    }

    fn set_autosave_keep(&mut self, keep: usize) {
        if keep == self.settings.autosave_keep || !AUTOSAVE_KEEP_CHOICES.contains(&keep) {
            return;
        }
        self.settings.autosave_keep = keep;
        if let Err(error) = self.settings.save("autosave-keep", &format!("{keep}\n")) {
            self.error = Some(format!("Could not save the autosave count: {error}"));
        }
    }

    fn save_plugin_folders(&mut self) {
        let text: String = self
            .settings
            .plugin_folders
            .iter()
            .map(|folder| format!("{}\n", folder.display()))
            .collect();
        if let Err(error) = self.settings.save("plugin-folders", &text) {
            self.error = Some(format!("Could not save the plug-in folders: {error}"));
        }
    }

    /// Add a folder to the plug-in scan, remember it and rescan.
    fn add_plugin_folder(&mut self, folder: PathBuf) {
        if self.settings.plugin_folders.contains(&folder) {
            return;
        }
        self.settings.plugin_folders.push(folder);
        self.save_plugin_folders();
        self.refresh_library();
        self.status = format!("{} plug-ins found", self.plugin_paths.len());
    }

    fn remove_plugin_folder(&mut self, folder: &Path) {
        let before = self.settings.plugin_folders.len();
        self.settings.plugin_folders.retain(|known| known != folder);
        if self.settings.plugin_folders.len() != before {
            self.save_plugin_folders();
            self.refresh_library();
        }
    }

    /// Forget that the guide was seen and open it now.
    fn show_guide_again(&mut self) {
        if let Some(dir) = &self.settings.config_dir {
            let _ = fs::remove_file(dir.join("tutorial-seen"));
        }
        self.show_tutorial = true;
    }

    /// The live stream line: backend · rate · buffer · latency · xruns, and
    /// whether it is a warning (the device does not run at the chosen rate).
    fn audio_status_line(&self) -> (String, bool) {
        let wanted = self.settings.preferred_sample_rate.filter(|_| self.backend != Backend::Jack);
        let Some(driver) = &self.driver else {
            let rate = wanted.unwrap_or(self.sample_rate);
            return (format!("IDLE · {rate} HZ · {} FRAMES · OPENS ON PLAY", self.buffer_frames), false);
        };
        let info = driver.info();
        let telemetry = driver.telemetry();
        let buffer = info.requested_fixed_buffer_frames
            .map_or("SERVER BUFFER".to_string(), |frames| format!("{frames} FRAMES"));
        let delay_us = telemetry.predicted_playback_delay_us.load(Ordering::Relaxed);
        let latency = if delay_us > 0 {
            delay_us as f32 / 1000.0
        } else {
            buffer_latency_ms(info.requested_fixed_buffer_frames.unwrap_or(self.buffer_frames), info.sample_rate)
        };
        let xruns = telemetry.health.xruns.load(Ordering::Relaxed);
        let mut line = format!("{} · {} HZ · {buffer} · {latency:.1} MS · XRUN {xruns}",
            info.backend.to_uppercase(), info.sample_rate);
        // The device may run at another rate than asked: ALSA opens what it
        // can, PulseAudio resamples to the server's rate.
        let server = if info.sample_rate != wanted.unwrap_or(info.sample_rate) {
            Some(info.sample_rate)
        } else if self.backend == Backend::PulseAudio {
            self.audio_health.server_rate.filter(|rate| wanted.is_some_and(|wanted| wanted != *rate))
        } else {
            None
        };
        if let Some(server) = server {
            line.push_str(&format!(" · SERVER RUNS AT {server} HZ"));
        }
        (line, server.is_some())
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.settings.open {
            return;
        }
        let mut open = true;
        egui::Window::new("SETTINGS")
            .id(egui::Id::new("settings_window"))
            .default_size(Vec2::new(720.0, 480.0))
            .resizable(true)
            .collapsible(false)
            .open(&mut open)
            .show(ctx, |ui| {
                help_region(ui, ui.max_rect(), "SETTINGS");
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        for section in SettingsSection::ALL {
                            if eg_key(ui, ("settings-section", section.label()), Vec2::new(104.0, 30.0),
                                section.label(), self.settings.section == section, EgKeyStyle::Toggle)
                                .help(section.label(), section.help())
                                .clicked()
                            {
                                self.settings.section = section;
                            }
                            ui.add_space(4.0);
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("settings_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            // The scroll area inherits the row's horizontal
                            // layout; the pages stack top to bottom.
                            ui.vertical(|ui| match self.settings.section {
                                SettingsSection::Audio => self.settings_audio(ui),
                                SettingsSection::Devices => self.settings_devices(ui),
                                SettingsSection::Plugins => self.settings_plugins(ui),
                                SettingsSection::Arrangement => self.settings_arrangement(ui),
                                SettingsSection::General => self.settings_general(ui),
                            });
                        });
                });
            });
        self.settings.open &= open;
    }

    fn settings_audio(&mut self, ui: &mut egui::Ui) {
        let recording = self.recorder.is_some();
        eg_group_row(ui, "driver", None);
        ui.add_space(4.0);
        let mut backend = None;
        ui.horizontal(|ui| {
            for (choice, label, help) in [
                (Backend::Alsa, "ALSA", "Talks to the sound card directly. Lowest delay, but the card must be free."),
                (Backend::PulseAudio, "PULSEAUDIO", "Plays through the desktop sound server. Works alongside other apps."),
                (Backend::Jack, "PIPEWIRE-JACK", "Plays through JACK or PipeWire-JACK. The server sets the rate and buffer."),
            ] {
                if eg_key(ui, ("settings-driver", label), Vec2::new(128.0, 28.0), label,
                    self.backend == choice, EgKeyStyle::Toggle)
                    .help(label, help)
                    .clicked()
                {
                    backend = Some(choice);
                }
            }
        });
        if recording {
            ui.label(egui::RichText::new("Finish the take to change audio settings.").font(eg_mono(9.5)).color(EG_AMBER));
        }
        if let Some(backend) = backend {
            self.set_backend(backend);
        }
        ui.add_space(8.0);
        eg_group_row(ui, "sample rate", None);
        ui.add_space(4.0);
        let jack = self.backend == Backend::Jack;
        let mut rate_choice = None;
        let row = ui.horizontal(|ui| {
            let current = self.settings.preferred_sample_rate;
            if eg_key(ui, "settings-rate-auto", Vec2::new(64.0, 28.0), "AUTO", current.is_none(), EgKeyStyle::Toggle)
                .help("AUTO RATE", "Follow the sound server's rate, so nothing is resampled.")
                .clicked()
            {
                rate_choice = Some(None);
            }
            ui.add_enabled_ui(!jack, |ui| {
                for rate in SETTINGS_SAMPLE_RATES {
                    let label = rate.to_string();
                    let help = if jack {
                        "JACK sets the rate.".to_string()
                    } else {
                        format!("Open the audio device at {rate} Hz. If the device or server runs at another rate, the status line says so.")
                    };
                    if eg_key(ui, ("settings-rate", rate), Vec2::new(64.0, 28.0), &label,
                        current == Some(rate), EgKeyStyle::Toggle)
                        .help("SAMPLE RATE", &help)
                        .on_disabled_hover_text(&help)
                        .clicked()
                    {
                        rate_choice = Some(Some(rate));
                    }
                }
            });
        });
        if jack {
            help_at(ui, row.response.rect, "SAMPLE RATE", "JACK sets the rate.");
        }
        if let Some(rate) = rate_choice {
            self.set_preferred_sample_rate(rate);
        }
        ui.add_space(8.0);
        eg_group_row(ui, "buffer", None);
        ui.add_space(4.0);
        let mut frames = self.buffer_frames;
        let rate = self.sample_rate;
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("settings_buffer_frames")
                .selected_text(format!("{frames} · {:.1} ms", buffer_latency_ms(frames, rate)))
                .show_ui(ui, |ui| {
                    for size in AUDIO_BUFFER_SIZES {
                        ui.selectable_value(&mut frames, size,
                            format!("{size} frames · {:.1} ms", buffer_latency_ms(size, rate)));
                    }
                })
                .response
                .help("BUFFER SIZE", "Smaller buffers lower the delay between playing and hearing, but need more CPU. If the XRUN counter climbs, pick a larger size. JACK and PipeWire-JACK use the server's size.");
            if eg_key(ui, "settings-restart-audio", Vec2::new(132.0, 28.0), "RESTART AUDIO",
                self.audio_health.engine_failed, EgKeyStyle::Toggle)
                .help("RESTART AUDIO", "Close and reopen the audio device. Your project is unchanged.")
                .clicked()
            {
                self.restart_audio();
            }
        });
        self.set_buffer_frames(frames);
        ui.add_space(8.0);
        eg_group_row(ui, "status", None);
        ui.add_space(4.0);
        let (line, warning) = self.audio_status_line();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(200.0), 26.0), Sense::hover());
        let painter = ui.painter_at(rect);
        eg_lcd_backdrop(&painter, rect);
        painter.text(rect.left_center() + Vec2::new(10.0, 0.0), egui::Align2::LEFT_CENTER, line,
            eg_mono(10.0), if warning { EG_AMBER } else { EG_EMBER });
        eg_scanlines(&painter, rect);
        response.help("STREAM STATUS", "What the audio device runs at now: driver, rate, buffer, output delay and dropouts (XRUN). Amber means the device runs at another rate than you chose.");
    }

    fn settings_devices(&mut self, ui: &mut egui::Ui) {
        self.draw_hardware_inputs(ui);
        ui.add_space(10.0);
        eg_group_row(ui, "instruments", None);
        ui.add_space(4.0);
        if eg_key(ui, "settings-open-devices", Vec2::new(176.0, 28.0), "OPEN DEVICE WINDOW",
            self.show_devices, EgKeyStyle::Toggle)
            .help("DEVICE WINDOW", "Open the instrument editors: SoundFont rack, LNF-1 piano and the built-in instruments.")
            .clicked()
        {
            if self.device_tab == DeviceTab::Hardware {
                self.device_tab = DeviceTab::Instrument;
            }
            self.show_devices = true;
        }
    }

    fn settings_plugins(&mut self, ui: &mut egui::Ui) {
        let mut counts = BTreeMap::<&str, usize>::new();
        for path in &self.plugin_paths {
            *counts.entry(plugin_format(path).unwrap_or("other")).or_default() += 1;
        }
        let formats = counts.iter().map(|(format, count)| format!("{count} {format}")).collect::<Vec<_>>();
        ui.horizontal(|ui| {
            if eg_key(ui, "settings-scan", Vec2::new(104.0, 28.0), "SCAN NOW", false, EgKeyStyle::Toggle)
                .help("SCAN NOW", "Look again in every folder below for CLAP, VST3, VST2 and LV2 plug-ins.")
                .clicked()
            {
                self.refresh_library();
                self.status = format!("{} plug-ins found", self.plugin_paths.len());
            }
            if eg_key(ui, "settings-add-folder", Vec2::new(120.0, 28.0), "ADD FOLDER…", false, EgKeyStyle::Toggle)
                .help("ADD FOLDER", "Add a folder of your own to the plug-in scan. Rusty looks in it for every format.")
                .clicked()
                && let Some(folder) = pick_folder("Choose a plug-in folder")
            {
                self.add_plugin_folder(folder);
            }
        });
        ui.add_space(4.0);
        ui.label(egui::RichText::new(format!("FOUND {} PLUG-INS{}{}", self.plugin_paths.len(),
            if formats.is_empty() { "" } else { ": " }, formats.join(", ")))
            .font(eg_mono(10.0)).color(EG_BONE))
            .help("SCAN REPORT", "What the last scan found, by format. LV2 bundles are listed but cannot be loaded yet.");
        ui.label(egui::RichText::new("LV2 bundles are listed but cannot be loaded yet.").font(eg_mono(9.5)).color(EG_ASH));
        ui.add_space(6.0);
        eg_group_row(ui, "folders searched", None);
        let mut remove = None;
        for root in plugin_scan_roots(&self.settings.plugin_folders) {
            let found = self.plugin_paths.iter().filter(|path| path.starts_with(&root.path)).count();
            let exists = root.path.is_dir();
            ui.horizontal(|ui| {
                let color = if root.user { EG_BONE } else if exists { EG_ASH } else { EG_SMOKE };
                let tag = if root.user { "USER" } else { "BUILT-IN" };
                ui.label(egui::RichText::new(format!("{tag:<8} {}", root.path.display())).font(eg_mono(10.0)).color(color))
                    .help("FOLDER", if exists {
                        format!("{found} plug-ins found here.")
                    } else {
                        "This folder does not exist on this computer.".to_string()
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if root.user
                        && ui.small_button("×").help("REMOVE FOLDER", "Stop scanning this folder. Nothing on disk is deleted.").clicked()
                    {
                        remove = Some(root.path.clone());
                    }
                    ui.label(egui::RichText::new(if exists { found.to_string() } else { "—".into() })
                        .font(eg_mono(10.0)).color(EG_ASH));
                });
            });
        }
        if let Some(folder) = remove {
            self.remove_plugin_folder(&folder);
        }
    }

    /// Pin the Library to a window edge. Applies on the next frame, no
    /// restart; an app preference, so not undoable.
    fn set_library_side(&mut self, side: LibrarySide) {
        if self.settings.library_side == side {
            return;
        }
        self.settings.library_side = side;
        if let Err(error) = self.settings.save("library-side", &format!("{}\n", side.key())) {
            self.error = Some(format!("Could not save the Library location: {error}"));
        }
    }

    fn settings_arrangement(&mut self, ui: &mut egui::Ui) {
        eg_group_row(ui, "library menu location", None);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (side, label, help) in [
                (LibrarySide::Left, "LEFT", "Pin the Library to the left edge of the window, beside the track names."),
                (LibrarySide::Right, "RIGHT", "Pin the Library to the right edge of the window."),
            ] {
                if eg_key(ui, ("settings-library-side", label), Vec2::new(96.0, 28.0), label,
                    self.settings.library_side == side, EgKeyStyle::Toggle)
                    .help("LIBRARY MENU LOCATION", help)
                    .clicked()
                {
                    self.set_library_side(side);
                }
            }
        });
    }

    fn settings_general(&mut self, ui: &mut egui::Ui) {
        eg_group_row(ui, "hover help", None);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (mode, label, help) in [
                (HoverHelpMode::Readout, "READOUT", "Explain what the pointer is over in the readout at the top."),
                (HoverHelpMode::Tooltips, "TOOLTIPS", "Classic floating tooltips; the readout is hidden."),
                (HoverHelpMode::Both, "BOTH", "The readout plus floating tooltips after a short rest."),
            ] {
                if eg_key(ui, ("settings-hover", label), Vec2::new(96.0, 28.0), label,
                    self.hover_help.mode == mode, EgKeyStyle::Toggle)
                    .help("HOVER HELP", help)
                    .clicked()
                {
                    self.hover_help.set_mode(mode);
                }
            }
        });
        ui.add_space(8.0);
        eg_group_row(ui, "autosave keep", None);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for keep in AUTOSAVE_KEEP_CHOICES {
                if eg_key(ui, ("settings-autosave", keep), Vec2::new(48.0, 28.0), &keep.to_string(),
                    self.settings.autosave_keep == keep, EgKeyStyle::Toggle)
                    .help("AUTOSAVE KEEP", format!("Keep the newest {keep} autosaves of each project; older ones are deleted. File > Recover lists them."))
                    .clicked()
                {
                    self.set_autosave_keep(keep);
                }
            }
        });
        ui.add_space(8.0);
        eg_group_row(ui, "guide", None);
        ui.add_space(4.0);
        if eg_key(ui, "settings-guide", Vec2::new(152.0, 28.0), "SHOW GUIDE AGAIN", false, EgKeyStyle::Toggle)
            .help("SHOW GUIDE AGAIN", "Open the quick-start guide now and show it again at the next start.")
            .clicked()
        {
            self.show_guide_again();
        }
    }
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    fn temp_config(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rustie-settings-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn press(ctx: &egui::Context, studio: &mut Studio, key: egui::Key, modifiers: egui::Modifiers) {
        let _ = ctx.run(egui::RawInput {
            modifiers,
            events: vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }],
            ..Default::default()
        }, |ctx| studio.settings_shortcuts(ctx));
    }

    #[test]
    fn settings_opens_from_key_shortcut_and_f3_opens_devices_section() {
        let ctx = eg_test_context();
        let mut studio = Studio::with_sample_rate(48_000);
        assert!(!studio.settings.open);
        let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
        press(&ctx, &mut studio, egui::Key::Comma, ctrl);
        assert!(studio.settings.open, "Ctrl+, opens Settings");
        assert_eq!(studio.settings.section, SettingsSection::Audio);
        press(&ctx, &mut studio, egui::Key::Comma, ctrl);
        assert!(!studio.settings.open, "Ctrl+, again closes it");
        press(&ctx, &mut studio, egui::Key::F3, egui::Modifiers::NONE);
        assert!(studio.settings.open);
        assert_eq!(studio.settings.section, SettingsSection::Devices, "F3 opens the DEVICES section");
        assert!(!studio.show_devices, "the device editor window stays closed");
        // The top-bar key toggles the window too.
        studio.toggle_settings(None);
        assert!(!studio.settings.open);
        // The window renders every section without panicking.
        studio.settings.open = true;
        for section in SettingsSection::ALL {
            studio.settings.section = section;
            let _ = ctx.run(egui::RawInput::default(), |ctx| studio.settings_window(ctx));
        }
        assert!(studio.settings.open);
    }

    #[test]
    fn user_plugin_folder_is_added_persisted_and_scanned() {
        let config = temp_config("plugins");
        let folder = config.join("My Plugins");
        fs::create_dir_all(folder.join("Vendor/Mine.clap")).unwrap();
        fs::write(folder.join("Other.vst3"), b"").unwrap();
        let mut studio = Studio::with_sample_rate(48_000);
        studio.sample_roots.clear();
        studio.settings.config_dir = Some(config.clone());
        studio.add_plugin_folder(folder.clone());
        assert!(studio.plugin_paths.contains(&folder.join("Vendor/Mine.clap")), "{:?}", studio.plugin_paths);
        assert!(studio.plugin_paths.contains(&folder.join("Other.vst3")));
        let roots = plugin_scan_roots(&studio.settings.plugin_folders);
        assert!(roots.iter().any(|root| root.user && root.path == folder));
        assert!(roots.iter().any(|root| !root.user), "built-in folders stay");
        // Persisted, and a fresh start scans it again.
        let reloaded = AppSettings::load(Some(config.clone()));
        assert_eq!(reloaded.plugin_folders, vec![folder.clone()]);
        let mut fresh = Studio::with_sample_rate(48_000);
        fresh.sample_roots.clear();
        fresh.settings = reloaded;
        fresh.refresh_library();
        assert!(fresh.plugin_paths.contains(&folder.join("Other.vst3")));
        // Adding it twice keeps one entry; removing stops scanning it.
        fresh.add_plugin_folder(folder.clone());
        assert_eq!(fresh.settings.plugin_folders.len(), 1);
        fresh.remove_plugin_folder(&folder);
        assert!(!fresh.plugin_paths.iter().any(|path| path.starts_with(&folder)));
        assert!(AppSettings::load(Some(config.clone())).plugin_folders.is_empty());
        fs::remove_dir_all(config).unwrap();
    }

    #[test]
    fn plugin_roots_are_shared_and_deduplicated() {
        let home = Path::new("/home/test");
        let user = vec![PathBuf::from("/home/test/.clap"), PathBuf::from("/opt/plugins")];
        let roots = plugin_scan_roots_from(home, Some("/x/clap".into()), &user);
        assert_eq!(roots.iter().filter(|root| root.path == Path::new("/home/test/.clap")).count(), 1);
        assert!(roots.iter().any(|root| root.path == Path::new("/x/clap") && !root.user));
        let opt = roots.iter().find(|root| root.path == Path::new("/opt/plugins")).unwrap();
        assert!(opt.user);
        assert_eq!(opt.extensions, &PLUGIN_EXTENSIONS);
    }

    #[test]
    fn preferred_sample_rate_is_used_for_the_next_stream() {
        let config = temp_config("rate");
        let mut studio = Studio::with_sample_rate(48_000);
        studio.settings.config_dir = Some(config.clone());
        studio.backend = Backend::PulseAudio;
        studio.audio_health.server_rate = Some(44_100);
        assert_eq!(studio.play_sample_rate(), 44_100, "AUTO follows the server");
        studio.set_preferred_sample_rate(Some(88_200));
        assert_eq!(studio.play_sample_rate(), 88_200);
        assert_eq!(studio.driver_config().sample_rate, 88_200, "the next stream opens at the chosen rate");
        assert_eq!(AppSettings::load(Some(config.clone())).preferred_sample_rate, Some(88_200));
        // ALSA follows a chosen rate too; JACK keeps the server's.
        studio.backend = Backend::Alsa;
        assert!(studio.follows_stream_rate());
        studio.backend = Backend::Jack;
        assert!(!studio.follows_stream_rate());
        assert_eq!(studio.play_sample_rate(), 44_100, "JACK sets the rate");
        studio.backend = Backend::PulseAudio;
        studio.set_preferred_sample_rate(None);
        assert_eq!(studio.play_sample_rate(), 44_100, "AUTO falls back to the server rate");
        assert_eq!(studio.driver_config().sample_rate, 44_100);
        assert_eq!(AppSettings::load(Some(config.clone())).preferred_sample_rate, None);
        studio.backend = Backend::Alsa;
        assert!(!studio.follows_stream_rate(), "ALSA on AUTO keeps today's behaviour");
        let (line, warning) = studio.audio_status_line();
        assert!(line.starts_with("IDLE · 44100 HZ"), "{line}");
        assert!(!warning);
        fs::remove_dir_all(config).unwrap();
    }

    #[test]
    fn backend_choice_persists() {
        let config = temp_config("backend");
        assert_eq!(load_backend(Some(&config)), None, "nothing saved yet");
        let mut studio = Studio::with_sample_rate(48_000);
        studio.settings.config_dir = Some(config.clone());
        studio.set_backend(Backend::Jack);
        assert_eq!(studio.backend, Backend::Jack);
        assert_eq!(load_backend(Some(&config)), Some(Backend::Jack));
        studio.set_backend(Backend::Alsa);
        assert_eq!(load_backend(Some(&config)), Some(Backend::Alsa));
        fs::write(config.join("audio-backend"), "nonsense").unwrap();
        assert_eq!(load_backend(Some(&config)), None, "an unknown value is ignored");
        fs::remove_dir_all(config).unwrap();
    }

    #[test]
    fn library_side_pref_round_trips_and_defaults_to_left() {
        let config = temp_config("library-side");
        assert_eq!(load_library_side(None), LibrarySide::Left);
        assert_eq!(load_library_side(Some(&config)), LibrarySide::Left, "missing file means LEFT");
        assert_eq!(AppSettings::load(Some(config.clone())).library_side, LibrarySide::Left);
        let mut studio = Studio::with_sample_rate(48_000);
        studio.settings.config_dir = Some(config.clone());
        studio.set_library_side(LibrarySide::Right);
        assert_eq!(studio.settings.library_side, LibrarySide::Right);
        assert_eq!(AppSettings::load(Some(config.clone())).library_side, LibrarySide::Right);
        studio.set_library_side(LibrarySide::Left);
        assert_eq!(load_library_side(Some(&config)), LibrarySide::Left);
        fs::write(config.join("library-side"), "sideways").unwrap();
        assert_eq!(load_library_side(Some(&config)), LibrarySide::Left, "an unknown value means LEFT");
        fs::remove_dir_all(config).unwrap();
    }

    #[test]
    fn autosave_keep_pref_is_used_by_rotation() {
        let config = temp_config("autosave-keep");
        let mut studio = Studio::with_sample_rate(48_000);
        studio.settings.config_dir = Some(config.clone());
        studio.set_autosave_keep(3);
        studio.set_autosave_keep(7); // not offered: ignored
        assert_eq!(studio.settings.autosave_keep, 3);
        assert_eq!(AppSettings::load(Some(config.clone())).autosave_keep, 3);
        let dir = config.join("autosaves");
        for second in 0..6u64 {
            write_autosave(&dir, b"{}", 2_000 + second, studio.settings.autosave_keep).unwrap();
        }
        let written: Vec<u64> = list_autosaves(&dir, Path::new("")).iter().map(|entry| entry.written).collect();
        assert_eq!(written, vec![2_005, 2_004, 2_003]);
        assert_eq!(AppSettings::load(None).autosave_keep, AUTOSAVE_KEEP_DEFAULT);
        fs::remove_dir_all(config).unwrap();
    }

    #[test]
    fn show_guide_again_clears_the_marker_and_opens_the_guide() {
        let config = temp_config("guide");
        fs::write(config.join("tutorial-seen"), b"1").unwrap();
        let mut studio = Studio::with_sample_rate(48_000);
        studio.settings.config_dir = Some(config.clone());
        studio.show_tutorial = false;
        studio.show_guide_again();
        assert!(studio.show_tutorial);
        assert!(!config.join("tutorial-seen").exists());
        fs::remove_dir_all(config).unwrap();
    }
}
