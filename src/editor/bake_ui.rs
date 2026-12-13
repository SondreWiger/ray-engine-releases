// "Bake lighting" panel at the top of the Render tab
use super::EditorApp;
use crate::bake::{self, BakeSettings, Lightmaps};
use eframe::egui;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};

struct Job {
    done: Arc<AtomicUsize>,
    total: Arc<AtomicUsize>,
    rx: mpsc::Receiver<Lightmaps>,
    started: std::time::Instant,
}

pub struct BakeState {
    pub lm: Option<Arc<Lightmaps>>,
    pub use_baked: bool,
    pub settings: BakeSettings,
    job: Option<Job>,
}

impl Default for BakeState {
    fn default() -> Self { Self { lm: None, use_baked: true, settings: BakeSettings::default(), job: None } }
}

impl EditorApp {
    pub(super) fn bake_poll(&mut self) {
        let Some(job) = &self.bake.job else { return };
        if let Ok(lm) = job.rx.try_recv() {
            let secs = job.started.elapsed().as_secs_f32();
            self.status = match bake::save(&lm, std::path::Path::new(&self.file_name)) {
                Ok(_) => format!("Baked lighting in {secs:.1} s and saved it"),
                Err(e) => format!("Baked in {secs:.1} s, but saving failed: {e}"),
            };
            self.bake.settings = lm.settings.clone();
            self.bake.lm = Some(Arc::new(lm));
            self.bake.job = None;
        }
    }

    fn start_bake(&mut self) {
        let (tx, rx) = mpsc::channel();
        let done = Arc::new(AtomicUsize::new(0));
        let total = Arc::new(AtomicUsize::new(1));
        let (d2, t2) = (done.clone(), total.clone());
        let scene = self.scene.clone();
        let s = self.bake.settings.clone();
        std::thread::spawn(move || { let _ = tx.send(bake::bake(&scene, &s, &d2, &t2)); });
        self.bake.job = Some(Job { done, total, rx, started: std::time::Instant::now() });
    }
}

pub fn panel(app: &mut EditorApp, ui: &mut egui::Ui) {
    ui.heading("Baked lighting");
    match &app.bake.lm {
        None => { ui.label("Not baked yet: everything uses live ray tracing."); }
        Some(lm) => {
            let n = bake::changed(&app.scene, lm);
            if n == 0 { ui.label("Baked and up to date."); }
            else { ui.colored_label(egui::Color32::from_rgb(240, 190, 80), format!("{n} object(s) changed since the bake (they use live lighting). Bake again to update.")); }
        }
    }
    ui.checkbox(&mut app.bake.use_baked, "Use baked lighting (much faster)");
    egui::CollapsingHeader::new("Bake settings").show(ui, |ui| {
        let s = &mut app.bake.settings;
        ui.add(egui::Slider::new(&mut s.sun_elevation, -10.0..=90.0).text("sun height"));
        ui.add(egui::Slider::new(&mut s.sun_azimuth, 0.0..=360.0).text("sun direction"));
        ui.add(egui::Slider::new(&mut s.sun_strength, 0.0..=3.0).text("sun strength"));
        ui.horizontal(|ui| {
            ui.color_edit_button_rgb(&mut s.sun_color); ui.label("sun");
            ui.color_edit_button_rgb(&mut s.sky_color); ui.label("sky");
        });
        ui.add(egui::Slider::new(&mut s.ambient, 0.0..=1.5).text("sky light"));
        ui.add(egui::Slider::new(&mut s.point_strength, 0.0..=10.0).text("lamp strength"));
        ui.add(egui::Slider::new(&mut s.bounce, 0.0..=1.5).text("bounce light"));
        ui.add(egui::Slider::new(&mut s.exposure, 0.3..=4.0).text("exposure"));
        ui.separator();
        ui.add(egui::Slider::new(&mut s.texel, 0.05..=1.0).text("detail (m per pixel, smaller = sharper)"));
        ui.add(egui::Slider::new(&mut s.plane_extent, 5.0..=100.0).text("floor area baked (m)"));
        ui.add(egui::Slider::new(&mut s.quality, 1..=6).text("quality (samples)"));
    });
    if let Some(job) = &app.bake.job {
        let total = job.total.load(Ordering::Relaxed).max(1);
        let p = job.done.load(Ordering::Relaxed) as f32 / total as f32;
        ui.add(egui::ProgressBar::new(p).text(format!("Baking... {:.0}%", p * 100.0)));
        ui.ctx().request_repaint();
    } else {
        ui.horizontal(|ui| {
            if ui.add_enabled(!app.playing, egui::Button::new(egui::RichText::new("Bake lighting").strong())).clicked() {
                app.start_bake();
            }
            if app.bake.lm.is_some() && ui.button("Delete bake").clicked() {
                app.bake.lm = None;
                let _ = std::fs::remove_file(bake::path_beside(std::path::Path::new(&app.file_name)));
            }
        });
    }
}
