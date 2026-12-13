// Auto-update from GitHub releases: checks at startup, installs the new DMG and restarts.
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

const REPO_FILE: &str = include_str!("../update_repo.txt");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone)]
enum St { Idle, Checking, UpToDate, Available { ver: String, url: String, notes: String }, Installing, Failed(String) }

static STATE: Mutex<St> = Mutex::new(St::Idle);
static STARTED: AtomicBool = AtomicBool::new(false);
static HIDDEN: AtomicBool = AtomicBool::new(false);
static MANUAL: AtomicBool = AtomicBool::new(false);

fn set(s: St) { *STATE.lock().unwrap_or_else(|e| e.into_inner()) = s; }
fn get() -> St { STATE.lock().unwrap_or_else(|e| e.into_inner()).clone() }

fn repo() -> Option<String> {
    let r = REPO_FILE.trim();
    (r.contains('/') && !r.contains(' ')).then(|| r.to_string())
}

fn parse(v: &str) -> Vec<u32> {
    v.trim_start_matches('v').split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).collect()
}

pub fn check_now(manual: bool) {
    MANUAL.store(manual, Ordering::Relaxed);
    HIDDEN.store(false, Ordering::Relaxed);
    let Some(repo) = repo() else {
        set(St::Failed("Updates are not set up yet (update_repo.txt is empty).".into()));
        return;
    };
    set(St::Checking);
    std::thread::spawn(move || set(check(&repo).unwrap_or_else(St::Failed)));
}

fn check(repo: &str) -> Result<St, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let out = Command::new("curl")
        .args(["-sL", "--max-time", "15", "-H", "Accept: application/vnd.github+json", "-H", "User-Agent: RayEngine", &url])
        .output().map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "Could not read the update info.".to_string())?;
    let tag = v["tag_name"].as_str().ok_or("No releases found.")?.to_string();
    if parse(&tag) <= parse(VERSION) { return Ok(St::UpToDate); }
    let dmg = v["assets"].as_array()
        .and_then(|a| a.iter().find(|x| x["name"].as_str().map(|n| n.ends_with(".dmg")).unwrap_or(false)))
        .and_then(|x| x["browser_download_url"].as_str())
        .ok_or("The new release has no DMG attached.")?;
    Ok(St::Available { ver: tag, url: dmg.to_string(), notes: v["body"].as_str().unwrap_or("").to_string() })
}

fn app_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().find(|p| p.extension().map(|e| e == "app").unwrap_or(false)).map(|p| p.to_path_buf())
}

fn ok(c: &mut Command, what: &str) -> Result<(), String> {
    let o = c.output().map_err(|e| format!("{what}: {e}"))?;
    if o.status.success() { return Ok(()); }
    Err(format!("{what} failed: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("")))
}

fn install(url: &str) -> Result<(), String> {
    let dest = app_bundle().ok_or("You are running from source - pull the new code instead.")?;
    let tmp = std::env::temp_dir();
    let (dmg, mnt) = (tmp.join("rayengine_update.dmg"), tmp.join("rayengine_update_mnt"));
    ok(Command::new("curl").args(["-sL", "--fail", "-o"]).arg(&dmg).arg(url), "Download")?;
    let _ = Command::new("hdiutil").arg("detach").arg(&mnt).arg("-force").output();
    ok(Command::new("hdiutil").args(["attach", "-nobrowse", "-readonly", "-mountpoint"]).arg(&mnt).arg(&dmg), "Opening the DMG")?;
    let src = std::fs::read_dir(&mnt).map_err(|e| e.to_string())?.flatten().map(|e| e.path())
        .find(|p| p.extension().map(|e| e == "app").unwrap_or(false));
    let (new, old) = (dest.with_extension("app.new"), dest.with_extension("app.old"));
    let _ = std::fs::remove_dir_all(&new);
    let _ = std::fs::remove_dir_all(&old);
    let copied = match &src {
        Some(s) => ok(Command::new("ditto").arg(s).arg(&new), "Copying the new version"),
        None => Err("No app found in the DMG.".into()),
    };
    let _ = Command::new("hdiutil").arg("detach").arg(&mnt).arg("-force").output();
    let _ = std::fs::remove_file(&dmg);
    copied?;
    std::fs::rename(&dest, &old).map_err(|e| format!("Could not replace the app: {e}"))?;
    if let Err(e) = std::fs::rename(&new, &dest) {
        let _ = std::fs::rename(&old, &dest);
        return Err(format!("Could not install: {e}"));
    }
    let _ = std::fs::remove_dir_all(&old);
    let _ = Command::new("open").arg("-n").arg(&dest).spawn();
    std::process::exit(0);
}

pub fn ui(ctx: &egui::Context) {
    if !STARTED.swap(true, Ordering::Relaxed) && repo().is_some() && app_bundle().is_some()
        && crate::projects::export::bundled_game().is_none() {
        check_now(false);
    }
    if HIDDEN.load(Ordering::Relaxed) { return; }
    let st = get();
    let manual = MANUAL.load(Ordering::Relaxed);
    let show = match &st {
        St::Idle => false,
        St::Checking | St::UpToDate | St::Failed(_) => manual,
        St::Available { .. } | St::Installing => true,
    };
    if !show { return; }
    if matches!(st, St::Checking | St::Installing) { ctx.request_repaint_after(std::time::Duration::from_millis(250)); }
    egui::Area::new(egui::Id::new("updater")).order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_TOP, [-14.0, 40.0]).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).inner_margin(10.0).show(ui, |ui| {
            ui.set_max_width(320.0);
            match &st {
                St::Checking => { ui.horizontal(|ui| { ui.spinner(); ui.label("Checking for updates..."); }); }
                St::UpToDate => {
                    ui.label(format!("You have the newest version (v{VERSION})."));
                    if ui.button("OK").clicked() { HIDDEN.store(true, Ordering::Relaxed); }
                }
                St::Failed(e) => {
                    ui.label(RichText::new("Update check failed").strong());
                    ui.label(e);
                    if ui.button("OK").clicked() { HIDDEN.store(true, Ordering::Relaxed); }
                }
                St::Installing => { ui.horizontal(|ui| { ui.spinner(); ui.label("Downloading and installing... the app will restart."); }); }
                St::Available { ver, url, notes } => {
                    ui.label(RichText::new(format!("Update available: {ver}")).strong());
                    ui.label(RichText::new(format!("You have v{VERSION}")).small().weak());
                    if !notes.trim().is_empty() {
                        egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| { ui.label(notes); });
                    }
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("Install & restart").strong()).clicked() {
                            let url = url.clone();
                            set(St::Installing);
                            std::thread::spawn(move || { if let Err(e) = install(&url) { set(St::Failed(e)); MANUAL.store(true, Ordering::Relaxed); } });
                        }
                        if ui.button("Later").clicked() { HIDDEN.store(true, Ordering::Relaxed); }
                    });
                }
                St::Idle => {}
            }
        });
    });
}
