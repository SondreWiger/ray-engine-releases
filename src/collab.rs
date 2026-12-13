//! Team editing through GitLab: the scene (including scripts) is saved to a git repo every few
//! seconds, merged with teammates' changes and pushed.
use crate::scene::Scene;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Receiver};

const SETTINGS_FILE: &str = "collab_settings.json";
const SCENE_FILE: &str = "scene.json";

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Saved { repo_url: String, user: String, email: String, folder: String, interval: f32, auto_sync: bool }

impl Default for Saved {
    fn default() -> Self {
        let user = std::env::var("USER").unwrap_or_else(|_| "me".into());
        Self { repo_url: String::new(), email: format!("{user}@example.com"), user,
               folder: "team_project".into(), interval: 5.0, auto_sync: true }
    }
}

struct Reply { scene: Option<String>, people: Vec<String>, log: Vec<String> }

pub struct Collab {
    pub open: bool,
    s: Saved,
    token: String,
    connected: bool,
    status: String,
    log: Vec<String>,
    people: Vec<String>,
    timer: f32,
    written: String,
    first_load: bool,
    job: Option<Receiver<Result<Reply, String>>>,
    pending: Option<String>,
}

impl Default for Collab {
    fn default() -> Self {
        let s = std::fs::read_to_string(SETTINGS_FILE).ok()
            .and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self { open: false, s, token: String::new(), connected: false, status: "Not connected".into(),
               log: Vec::new(), people: Vec::new(), timer: 0.0, written: String::new(), first_load: false,
               job: None, pending: None }
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git").args(args).current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0") // never hang waiting for a password
        .output().map_err(|e| format!("Could not run git: {e}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if out.status.success() { Ok(text) } else { Err(text) }
}

fn auth_url(url: &str, token: &str) -> String {
    let t = token.trim();
    match url.strip_prefix("https://") {
        Some(rest) if !t.is_empty() => { let user = if rest.starts_with("github.com") { "x-access-token" } else { "oauth2" }; format!("https://{user}:{t}@{rest}") }
        _ => url.to_string(),
    }
}

fn people(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = git(dir, &["log", "--since=15.minutes.ago", "--format=%an"]).unwrap_or_default()
        .lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    v.sort();
    v.dedup();
    v
}

/// 3-way merge of JSON text using git: keeps both sides' changes, our side wins on clashes
fn merge3(dir: &Path, base: &str, ours: &str, theirs: &str) -> String {
    let g = dir.join(".git");
    let (b, o, t) = (g.join("m_base.json"), g.join("m_ours.json"), g.join("m_theirs.json"));
    if std::fs::write(&b, base).is_err() || std::fs::write(&o, ours).is_err() || std::fs::write(&t, theirs).is_err() {
        return ours.to_string();
    }
    let out = Command::new("git").args(["merge-file", "-p", "--ours"]).arg(&o).arg(&b).arg(&t).output();
    match out {
        Ok(out) if !out.stdout.is_empty() => String::from_utf8_lossy(&out.stdout).to_string(),
        _ => ours.to_string(),
    }
}

impl Collab {
    fn dir(&self) -> PathBuf { PathBuf::from(&self.s.folder) }

    fn push_log(&mut self, l: impl Into<String>) {
        self.log.push(l.into());
        if self.log.len() > 200 { self.log.remove(0); }
    }

    fn connect(&mut self) {
        if let Ok(t) = serde_json::to_string_pretty(&self.s) { let _ = std::fs::write(SETTINGS_FILE, t); }
        let url = auth_url(&self.s.repo_url, &self.token);
        let has_token = !self.token.trim().is_empty();
        let (dir, user, email) = (self.dir(), self.s.user.clone(), self.s.email.clone());
        let (tx, rx) = channel();
        self.job = Some(rx);
        self.first_load = true;
        self.status = "Connecting...".into();
        std::thread::spawn(move || {
            let r = (|| -> Result<Reply, String> {
                let mut log = Vec::new();
                if !dir.join(".git").exists() {
                    git(Path::new("."), &["clone", &url, dir.to_str().unwrap_or("team_project")])?;
                    log.push("Cloned the repository".to_string());
                } else if has_token {
                    let _ = git(&dir, &["remote", "set-url", "origin", &url]);
                }
                git(&dir, &["config", "user.name", &user])?;
                git(&dir, &["config", "user.email", &email])?;
                let _ = git(&dir, &["pull", "--no-rebase", "--no-edit", "-X", "ours"]);
                Ok(Reply { scene: std::fs::read_to_string(dir.join(SCENE_FILE)).ok(), people: people(&dir), log })
            })();
            let _ = tx.send(r);
        });
    }

    fn start_sync(&mut self, scene: &Scene) {
        let json = match serde_json::to_string_pretty(scene) {
            Ok(j) => j,
            Err(e) => { self.status = format!("Could not save scene: {e}"); return; }
        };
        let dir = self.dir();
        if let Err(e) = std::fs::write(dir.join(SCENE_FILE), &json) {
            self.status = format!("Could not write scene: {e}");
            return;
        }
        self.written = json;
        let user = self.s.user.clone();
        let (tx, rx) = channel();
        self.job = Some(rx);
        std::thread::spawn(move || {
            let r = (|| -> Result<Reply, String> {
                let mut log = Vec::new();
                git(&dir, &["add", "-A"])?;
                if git(&dir, &["commit", "-m", &format!("Sync from {user}")]).is_ok() {
                    log.push("Committed local changes".to_string());
                }
                if let Err(e) = git(&dir, &["pull", "--no-rebase", "--no-edit", "-X", "ours"]) {
                    if e.contains("CONFLICT") || e.contains("conflict") {
                        let _ = git(&dir, &["merge", "--abort"]);
                        log.push("Merge conflict - kept your version for now".to_string());
                    } else if !(e.contains("no tracking") || e.contains("couldn't find remote ref") || e.contains("no such ref")) {
                        log.push(format!("Pull: {}", e.lines().next().unwrap_or("")));
                    }
                }
                if let Err(e) = git(&dir, &["push", "-u", "origin", "HEAD"]) {
                    log.push(format!("Push failed: {}", e.lines().last().unwrap_or("")));
                }
                Ok(Reply { scene: std::fs::read_to_string(dir.join(SCENE_FILE)).ok(), people: people(&dir), log })
            })();
            let _ = tx.send(r);
        });
    }

    /// Call every frame: finishes syncs, applies teammates' changes, starts new syncs
    pub fn update(&mut self, scene: &mut Scene, playing: bool, dt: f32) {
        if let Some(res) = self.job.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.job = None;
            match res {
                Ok(r) => {
                    self.connected = true;
                    self.people = r.people;
                    for l in r.log { self.push_log(l); }
                    self.status = "Synced".into();
                    match r.scene { Some(t) => self.pending = Some(t), None => self.first_load = false }
                }
                Err(e) => {
                    self.status = format!("Error: {}", e.lines().next().unwrap_or("git failed"));
                    self.push_log(e);
                }
            }
        }

        if !playing {
            if let Some(theirs) = self.pending.take() {
                let current = serde_json::to_string_pretty(scene).unwrap_or_default();
                let merged = if self.first_load || current == self.written { theirs.clone() }
                             else { merge3(&self.dir(), &self.written, &current, &theirs) };
                if merged != current {
                    match serde_json::from_str::<Scene>(&merged) {
                        Ok(s) => { *scene = s; self.push_log("Received changes from the team"); }
                        Err(e) => self.push_log(format!("Could not read the team scene: {e}")),
                    }
                }
                self.written = theirs;
                self.first_load = false;
            }
        }

        if self.connected && self.s.auto_sync && !playing && self.job.is_none() && self.pending.is_none() {
            self.timer += dt;
            if self.timer >= self.s.interval { self.timer = 0.0; self.start_sync(scene); }
        }
    }

    pub fn window(&mut self, ctx: &egui::Context, scene: &mut Scene) {
        if !self.open { return; }
        let mut open = true;
        egui::Window::new("Team (GitHub / GitLab)").open(&mut open).default_width(430.0).show(ctx, |ui| {
            ui.label("1. Create an empty repo on GitHub (or a project on GitLab).\n2. Create an access token. GitHub: fine-grained token with Contents set to Read and write. GitLab: write_repository scope.\n3. Everyone enters the same repo URL and their own token, then clicks Connect.");
            ui.separator();
            egui::Grid::new("collab_grid").num_columns(2).show(ui, |ui| {
                ui.label("Repo URL");
                ui.add(egui::TextEdit::singleline(&mut self.s.repo_url).hint_text("https://github.com/you/game.git").desired_width(260.0));
                ui.end_row();
                ui.label("Access token");
                ui.add(egui::TextEdit::singleline(&mut self.token).password(true).desired_width(260.0));
                ui.end_row();
                ui.label("Your name");
                ui.add(egui::TextEdit::singleline(&mut self.s.user).desired_width(260.0));
                ui.end_row();
                ui.label("Email");
                ui.add(egui::TextEdit::singleline(&mut self.s.email).desired_width(260.0));
                ui.end_row();
                ui.label("Local folder");
                ui.add(egui::TextEdit::singleline(&mut self.s.folder).desired_width(260.0));
                ui.end_row();
            });
            ui.horizontal(|ui| {
                let idle = self.job.is_none();
                if ui.add_enabled(idle, egui::Button::new(if self.connected { "Reconnect" } else { "Connect" })).clicked() {
                    self.connect();
                }
                if ui.add_enabled(idle && self.connected, egui::Button::new("Sync now")).clicked() {
                    self.start_sync(scene);
                }
                if !idle { ui.spinner(); }
            });
            ui.checkbox(&mut self.s.auto_sync, "auto-sync");
            ui.add(egui::Slider::new(&mut self.s.interval, 2.0..=60.0).text("seconds between syncs"));
            ui.label(format!("Status: {}", self.status));
            if !self.people.is_empty() {
                ui.label("Active in the last 15 minutes:");
                for p in &self.people { ui.label(format!("  - {p}")); }
            }
            ui.separator();
            egui::ScrollArea::vertical().max_height(150.0).stick_to_bottom(true).show(ui, |ui| {
                for l in &self.log { ui.monospace(l); }
            });
        });
        self.open = open;
    }
}
