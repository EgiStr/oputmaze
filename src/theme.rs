//! Visual system: palette, fonts (Inter), egui style and a few small widgets shared by the panels.
use eframe::egui::{self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Layout, Margin, RichText, Shadow, Stroke, TextStyle, Vec2};
use std::sync::Arc;

// ---- palette (dark, slightly cool neutrals; one warm accent) ----
pub const ACCENT: Color32 = Color32::from_rgb(255, 128, 72);
pub const ACCENT2: Color32 = Color32::from_rgb(110, 178, 255);
pub const BG0: Color32 = Color32::from_rgb(13, 14, 18); // canvas behind the preview
pub const BG1: Color32 = Color32::from_rgb(20, 21, 27); // panels
pub const BG2: Color32 = Color32::from_rgb(29, 31, 39); // raised cards, inputs
pub const BG3: Color32 = Color32::from_rgb(40, 43, 54); // hover
pub const STROKE: Color32 = Color32::from_rgb(44, 47, 58);
pub const TEXT: Color32 = Color32::from_rgb(232, 234, 240);
pub const MUTED: Color32 = Color32::from_rgb(138, 145, 163);
pub const OK: Color32 = Color32::from_rgb(96, 206, 142);
pub const WARN: Color32 = Color32::from_rgb(240, 182, 90);
pub const ERR: Color32 = Color32::from_rgb(240, 112, 112);

pub fn accent_tint(alpha: f32) -> Color32 {
    ACCENT.gamma_multiply(alpha)
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn medium() -> FontFamily {
    FontFamily::Name("medium".into())
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("Inter-Regular".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Inter-Regular.ttf"))));
    fonts.font_data.insert("Inter-Medium".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Inter-Medium.ttf"))));
    fonts.font_data.insert("Inter-SemiBold".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Inter-SemiBold.ttf"))));
    // Inter first, then egui's defaults (they carry the arrows, symbols and emoji Inter lacks).
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut prop = vec!["Inter-Regular".to_owned()];
    prop.extend(fallback.iter().cloned());
    prop.push("Hack".to_owned());
    fonts.families.insert(FontFamily::Proportional, prop);
    for (name, face) in [("medium", "Inter-Medium"), ("semibold", "Inter-SemiBold")] {
        let mut v = vec![face.to_owned()];
        v.extend(fallback.iter().cloned());
        v.push("Hack".to_owned());
        fonts.families.insert(FontFamily::Name(name.into()), v);
    }
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::dark();
    v.panel_fill = BG1;
    v.window_fill = BG1;
    v.window_stroke = Stroke::new(1.0, STROKE);
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_shadow = Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha(110) };
    v.popup_shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(100) };
    v.extreme_bg_color = BG0;
    v.faint_bg_color = BG2;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = ACCENT2;
    v.selection.bg_fill = accent_tint(0.35);
    v.selection.stroke = Stroke::new(1.0, ACCENT);

    let r = CornerRadius::same(8);
    v.widgets.noninteractive.bg_fill = BG1;
    v.widgets.noninteractive.weak_bg_fill = BG1;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, STROKE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.corner_radius = r;

    v.widgets.inactive.bg_fill = BG2;
    v.widgets.inactive.weak_bg_fill = BG2;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, STROKE);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.corner_radius = r;

    v.widgets.hovered.bg_fill = BG3;
    v.widgets.hovered.weak_bg_fill = BG3;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(70, 75, 92));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.hovered.corner_radius = r;
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = accent_tint(0.6);
    v.widgets.active.weak_bg_fill = accent_tint(0.6);
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.active.corner_radius = r;
    v.widgets.active.expansion = 0.0;

    v.widgets.open.bg_fill = BG3;
    v.widgets.open.weak_bg_fill = BG3;
    v.widgets.open.corner_radius = r;
    ctx.set_visuals(v);

    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(10.0, 5.0);
        s.spacing.window_margin = Margin::same(14);
        s.spacing.menu_margin = Margin::same(8);
        s.spacing.interact_size.y = 26.0;
        s.spacing.scroll.floating = true;
        s.spacing.scroll.bar_width = 6.0;
        s.text_styles.insert(TextStyle::Body, FontId::new(13.5, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(13.0, medium()));
        s.text_styles.insert(TextStyle::Small, FontId::new(11.5, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Heading, FontId::new(17.0, semibold()));
        s.text_styles.insert(TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace));
    });
}

// ---- small helpers -------------------------------------------------------

pub fn semi(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, semibold()))
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).small().color(MUTED)
}

/// Uppercase micro-heading used above groups of controls.
pub fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(FontId::new(10.5, semibold())).color(MUTED));
}

/// Rounded chip. Returns the response so callers can make it clickable.
pub fn pill(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) -> egui::Response {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(FontId::new(11.5, medium())).color(fg));
        })
        .response
        .interact(egui::Sense::click())
}

/// Borderless button for toolbars.
pub fn ghost_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).color(TEXT)).fill(Color32::TRANSPARENT).stroke(Stroke::NONE))
}

pub fn ghost_button_enabled(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    ui.add_enabled(enabled, egui::Button::new(RichText::new(text).color(if enabled { TEXT } else { MUTED })).fill(Color32::TRANSPARENT).stroke(Stroke::NONE))
}

pub fn primary_button(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(semi(text, 13.0).color(Color32::from_rgb(30, 16, 8))).fill(ACCENT).stroke(Stroke::NONE).corner_radius(CornerRadius::same(9)),
    )
}

pub fn outline_button(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    ui.add_enabled(enabled, egui::Button::new(RichText::new(text).color(TEXT)).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, STROKE)))
}

pub fn status_dot(ui: &mut egui::Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 3.5, color);
}

pub fn right_aligned<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.with_layout(Layout::right_to_left(Align::Center), add).inner
}

/// Card frame used across panels.
pub fn card() -> egui::Frame {
    egui::Frame::new().fill(BG2).stroke(Stroke::new(1.0, STROKE)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(10))
}
