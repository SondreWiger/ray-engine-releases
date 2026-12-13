// Export a project as a standalone game: Mac .app + .dmg, Windows .exe (zip).
// The exported engine finds its bundled "game" folder and starts straight in Play mode.
use super::{open_folder, Project};
use eframe::egui::{self, RichText};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Scene path + title when this executable ships with a bundled game
pub fn bundled_game() -> Option<(PathBuf, String)> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    for g in [dir.join("../Resources/game"), dir.join("game")] {
        let scene = g.join("scene.json");
        if scene.exists() {
            let title = Project::load(&g).map(|p| p.name).unwrap_or_else(|| "Game".into());
            return Some((scene, title));
        }
    }
    None
}

#[derive(Default)]
pub struct ExportUi {
    open: bool,
    project: Option<Project>,
    name: String,
    mac: bool,
    win: bool,
    log: Arc<Mutex<Vec<String>>>,
    running: Arc<AtomicBool>,
}

impl ExportUi {
    pub fn open_for(&mut self, p: &Project) {
        self.open = true;
        self.project = Some(p.clone());
        self.name = p.name.trim_start_matches("Demo: ").to_string();
        self.mac = cfg!(target_os = "macos");
        if !self.mac { self.win = true; }
    }
}

fn safe_name(name: &str) -> String {
    let s: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '_').collect();
    let s = s.trim().to_string();
    if s.is_empty() { "Game".into() } else { s }
}

fn exports_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join("exports")
}

fn copy_game(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with('.') || n.ends_with(".bak") { continue; }
        let t = to.join(&n);
        if e.path().is_dir() { copy_game(&e.path(), &t)?; } else { fs::copy(e.path(), t)?; }
    }
    Ok(())
}

fn run(dir: &Path, prog: &str, args: &[String], say: &dyn Fn(String)) -> Result<(), String> {
    say(format!("$ {prog} {}", args.join(" ")));
    let out = Command::new(prog).args(args).current_dir(dir).output()
        .map_err(|e| format!("could not run {prog}: {e}"))?;
    let text = String::from_utf8_lossy(&out.stderr).to_string();
    let lines: Vec<&str> = text.lines().collect();
    for l in lines.iter().skip(lines.len().saturating_sub(6)) { say(format!("  {l}")); }
    if out.status.success() { Ok(()) } else { Err(format!("{prog} failed")) }
}

fn plist(name: &str, exe: &str) -> String {
    let id: String = exe.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>{name}</string>
  <key>CFBundleDisplayName</key><string>{name}</string>
  <key>CFBundleExecutable</key><string>{exe}</string>
  <key>CFBundleIdentifier</key><string>com.rayengine.{id}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>1.0</string>
  <key>CFBundleShortVersionString</key><string>1.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
"#)
}

fn export_mac(p: &Project, name: &str, say: &dyn Fn(String)) -> Result<PathBuf, String> {
    let out = exports_dir();
    let safe = safe_name(name);
    let stage = out.join(format!("{safe}_dmg"));
    let _ = fs::remove_dir_all(&stage);
    let app = stage.join(format!("{safe}.app"));
    let macos = app.join("Contents").join("MacOS");
    let res = app.join("Contents").join("Resources").join("game");
    fs::create_dir_all(&macos).map_err(|e| e.to_string())?;
    say("Copying the engine and your game...".into());
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    fs::copy(&exe, macos.join(&safe)).map_err(|e| e.to_string())?;
    copy_game(&p.dir, &res).map_err(|e| e.to_string())?;
    fs::write(app.join("Contents").join("Info.plist"), plist(name, &safe)).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    { let _ = std::os::unix::fs::symlink("/Applications", stage.join("Applications")); }
    let app_s = app.to_string_lossy().to_string();
    if run(&out, "codesign", &["--force".into(), "--deep".into(), "-s".into(), "-".into(), app_s], say).is_err() {
        say("  (signing failed - the app still works on this Mac)".into());
    }
    let dmg = out.join(format!("{safe}.dmg"));
    let _ = fs::remove_file(&dmg);
    run(&out, "hdiutil", &[
        "create".into(), "-volname".into(), name.into(),
        "-srcfolder".into(), stage.to_string_lossy().to_string(),
        "-ov".into(), "-format".into(), "UDZO".into(), dmg.to_string_lossy().to_string(),
    ], say)?;
    let final_app = out.join(format!("{safe}.app"));
    let _ = fs::remove_dir_all(&final_app);
    let _ = fs::rename(&app, &final_app);
    let _ = fs::remove_dir_all(&stage);
    Ok(dmg)
}

fn export_windows(p: &Project, name: &str, say: &dyn Fn(String)) -> Result<PathBuf, String> {
    let out = exports_dir();
    let safe = safe_name(name);
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let target = "x86_64-pc-windows-gnu";
    say("Building the Windows engine (the first time takes several minutes)...".into());
    let _ = run(&src, "rustup", &["target".into(), "add".into(), target.into()], say);
    run(&src, "cargo", &["build".into(), "--release".into(), "--target".into(), target.into()], say)
        .map_err(|e| format!("{e}\nYou probably need the Windows linker. In Terminal run:  brew install mingw-w64  then export again."))?;
    let exe = src.join("target").join(target).join("release").join("ray_engine.exe");
    let dir = out.join(format!("{safe}-windows"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    fs::copy(&exe, dir.join(format!("{safe}.exe"))).map_err(|e| format!("could not copy {}: {e}", exe.display()))?;
    copy_game(&p.dir, &dir.join("game")).map_err(|e| e.to_string())?;
    let zip = out.join(format!("{safe}-windows.zip"));
    let _ = fs::remove_file(&zip);
    run(&out, "zip", &["-r".into(), "-q".into(), format!("{safe}-windows.zip"), format!("{safe}-windows")], say)?;
    Ok(zip)
}

fn export_all(p: Project, name: String, mac: bool, win: bool, log: Arc<Mutex<Vec<String>>>) {
    let say = |s: String| log.lock().unwrap_or_else(|e| e.into_inner()).push(s);
    let _ = fs::create_dir_all(exports_dir());
    if mac {
        say("=== Mac".into());
        match export_mac(&p, &name, &say) {
            Ok(d) => say(format!("Done: {}", d.display())),
            Err(e) => say(format!("Mac export failed: {e}")),
        }
    }
    if win {
        say("=== Windows".into());
        match export_windows(&p, &name, &say) {
            Ok(z) => say(format!("Done: {}", z.display())),
            Err(e) => say(format!("Windows export failed: {e}")),
        }
    }
    say("Finished.".into());
}

pub fn window(ctx: &egui::Context, e: &mut ExportUi) {
    if !e.open { return; }
    let Some(p) = e.project.clone() else { return };
    let running = e.running.load(Ordering::Relaxed);
    let mut open = true;
    egui::Window::new("Export game")
        .id(egui::Id::new("export_window"))
        .open(&mut open)
        .default_width(500.0)
        .show(ctx, |ui| {
            ui.label(format!("Project: {}", p.name));
            ui.horizontal(|ui| { ui.label("Game name"); ui.text_edit_singleline(&mut e.name); });
            ui.checkbox(&mut e.mac, "Mac app + DMG installer (for this Mac's chip type)");
            ui.checkbox(&mut e.win, "Windows .exe in a zip (needs once: brew install mingw-w64)");
            ui.label(RichText::new("The exported game opens straight into Play mode, without the editor.").small().weak());
            ui.horizontal(|ui| {
                let can = !running && (e.mac || e.win) && !e.name.trim().is_empty();
                if ui.add_enabled(can, egui::Button::new(RichText::new("Export").strong())).clicked() {
                    e.log.lock().unwrap_or_else(|x| x.into_inner()).clear();
                    e.running.store(true, Ordering::Relaxed);
                    let (pc, name, mac, win) = (p.clone(), e.name.trim().to_string(), e.mac, e.win);
                    let (log, flag) = (e.log.clone(), e.running.clone());
                    std::thread::spawn(move || {
                        export_all(pc, name, mac, win, log);
                        flag.store(false, Ordering::Relaxed);
                    });
                }
                if running { ui.spinner(); ui.label("Exporting..."); }
                if ui.button("Open exports folder").clicked() {
                    let _ = fs::create_dir_all(exports_dir());
                    open_folder(&exports_dir());
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().max_height(240.0).stick_to_bottom(true).show(ui, |ui| {
                for l in e.log.lock().unwrap_or_else(|x| x.into_inner()).iter() {
                    ui.label(RichText::new(l).monospace().small());
                }
            });
        });
    if !open { e.open = false; }
    if running { ctx.request_repaint_after(std::time::Duration::from_millis(200)); }
}
