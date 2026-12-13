// Undo / redo: a snapshot of the editable scene + story after every change
use super::EditorApp;
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};

const MAX: usize = 60;

#[derive(Default)]
pub struct History {
    committed: Option<String>,
    undo: Vec<String>,
    redo: Vec<String>,
}

type Snap = (
    Vec<crate::scene::Object>,
    Vec<crate::scene::Light>,
    crate::lighting::Environment,
    crate::style::Style,
    Vec<crate::scripting::Script>,
    crate::story::Story,
);

impl EditorApp {
    fn snapshot(&self) -> String {
        let s = &self.scene;
        serde_json::to_string(&(&s.objects, &s.lights, &s.env, &s.style, &s.scripts, &self.story))
            .unwrap_or_default()
    }

    fn restore(&mut self, snap: &str) {
        if let Ok((o, l, e, st, sc, story)) = serde_json::from_str::<Snap>(snap) {
            self.scene.objects = o;
            self.scene.lights = l;
            self.scene.env = e;
            self.scene.style = st;
            self.scene.scripts = sc;
            self.story = story;
        }
        if self.selected.map(|i| i >= self.scene.objects.len()).unwrap_or(false) {
            self.selected = None;
        }
    }

    pub(super) fn undo(&mut self) {
        if self.playing { return; }
        let Some(prev) = self.history.undo.pop() else {
            self.status = "Nothing to undo".into();
            return;
        };
        let cur = self.snapshot();
        self.history.redo.push(cur);
        self.restore(&prev);
        self.history.committed = Some(prev); self.mark_dirty();
        self.status = format!("Undo ({} more)", self.history.undo.len());
    }

    pub(super) fn redo(&mut self) {
        if self.playing { return; }
        let Some(next) = self.history.redo.pop() else {
            self.status = "Nothing to redo".into();
            return;
        };
        let cur = self.snapshot();
        self.history.undo.push(cur);
        self.restore(&next);
        self.history.committed = Some(next); self.mark_dirty();
        self.status = format!("Redo ({} more)", self.history.redo.len());
    }

    pub(super) fn track_history(&mut self, ctx: &egui::Context) {
        if self.playing { return; }
        if !ctx.wants_keyboard_input() {
            let shift_cmd = Modifiers::COMMAND | Modifiers::SHIFT;
            let redo = ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(shift_cmd, Key::Z)));
            let undo = ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::Z)));
            if redo { self.redo(); return; }
            if undo { self.undo(); return; }
        }
        // Only compare at moments where an edit can finish: mouse released, key pressed, text typed
        let moment = ctx.input(|i| {
            i.pointer.any_released()
                || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. } | egui::Event::Text(_)))
        });
        if !moment && self.history.committed.is_some() { return; }
        let now = self.snapshot();
        match &self.history.committed {
            None => self.history.committed = Some(now),
            Some(c) if *c != now => {
                if let Some(old) = self.history.committed.replace(now) {
                    self.history.undo.push(old);
                }
                if self.history.undo.len() > MAX { self.history.undo.remove(0); }
                self.history.redo.clear(); self.mark_dirty();
            }
            _ => {}
        }
    }
}
