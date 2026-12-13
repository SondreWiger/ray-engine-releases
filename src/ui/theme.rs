//! Theme settings: colours, shapes, spacing, fonts. Turned into an egui Style.
use eframe::egui::{self, Color32, FontFamily, FontId, Margin, Rounding, Stroke, TextStyle, Vec2};
use serde::{Deserialize, Serialize};

const FILE: &str = "ui_settings.json";

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default, Debug)]
pub enum FontChoice { #[default] Default, SfPro, Helvetica, Avenir }

impl FontChoice {
    pub const ALL: [FontChoice; 4] = [FontChoice::Default, FontChoice::SfPro, FontChoice::Helvetica, FontChoice::Avenir];
    pub fn name(self) -> &'static str {
        match self { FontChoice::Default => "Built-in", FontChoice::SfPro => "SF Pro (system)",
                     FontChoice::Helvetica => "Helvetica Neue", FontChoice::Avenir => "Avenir Next" }
    }
    fn path(self) -> Option<&'static str> {
        match self {
            FontChoice::Default => None,
            FontChoice::SfPro => Some("/System/Library/Fonts/SFNS.ttf"),
            FontChoice::Helvetica => Some("/System/Library/Fonts/HelveticaNeue.ttc"),
            FontChoice::Avenir => Some("/System/Library/Fonts/Avenir Next.ttc"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout { pub swap_sides: bool, pub show_scene: bool, pub show_inspector: bool }
impl Default for Layout { fn default() -> Self { Self { swap_sides: false, show_scene: true, show_inspector: true } } }

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    pub preset: String,
    pub dark: bool,
    pub accent: [u8; 3],
    pub bg: [u8; 3],
    pub panel: [u8; 3],
    pub text: [u8; 3],
    pub rounding: f32,
    pub spacing: f32,
    pub scale: f32,
    pub text_size: f32,
    pub font: FontChoice,
    pub mono_menlo: bool,
    pub shadows: bool,
    pub window_alpha: f32,
    pub layout: Layout,
}

impl Default for UiSettings {
    fn default() -> Self {
        let mut s = Self {
            preset: String::new(), dark: true, accent: [0; 3], bg: [0; 3], panel: [0; 3], text: [0; 3],
            rounding: 8.0, spacing: 1.0, scale: 1.0, text_size: 14.0, font: FontChoice::Default,
            mono_menlo: true, shadows: true, window_alpha: 0.97, layout: Layout::default(),
        };
        s.set_preset("Midnight");
        s
    }
}

/// name, dark?, background, panels, text, accent
pub const PRESETS: [(&str, bool, [u8; 3], [u8; 3], [u8; 3], [u8; 3]); 6] = [
    ("Midnight", true, [16, 17, 22], [26, 27, 34], [226, 229, 236], [110, 140, 255]),
    ("Nord", true, [40, 45, 56], [52, 58, 72], [216, 222, 233], [136, 192, 208]),
    ("Light", false, [236, 238, 242], [250, 250, 252], [28, 30, 36], [40, 110, 240]),
    ("Cozy", true, [34, 26, 21], [50, 38, 30], [240, 228, 210], [156, 196, 92]),
    ("Synthwave", true, [20, 13, 34], [34, 22, 54], [242, 228, 255], [255, 84, 182]),
    ("High Contrast", true, [0, 0, 0], [12, 12, 12], [255, 255, 255], [255, 212, 0]),
];

impl UiSettings {
    pub fn set_preset(&mut self, name: &str) {
        if let Some(p) = PRESETS.iter().find(|p| p.0 == name) {
            self.preset = p.0.into();
            self.dark = p.1;
            self.bg = p.2;
            self.panel = p.3;
            self.text = p.4;
            self.accent = p.5;
        }
    }
}

pub fn load() -> UiSettings {
    std::fs::read_to_string(FILE).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save(s: &UiSettings) {
    if let Ok(t) = serde_json::to_string_pretty(s) { let _ = std::fs::write(FILE, t); }
}

pub fn rgb(c: [u8; 3]) -> Color32 { Color32::from_rgb(c[0], c[1], c[2]) }

/// Lighten (k > 0) or darken (k < 0) a colour
pub fn shade(c: [u8; 3], k: i32) -> Color32 {
    let f = |v: u8| (v as i32 + k).clamp(0, 255) as u8;
    Color32::from_rgb(f(c[0]), f(c[1]), f(c[2]))
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn build_style(s: &UiSettings) -> egui::Style {
    let mut st = egui::Style::default();
    let mut v = if s.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let k = |x: i32| if s.dark { x } else { -x };
    let accent = rgb(s.accent);
    let text = rgb(s.text);

    v.dark_mode = s.dark;
    v.panel_fill = rgb(s.panel);
    let a = (s.window_alpha.clamp(0.5, 1.0) * 255.0) as u8;
    v.window_fill = Color32::from_rgba_unmultiplied(s.panel[0], s.panel[1], s.panel[2], a);
    v.extreme_bg_color = shade(s.bg, k(-2));
    v.faint_bg_color = shade(s.panel, k(6));
    v.code_bg_color = shade(s.bg, k(4));
    v.hyperlink_color = accent;
    v.window_stroke = Stroke::new(1.0, shade(s.panel, k(16)));
    v.window_rounding = Rounding::same(s.rounding);
    v.menu_rounding = Rounding::same(s.rounding * 0.75);
    v.selection.bg_fill = mix(rgb(s.panel), accent, 0.55);
    v.selection.stroke = Stroke::new(1.0, accent);
    let shadow = egui::epaint::Shadow { offset: Vec2::new(0.0, 6.0), blur: 20.0, spread: 0.0,
                                        color: Color32::from_black_alpha(if s.dark { 110 } else { 40 }) };
    v.window_shadow = if s.shadows { shadow } else { egui::epaint::Shadow::NONE };
    v.popup_shadow = if s.shadows { shadow } else { egui::epaint::Shadow::NONE };

    let r = Rounding::same(s.rounding * 0.6);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = rgb(s.panel);
    w.noninteractive.weak_bg_fill = rgb(s.panel);
    w.noninteractive.bg_stroke = Stroke::new(1.0, shade(s.panel, k(14)));
    w.noninteractive.fg_stroke = Stroke::new(1.0, mix(text, rgb(s.panel), 0.15));
    w.noninteractive.rounding = r;
    for (wv, lift) in [(&mut w.inactive, 12), (&mut w.hovered, 24), (&mut w.open, 18)] {
        wv.bg_fill = shade(s.panel, k(lift));
        wv.weak_bg_fill = shade(s.panel, k(lift));
        wv.bg_stroke = Stroke::new(1.0, shade(s.panel, k(lift + 10)));
        wv.fg_stroke = Stroke::new(1.5, text);
        wv.rounding = r;
    }
    w.hovered.bg_stroke = Stroke::new(1.0, mix(shade(s.panel, k(30)), accent, 0.6));
    w.active.bg_fill = mix(rgb(s.panel), accent, 0.7);
    w.active.weak_bg_fill = mix(rgb(s.panel), accent, 0.7);
    w.active.bg_stroke = Stroke::new(1.0, accent);
    w.active.fg_stroke = Stroke::new(2.0, if s.dark { Color32::WHITE } else { Color32::BLACK });
    w.active.rounding = r;
    st.visuals = v;

    let sp = s.spacing;
    st.spacing.item_spacing = Vec2::new(8.0 * sp, 6.0 * sp);
    st.spacing.button_padding = Vec2::new(10.0 * sp, 4.0 * sp);
    st.spacing.window_margin = Margin::same(12.0 * sp);
    st.spacing.menu_margin = Margin::same(8.0 * sp);
    st.spacing.interact_size.y = 20.0 + 4.0 * sp;
    st.spacing.slider_width = 150.0;

    let t = s.text_size;
    st.text_styles = [
        (TextStyle::Heading, FontId::new(t * 1.4, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(t, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(t, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(t * 0.8, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(t * 0.95, FontFamily::Monospace)),
    ].into();
    st
}

/// Load Mac system fonts if chosen; silently keeps the built-in font if a file is missing
pub fn apply_fonts(ctx: &egui::Context, font: FontChoice, menlo: bool) {
    let mut defs = egui::FontDefinitions::default();
    if let Some(bytes) = font.path().and_then(|p| std::fs::read(p).ok()) {
        defs.font_data.insert("ui_font".into(), egui::FontData::from_owned(bytes));
        defs.families.entry(FontFamily::Proportional).or_default().insert(0, "ui_font".into());
    }
    if menlo {
        if let Ok(bytes) = std::fs::read("/System/Library/Fonts/Menlo.ttc") {
            defs.font_data.insert("menlo".into(), egui::FontData::from_owned(bytes));
            defs.families.entry(FontFamily::Monospace).or_default().insert(0, "menlo".into());
        }
    }
    ctx.set_fonts(defs);
}
