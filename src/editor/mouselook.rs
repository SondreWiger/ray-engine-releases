// Play mode mouse look: captured, hidden cursor; Esc or dialogue frees it
use super::EditorApp;
use eframe::egui;

const SENSITIVITY: f32 = 0.0025;

impl EditorApp {
    pub(super) fn mouse_look(&mut self, ctx: &egui::Context) {
        if !self.playing { self.mouse_locked = false; }
        if self.playing && ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.mouse_locked = false; }
        let in_dialogue = self.story_play.as_ref().map(|s| s.wants_cursor()).unwrap_or(false);
        let lock = self.playing && self.mouse_locked && !in_dialogue;

        if lock != self.cursor_now {
            let grab = if lock { egui::viewport::CursorGrab::Locked } else { egui::viewport::CursorGrab::None };
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(grab));
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(!lock));
            self.cursor_now = lock;
        }

        if lock {
            let mut d = ctx.input(|i| {
                i.events.iter().fold(egui::Vec2::ZERO, |acc, e| match e {
                    egui::Event::MouseMoved(v) => acc + *v,
                    _ => acc,
                })
            });
            if d == egui::Vec2::ZERO { d = ctx.input(|i| i.pointer.delta()); }
            self.camera.yaw += d.x * SENSITIVITY;
            self.camera.pitch = (self.camera.pitch - d.y * SENSITIVITY).clamp(-1.5, 1.5);
        }

        if self.playing {
            let text = if lock { "Esc: free the mouse" } else { "Click the game view to look around with the mouse" };
            egui::Area::new(egui::Id::new("mouselook_hint"))
                .anchor(egui::Align2::CENTER_TOP, [0.0, 70.0])
                .interactable(false)
                .show(ctx, |ui| {
                    ui.label(egui::RichText::new(text).small().color(egui::Color32::from_white_alpha(170)));
                });
        }
    }
}
