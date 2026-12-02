// SPDX-License-Identifier: GPL-3.0-or-later
//! The VST3 worker's main thread (launch 03): the editor (`IPlugView` with
//! `kPlatformTypeX11EmbedWindowID`, through `vst3-host`) in Rusty's own X11
//! window, and the Linux `IRunLoop` timers/fds the editor registers.
use crate::editor_window::{EditorWindow, WindowEvent};
use crate::worker_link::{MainJob, MainLink, MainReply, WakeReader, poll_fds};
use daw_engine::plugin_editor::{EditorCommand, EditorFailure, Notice, notice};
use std::os::fd::AsRawFd;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use vst3_host::Plugin;

/// VSTGUI editors paint only when the run loop is serviced: ~60 Hz.
const RUN_LOOP_PERIOD: Duration = Duration::from_millis(16);
const IDLE_POLL: Duration = Duration::from_millis(100);

struct OpenEditor {
    window: EditorWindow,
    resizable: bool,
    announced: bool,
}

pub struct MainLoop {
    link: MainLink,
    wake: WakeReader,
    editor: Option<OpenEditor>,
}

fn lock(plugin: &Mutex<Plugin>) -> MutexGuard<'_, Plugin> {
    match plugin.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

impl MainLoop {
    pub fn new(link: MainLink, wake: WakeReader) -> Self {
        Self {
            link,
            wake,
            editor: None,
        }
    }

    pub fn run(&mut self, plugin: &Mutex<Plugin>) {
        loop {
            while let Ok(job) = self.link.jobs.try_recv() {
                match job {
                    MainJob::Editor(EditorCommand::Open { title }) => self.open(plugin, &title),
                    MainJob::Editor(EditorCommand::Close) => self.close(plugin, true),
                    // The VST3 audio thread does its own state and values.
                    MainJob::SaveState | MainJob::ParamReport { .. } => {}
                }
            }
            if self.link.done.load(Ordering::Acquire) {
                break;
            }
            self.window_events(plugin);
            if self.editor.is_some() {
                let mut plugin = lock(plugin);
                plugin.service_run_loop();
                let resize = plugin.take_editor_resize_request();
                drop(plugin);
                if let (Some((width, height)), Some(editor)) = (resize, self.editor.as_mut()) {
                    let _ = editor.window.resize(
                        width.max(1) as u32,
                        height.max(1) as u32,
                        editor.resizable,
                    );
                }
            }
            let mut polled = vec![(self.wake.as_raw_fd(), libc::POLLIN)];
            if let Some(editor) = &self.editor {
                polled.push((editor.window.as_raw_fd(), libc::POLLIN));
            }
            let timeout = if self.editor.is_some() {
                RUN_LOOP_PERIOD
            } else {
                IDLE_POLL
            };
            if poll_fds(&polled, timeout)[0] != 0 {
                self.wake.drain();
            }
        }
        self.close(plugin, false);
    }

    fn notice(&self, kind: u8, value: u32) {
        self.link.reply(MainReply::Notice(Notice { kind, value }));
    }

    fn open(&mut self, plugin: &Mutex<Plugin>, title: &str) {
        if self.editor.is_some() {
            return self.notice(notice::EDITOR_OPEN, 0);
        }
        let _busy = self.link.busy();
        if !lock(plugin).has_editor() {
            return self.notice(notice::EDITOR_FAILED, EditorFailure::NoEditor as u32);
        }
        let mut window = match EditorWindow::create(title, 640, 480, false) {
            Ok(window) => window,
            Err(_) => {
                return self.notice(notice::EDITOR_FAILED, EditorFailure::NoDisplay as u32);
            }
        };
        let mut guard = lock(plugin);
        // SAFETY: on Linux vst3-host passes this value to `IPlugView::attached`
        // as an X11 window id (kPlatformTypeX11EmbedWindowID); the window
        // lives until `close` has detached the view.
        let parent = unsafe { vst3_host::WindowHandle::from_raw(window.id() as usize as *mut _) };
        if guard.open_editor(parent).is_err() {
            return self.notice(notice::EDITOR_FAILED, EditorFailure::Refused as u32);
        }
        let size = guard.attached_editor_size().ok().flatten();
        let resizable = guard.attached_editor_can_resize().unwrap_or(false);
        drop(guard);
        let (width, height) = size.unwrap_or((640, 480));
        let shown = window
            .resize(width.max(1) as u32, height.max(1) as u32, resizable)
            .and_then(|()| window.set_resizable(resizable))
            .and_then(|()| window.map());
        if shown.is_err() {
            let _ = lock(plugin).close_editor();
            return self.notice(notice::EDITOR_FAILED, EditorFailure::Refused as u32);
        }
        self.editor = Some(OpenEditor {
            window,
            resizable,
            announced: false,
        });
    }

    fn close(&mut self, plugin: &Mutex<Plugin>, tell: bool) {
        if let Some(editor) = self.editor.take() {
            let _busy = self.link.busy();
            let _ = lock(plugin).close_editor();
            // The window goes only after the view was detached from it.
            drop(editor);
        }
        if tell {
            self.notice(notice::EDITOR_CLOSED, 0);
        }
    }

    fn window_events(&mut self, plugin: &Mutex<Plugin>) {
        let events = match self
            .editor
            .as_mut()
            .map(|editor| editor.window.poll_events())
        {
            Some(Ok(events)) => events,
            Some(Err(_)) => vec![WindowEvent::CloseRequested],
            None => return,
        };
        for event in events {
            match event {
                WindowEvent::CloseRequested => return self.close(plugin, true),
                WindowEvent::Mapped => {
                    if let Some(editor) = self.editor.as_mut()
                        && !editor.announced
                    {
                        editor.announced = true;
                        self.notice(notice::EDITOR_OPEN, 0);
                    }
                }
                WindowEvent::Resized(width, height) => {
                    let Some(editor) = self.editor.as_mut() else {
                        continue;
                    };
                    if !editor.resizable {
                        continue;
                    }
                    let accepted = lock(plugin).resize_editor(width as i32, height as i32);
                    if let Ok((w, h)) = accepted
                        && (w as u32, h as u32) != (width, height)
                    {
                        let _ = editor.window.resize(w.max(1) as u32, h.max(1) as u32, true);
                    }
                }
            }
        }
    }
}
