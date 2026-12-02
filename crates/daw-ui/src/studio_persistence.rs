// SPDX-License-Identifier: GPL-3.0-or-later
// Durable project saves and recoverable background snapshots. No project
// or audio data is overwritten until a complete temporary file is synced.
use std::io::Write;
use std::hash::{Hash,Hasher};
use std::sync::mpsc as autosave_mpsc;
use std::time::Instant;

fn atomic_save_project(path:&Path, bytes:&[u8])->Result<(),String> {
    let Some(dir)=path.parent() else {return Err("Project path has no parent directory".into())};
    let timestamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_err(|e|e.to_string())?.as_nanos();
    let filename=path.file_name().unwrap_or_default().to_string_lossy();
    let tmp=dir.join(format!(".{filename}.{}.{}.tmp",std::process::id(),timestamp));
    let result=(||->Result<(),String>{
        let mut file=std::fs::OpenOptions::new()
            .write(true).create_new(true).open(&tmp)
            .map_err(|e|format!("Create save tempfile {}: {e}",tmp.display()))?;
        file.write_all(bytes).map_err(|e|format!("Write save tempfile: {e}"))?;
        file.sync_all().map_err(|e|format!("Sync save tempfile: {e}"))?;
        drop(file);
        std::fs::rename(&tmp,path).map_err(|e|format!("Commit project save: {e}"))?;
        Ok(())
    })();
    if result.is_err(){let _=std::fs::remove_file(&tmp);}
    result
}

/// How many autosaves each project keeps unless Settings > GENERAL says
/// otherwise.
const AUTOSAVE_KEEP_DEFAULT: usize = 5;

/// A save running on a background thread.
struct SaveJob {
    path: PathBuf,
    revision: u64,
    started: Instant,
    rx: autosave_mpsc::Receiver<Result<usize, String>>,
}

/// One autosave offered by File → Recover.
#[derive(Clone, Debug, PartialEq)]
struct AutosaveEntry {
    path: PathBuf,
    /// Seconds since the Unix epoch when it was written.
    written: u64,
    bytes: u64,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// "just now", "4 min ago", "3 h ago", "2 days ago".
fn age_label(written: u64, now: u64) -> String {
    let age = now.saturating_sub(written);
    match age {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", age / 60),
        3600..=86_399 => format!("{} h ago", age / 3600),
        _ => format!("{} days ago", age / 86_400),
    }
}

/// Autosaves in `dir` plus the single-file autosave older builds wrote at
/// `legacy`, newest first.
fn list_autosaves(dir: &Path, legacy: &Path) -> Vec<AutosaveEntry> {
    let entry = |path: PathBuf| {
        let meta = std::fs::metadata(&path).ok()?;
        let written = path.file_name()?.to_str()?
            .strip_prefix("autosave-")
            .and_then(|rest| rest.strip_suffix(".slate.json"))
            .and_then(|secs| secs.parse().ok())
            .or_else(|| meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()
                .map(|d| d.as_secs()))?;
        Some(AutosaveEntry { path, written, bytes: meta.len() })
    };
    let mut list: Vec<AutosaveEntry> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .map(|item| item.path())
        .filter(|path| path.file_name().and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("autosave-") && n.ends_with(".slate.json")))
        .filter_map(entry)
        .collect();
    if legacy.is_file() { list.extend(entry(legacy.to_path_buf())); }
    list.sort_by(|a, b| b.written.cmp(&a.written).then_with(|| b.path.cmp(&a.path)));
    list
}

/// Delete all but the newest `keep` autosaves in `dir`.
fn rotate_autosaves(dir: &Path, keep: usize) {
    for old in list_autosaves(dir, Path::new("")).into_iter().skip(keep) {
        let _ = std::fs::remove_file(old.path);
    }
}

/// Write a fresh timestamped autosave into `dir` and rotate. Runs on the
/// autosave thread.
fn write_autosave(dir: &Path, bytes: &[u8], now: u64, keep: usize) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut path = dir.join(format!("autosave-{now}.slate.json"));
    let mut bump = now;
    while path.exists() {
        bump += 1;
        path = dir.join(format!("autosave-{bump}.slate.json"));
    }
    atomic_save_project(&path, bytes)?;
    rotate_autosaves(dir, keep);
    Ok(path)
}

impl Studio {
    /// Folder holding this project's rotating autosaves.
    fn autosave_dir(&self) -> PathBuf {
        let legacy = self.autosave_path();
        let name = legacy.file_name().unwrap_or_default().to_string_lossy().into_owned();
        legacy.with_file_name(name.trim_end_matches(".slate.json"))
    }

    /// The single autosave file older builds wrote; still offered by
    /// Recover.
    fn autosave_path(&self)->PathBuf {
        let base=std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
            .join(".local/share/rustie/autosaves");
        let name=self.project.name.chars()
            .filter(|c|c.is_ascii_alphanumeric() || *c=='-' || *c=='_')
            .take(28).collect::<String>();
        let name=if name.is_empty(){"Untitled"}else{&name};
        let mut hasher=std::collections::hash_map::DefaultHasher::new();
        self.project_path.as_ref().map(|p|p.to_string_lossy().to_string())
            .unwrap_or_else(||self.project.name.clone()).hash(&mut hasher);
        base.join(format!("{name}-{:016x}.slate.json",hasher.finish()))
    }

    /// Save on a background thread from a shared snapshot. The UI thread
    /// only brings the snapshot up to date (changed tracks are copied).
    fn start_save(&mut self, path: PathBuf) {
        let snapshot = self.history.snapshot(&mut self.project);
        let (tx, rx) = autosave_mpsc::channel();
        let target = path.clone();
        std::thread::spawn(move || {
            let result = snapshot.to_json(true)
                .map_err(|e| format!("Serialize project: {e}"))
                .and_then(|bytes| atomic_save_project(&target, &bytes).map(|()| bytes.len()));
            let _ = tx.send(result);
        });
        self.status = format!("Saving {}…", path.display());
        self.save_job = Some(SaveJob { path, revision: self.history.revision(),
            started: Instant::now(), rx });
    }

    fn finish_save(&mut self, job: SaveJob, result: Result<usize, String>) {
        match result {
            Ok(bytes) => {
                if self.project_path.as_ref() != Some(&job.path) { self.read_only = None; }
                self.project_path = Some(job.path.clone());
                self.status = format!("Saved {} ({} KB, {} ms)", job.path.display(),
                    bytes.div_ceil(1024), job.started.elapsed().as_millis());
                // Edits made while the thread wrote stay unsaved.
                if self.history.revision() == job.revision { self.dirty = false; }
            }
            Err(error) => {
                self.status = "Operation failed".into();
                self.error = Some(error);
            }
        }
    }

    fn poll_save(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.save_job else { return };
        match job.rx.try_recv() {
            Ok(result) => {
                let job = self.save_job.take().expect("checked above");
                self.finish_save(job, result);
            }
            Err(autosave_mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(30)),
            Err(autosave_mpsc::TryRecvError::Disconnected) => {
                self.save_job = None;
                self.error = Some("Save stopped unexpectedly; the previous file is unchanged".into());
            }
        }
    }

    /// Block until a running save finishes (quit, tests).
    fn wait_for_save(&mut self) {
        let Some(job) = self.save_job.take() else { return };
        let result = job.rx.recv_timeout(Duration::from_secs(30))
            .unwrap_or_else(|_| Err("Save did not finish".into()));
        self.finish_save(job, result);
    }

    fn poll_autosave(&mut self,ctx:&egui::Context){
        if let Some(result)=self.autosave_job.as_ref().and_then(|rx|rx.try_recv().ok()){
            self.autosave_job=None;
            match result {
                Ok(_) => {}, // Do not replace useful UI status text with periodic autosave noise.
                Err(err)=>{self.error=Some(format!("Autosave warning: {err}"));}
            }
        }
        if !self.dirty || self.autosave_job.is_some() || self.recorder.is_some(){return;}
        if self.history.revision()==self.autosaved_revision {return;}
        if self.last_autosave.elapsed()<Duration::from_secs(60){
            ctx.request_repaint_after(Duration::from_secs(5));
            return;
        }
        let snapshot=self.history.snapshot(&mut self.project);
        let dir=self.autosave_dir();
        let keep=self.settings.autosave_keep;
        let (tx,rx)=autosave_mpsc::channel();
        self.autosave_job=Some(rx);
        self.last_autosave=Instant::now();
        std::thread::spawn(move||{
            // Compact JSON: autosaves are for recovery, not for reading.
            let result=snapshot.to_json(false)
                .and_then(|data|write_autosave(&dir,&data,unix_now(),keep));
            let _=tx.send(result);
        });
        self.autosaved_revision=self.history.revision();
        ctx.request_repaint_after(Duration::from_millis(50));
    }

    /// File → Recover: list this project's autosaves to choose from.
    fn recover_autosave(&mut self){
        let list=list_autosaves(&self.autosave_dir(),&self.autosave_path());
        if list.is_empty(){
            self.error=Some("No autosave found for the current project".into());return;
        }
        self.recover_list=Some(list);
    }

    fn recover_from(&mut self, path: PathBuf) {
        self.load_project_path(path.clone());
        if self.error.is_none(){
            self.project_path=None; // Save As, don't overwrite recovery file accidentally.
            self.dirty=true;
            self.status=format!("Recovered {}; use Save As to keep it",path.display());
        }
    }

    fn recover_window(&mut self, ctx: &egui::Context) {
        let Some(list) = self.recover_list.clone() else { return };
        let mut open = true;
        let mut chosen = None;
        let now = unix_now();
        egui::Window::new("RECOVER AUTOSAVE").open(&mut open).collapsible(false)
            .resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
                ui.label(egui::RichText::new("Newest first. Opening one keeps it unsaved, so use Save As to keep it.")
                    .font(eg_mono(10.0)).color(EG_ASH));
                ui.add_space(6.0);
                for (index, entry) in list.iter().enumerate() {
                    let text = format!("{}  ·  {} KB{}", age_label(entry.written, now),
                        entry.bytes.div_ceil(1024), if index == 0 { "  ·  NEWEST" } else { "" });
                    if ui.button(text).on_hover_text(entry.path.display().to_string()).clicked() {
                        chosen = Some(entry.path.clone());
                    }
                }
            });
        if let Some(path) = chosen {
            self.recover_list = None;
            self.recover_from(path);
        } else if !open {
            self.recover_list = None;
        }
    }
}

#[cfg(test)]
mod persistence_tests {
    use super::*;
    #[test]
    fn atomic_save_preserves_complete_file_and_leaves_no_temps(){
        let base=std::env::temp_dir().join(format!("rustie-atomic-save-{}",std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let dest=base.join("recording-project.slate.json");
        std::fs::write(&dest,b"{old}").unwrap();
        let next=b"{\"project\":\"new\",\"tracks\":[1,2,3]}";
        atomic_save_project(&dest,next).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(),next);
        assert_eq!(std::fs::read_dir(&base).unwrap().count(),1);
        let _=std::fs::remove_file(dest);
        let _=std::fs::remove_dir(base);
    }
}
