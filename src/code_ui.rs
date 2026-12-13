//! The "Code" window: script tabs, text editor, node editor, console.
use crate::nodes::{self, Graph};
use crate::scene::Scene;
use crate::scripting::{Runtime, Script, ScriptKind, EXAMPLE};
use eframe::egui;

const API_HELP: &str = "\
Events:   fn on_start() { }      fn on_update(dt) { }
Objects:  exists(name)  get_x/get_y/get_z(name)  set_pos(name,x,y,z)
          move_by(name,dx,dy,dz)  set_color(name,r,g,b)  set_glow(name,a)
          spawn_sphere(name,x,y,z,r)  spawn_box(name,x,y,z,sx,sy,sz)
          destroy(name)  distance(a,b)  count(prefix)
Input:    key(\"W\")  key(\"Space\")  key(\"ArrowUp\")
Camera:   cam_x()  cam_y()  cam_z()
State:    set(\"score\", 1.0)  get(\"score\", 0.0)
Other:    time()  rand()  set_sun(angle)  print(value)  sin(x) cos(x) abs(x)
Tip: write numbers as 1.0 (not 1) when doing maths with decimals.";

#[derive(Default)]
pub struct CodeUi {
    pub open: bool,
    pub tab: usize,
    pub show_generated: bool,
    check_src: String,
    check_err: Option<String>,
}

fn console(ui: &mut egui::Ui, st: &CodeUi, rt: Option<&Runtime>) {
    ui.strong("Console");
    egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
        let red = egui::Color32::from_rgb(255, 110, 100);
        if let Some(e) = &st.check_err { ui.colored_label(red, format!("Syntax error: {e}")); }
        match rt {
            Some(rt) => {
                for e in &rt.errors { ui.colored_label(red, e); }
                for l in &rt.log { ui.monospace(l); }
            }
            None => { ui.weak("Press Play to run your scripts."); }
        }
        ui.collapsing("Script API reference", |ui| { ui.monospace(API_HELP); });
    });
}

pub fn window(ctx: &egui::Context, st: &mut CodeUi, scene: &mut Scene, rt: Option<&Runtime>, playing: bool) {
    if !st.open { return; }
    let mut open = true;
    egui::Window::new("Code").open(&mut open).default_size([900.0, 620.0]).resizable(true).show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (i, s) in scene.scripts.iter().enumerate() {
                let label = match s.kind {
                    ScriptKind::Text(_) => format!("{} (code)", s.name),
                    ScriptKind::Graph(_) => format!("{} (nodes)", s.name),
                };
                if ui.selectable_label(st.tab == i, label).clicked() { st.tab = i; }
            }
            ui.separator();
            if ui.button("+ Code").clicked() {
                scene.scripts.push(Script::text("script", "fn on_start() {\n}\n\nfn on_update(dt) {\n}\n"));
                st.tab = scene.scripts.len() - 1;
            }
            if ui.button("+ Nodes").clicked() {
                scene.scripts.push(Script { name: "graph".into(), enabled: true, kind: ScriptKind::Graph(Graph::demo()) });
                st.tab = scene.scripts.len() - 1;
            }
            if ui.button("+ Example").clicked() {
                scene.scripts.push(Script::text("example", EXAMPLE));
                st.tab = scene.scripts.len() - 1;
            }
        });
        ui.separator();

        egui::TopBottomPanel::bottom("code_console").resizable(true).default_height(150.0)
            .show_inside(ui, |ui| console(ui, st, rt));

        egui::CentralPanel::default().show_inside(ui, |ui| {
            if scene.scripts.is_empty() {
                ui.label("No scripts yet. Click + Code, + Nodes or + Example above.");
                return;
            }
            st.tab = st.tab.min(scene.scripts.len() - 1);
            let (mut delete, mut convert) = (false, false);
            let s = &mut scene.scripts[st.tab];
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(140.0));
                ui.checkbox(&mut s.enabled, "enabled");
                if let ScriptKind::Graph(_) = s.kind {
                    ui.checkbox(&mut st.show_generated, "show generated code");
                    if ui.button("Convert to code").clicked() { convert = true; }
                }
                if ui.button("Delete").clicked() { delete = true; }
                if playing {
                    ui.colored_label(egui::Color32::YELLOW, "Changes apply next time you press Play");
                }
            });
            ui.separator();
            match &mut s.kind {
                ScriptKind::Text(src) => {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(src).code_editor()
                            .desired_width(f32::INFINITY).desired_rows(30).lock_focus(true));
                    });
                }
                ScriptKind::Graph(g) => {
                    if st.show_generated {
                        let code = nodes::compile(g);
                        egui::ScrollArea::vertical().show(ui, |ui| { ui.code(code); });
                    } else {
                        ui.weak("Right-click empty space to add nodes. Drag from a right-side pin to a left-side pin to connect. Click a connected input to cut it.");
                        nodes::editor(ui, g);
                    }
                }
            }
            // Live syntax check
            let src = s.source();
            if src != st.check_src {
                st.check_err = rhai::Engine::new_raw().compile(&src).err().map(|e| e.to_string());
                st.check_src = src;
            }
            if convert { let src = s.source(); s.kind = ScriptKind::Text(src); }
            if delete { scene.scripts.remove(st.tab); st.tab = st.tab.saturating_sub(1); }
        });
    });
    st.open = open;
}
