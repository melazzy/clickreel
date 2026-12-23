//! Colours, type and spacing.

use crate::store::Look;
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Theme, Ui, vec2};
use std::sync::Arc;

pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub field: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub tint: Color32,
    pub danger: Color32,
    pub on_danger: Color32,
}

const fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

const DARK: Palette = Palette {
    bg: c(0x15181B),
    panel: c(0x1C2024),
    field: c(0x2A2F35),
    hover: c(0x353B42),
    line: c(0x30363D),
    text: c(0xE9ECEE),
    muted: c(0x9BA5AE),
    accent: c(0x35C495),
    on_accent: c(0x06241A),
    tint: c(0x1F3A32),
    danger: c(0xF0676B),
    on_danger: c(0x2C0708),
};
const LIGHT: Palette = Palette {
    bg: c(0xFFFFFF),
    panel: c(0xF4F6F6),
    field: c(0xE7EBEB),
    hover: c(0xDAE0E0),
    line: c(0xD8DEDE),
    text: c(0x171B1E),
    muted: c(0x5A656D),
    accent: c(0x0A7A58),
    on_accent: c(0xFFFFFF),
    tint: c(0xDDF1EA),
    danger: c(0xC02D34),
    on_danger: c(0xFFFFFF),
};

pub fn palette(ui: &Ui) -> &'static Palette {
    if ui.visuals().dark_mode { &DARK } else { &LIGHT }
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn install(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    let add = |f: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        f.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add(&mut f, "regular", include_bytes!("../assets/Figtree-Regular.ttf"));
    add(&mut f, "semi", include_bytes!("../assets/Figtree-SemiBold.ttf"));
    let fallback = f.families[&FontFamily::Proportional].clone();
    let with = |first: &str| std::iter::once(first.to_string()).chain(fallback.iter().cloned()).collect::<Vec<_>>();
    f.families.insert(FontFamily::Proportional, with("regular"));
    f.families.insert(FontFamily::Name("semibold".into()), with("semi"));
    ctx.set_fonts(f);

    for (theme, p) in [(Theme::Dark, &DARK), (Theme::Light, &LIGHT)] {
        let mut v = if theme == Theme::Dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = p.bg;
        v.window_fill = p.bg;
        v.window_stroke = Stroke::new(1.0, p.line);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(8);
        v.extreme_bg_color = p.field;
        v.faint_bg_color = p.panel;
        v.hyperlink_color = p.accent;
        v.selection.bg_fill = p.accent;
        v.selection.stroke = Stroke::new(1.0, p.on_accent);
        v.weak_text_color = Some(p.muted);
        v.interact_cursor = Some(egui::CursorIcon::PointingHand);
        for (w, fill, line) in [
            (&mut v.widgets.noninteractive, p.bg, p.line),
            (&mut v.widgets.inactive, p.field, Color32::TRANSPARENT),
            (&mut v.widgets.hovered, p.hover, Color32::TRANSPARENT),
            (&mut v.widgets.active, p.hover, p.accent),
            (&mut v.widgets.open, p.hover, Color32::TRANSPARENT),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, line);
            w.fg_stroke = Stroke::new(1.5, p.text);
            w.corner_radius = CornerRadius::same(6);
            w.expansion = 0.0;
        }
        ctx.set_visuals_of(theme, v);
    }
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Body, FontId::proportional(14.5)),
            (TextStyle::Button, FontId::proportional(14.5)),
            (TextStyle::Small, FontId::proportional(12.5)),
            (TextStyle::Heading, semibold(17.0)),
            (TextStyle::Monospace, FontId::monospace(13.5)),
        ]
        .into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.interact_size = vec2(40.0, 28.0);
        s.spacing.icon_width = 18.0;
        s.spacing.icon_width_inner = 10.0;
        s.spacing.combo_width = 120.0;
        s.interaction.selectable_labels = false;
    });
}

pub fn apply(ctx: &egui::Context, look: Look) {
    ctx.set_theme(match look {
        Look::System => egui::ThemePreference::System,
        Look::Light => egui::ThemePreference::Light,
        Look::Dark => egui::ThemePreference::Dark,
    });
}
