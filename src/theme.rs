//! Visual theme: dark and light palettes, the Inter font and the egui style.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    ThemePreference, vec2,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub card: Color32,
    pub line: Color32,
    pub text: Color32,
    pub mute: Color32,
    pub field: Color32,
    pub hero_a: Color32,
    pub hero_b: Color32,
    pub hero_line: Color32,
    pub track: Color32,
    pub ring_in: Color32,
    pub seg: Color32,
    pub seg_on: Color32,
}

pub const INDIGO: Color32 = Color32::from_rgb(99, 102, 241);
pub const TEAL: Color32 = Color32::from_rgb(20, 184, 166);
pub const RED: Color32 = Color32::from_rgb(244, 63, 94);
pub const START_A: Color32 = Color32::from_rgb(79, 70, 229);
pub const START_B: Color32 = Color32::from_rgb(13, 148, 136);

pub fn palette(theme: Theme) -> Palette {
    let c = Color32::from_rgb;
    match theme {
        Theme::Dark => Palette {
            bg: c(14, 16, 20),
            card: c(22, 26, 33),
            line: c(35, 40, 51),
            text: c(231, 233, 238),
            mute: c(138, 147, 166),
            field: c(11, 13, 17),
            hero_a: c(27, 31, 59),
            hero_b: c(17, 38, 42),
            hero_line: c(42, 48, 80),
            track: c(38, 43, 58),
            ring_in: c(20, 24, 50),
            seg: c(11, 13, 17),
            seg_on: c(38, 43, 58),
        },
        Theme::Light => Palette {
            bg: c(244, 245, 248),
            card: c(255, 255, 255),
            line: c(227, 230, 236),
            text: c(21, 24, 33),
            mute: c(95, 104, 120),
            field: c(246, 247, 250),
            hero_a: c(238, 240, 255),
            hero_b: c(227, 246, 243),
            hero_line: c(217, 221, 245),
            track: c(225, 228, 238),
            ring_in: c(255, 255, 255),
            seg: c(237, 239, 244),
            seg_on: c(255, 255, 255),
        },
    }
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let inter = |bytes: &'static [u8]| Arc::new(FontData::from_static(bytes));
    fonts.font_data.insert(
        "inter".into(),
        inter(include_bytes!("../assets/fonts/inter-400.ttf")),
    );
    fonts.font_data.insert(
        "inter-sb".into(),
        inter(include_bytes!("../assets/fonts/inter-600.ttf")),
    );
    // The default egui fonts stay behind Inter for symbols that the Inter latin subset does not have (∞).
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter".into());
    let mut sb = vec!["inter-sb".to_string()];
    sb.extend(fallback);
    fonts.families.insert(semibold(), sb);
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context, theme: Theme) {
    let p = palette(theme);
    let dark = theme == Theme::Dark;
    ctx.set_theme(if dark {
        ThemePreference::Dark
    } else {
        ThemePreference::Light
    });
    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.extreme_bg_color = p.field;
    v.faint_bg_color = p.card;
    v.text_edit_bg_color = Some(p.field);
    v.override_text_color = Some(p.text);
    v.hyperlink_color = INDIGO;
    v.selection.bg_fill = INDIGO.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, INDIGO);
    let w = &mut v.widgets;
    for s in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        s.corner_radius = CornerRadius::same(8);
        s.fg_stroke = Stroke::new(1.0, p.text);
        s.expansion = 0.0;
    }
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    w.inactive.bg_fill = p.field;
    w.inactive.weak_bg_fill = p.field;
    w.inactive.bg_stroke = Stroke::new(1.0, p.line);
    for s in [&mut w.hovered, &mut w.active, &mut w.open] {
        s.bg_fill = p.seg_on;
        s.weak_bg_fill = p.seg_on;
        s.bg_stroke = Stroke::new(1.0, INDIGO.gamma_multiply(0.7));
    }
    ctx.all_styles_mut(|style| {
        style.visuals = v.clone();
        style.spacing.item_spacing = vec2(8.0, 8.0);
        style.spacing.button_padding = vec2(10.0, 5.0);
        style.spacing.interact_size.y = 28.0;
        let prop = |size| FontId::new(size, FontFamily::Proportional);
        style.text_styles = [
            (TextStyle::Heading, FontId::new(18.0, semibold())),
            (TextStyle::Body, prop(14.0)),
            (TextStyle::Button, prop(13.0)),
            (TextStyle::Small, prop(12.0)),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            ),
        ]
        .into();
    });
}
