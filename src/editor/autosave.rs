// Autosave: saves scene + story 1 s after the last change (never during Play)
use super::EditorApp;
use std::time::Instant;

pub struct Autosave {
    pub on: bool,
    due: Option<Instant>,
    backed_up: bool,
}

impl Default for Autosave {
    fn default() -> Self { Self { on: true, due: None, backed_up: false } }
}

impl EditorApp {
    pub(super) fn mark_dirty(&mut self) {
        self.autosave.due = Some(Instant::now());
    }

    fn autosave_now(&mut self) {
        if !self.autosave.backed_up {
            let p = self.file_name.clone();
            if std::path::Path::new(&p).exists() { let _ = std::fs::copy(&p, format!("{p}.bak")); }
            self.autosave.backed_up = true;
        }
        self.save();
        if self.status.starts_with("Saved") { self.status = "Autosaved".into(); }
    }

    pub(super) fn autosave_tick(&mut self) {
        if !self.autosave.on || self.playing { return; }
        let Some(t) = self.autosave.due else { return };
        if t.elapsed().as_secs_f32() < 1.0 { return; }
        self.autosave.due = None;
        self.autosave_now();
    }
}

impl Drop for EditorApp {
    fn drop(&mut self) {
        if self.autosave.on && self.autosave.due.is_some() && !self.playing { self.autosave_now(); }
    }
}
