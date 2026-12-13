// Player mode: used by exported games
use super::EditorApp;

impl EditorApp {
    pub fn player(scene_path: &std::path::Path, title: String) -> Self {
        let mut e = Self::open_project(scene_path);
        e.player_mode = true;
        e.player_title = Some(title);
        e.autosave.on = false;
        e.toggle_play();
        e
    }

    pub fn is_player(&self) -> bool { self.player_mode }
}
