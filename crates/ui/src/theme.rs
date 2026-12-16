use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle};
pub const BLUE: Color32 = Color32::from_rgb(39, 91, 183);
pub const INK: Color32 = Color32::from_rgb(35, 49, 70);
pub const MUTED: Color32 = Color32::from_rgb(104, 123, 149);
pub const LINE: Color32 = Color32::from_rgb(219, 228, 239);
pub const BG: Color32 = Color32::from_rgb(245, 248, 252);
pub const TINT: Color32 = Color32::from_rgb(233, 241, 254);
pub const GREEN: Color32 = Color32::from_rgb(43, 118, 94);
pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(data) = std::fs::read("C:/Windows/Fonts/segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe".into(), egui::FontData::from_owned(data).into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe".into());
    }
    if let Ok(data) = std::fs::read("C:/Windows/Fonts/seguisym.ttf") {
        fonts
            .font_data
            .insert("symbols".into(), egui::FontData::from_owned(data).into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .push("symbols".into());
    }
    ctx.set_fonts(fonts);
    let mut s = egui::Style {
        visuals: egui::Visuals::light(),
        ..Default::default()
    };
    s.visuals.override_text_color = Some(INK);
    s.visuals.panel_fill = BG;
    s.visuals.window_fill = Color32::WHITE;
    s.visuals.extreme_bg_color = Color32::WHITE;
    s.visuals.selection.bg_fill = TINT;
    s.visuals.selection.stroke = Stroke::new(1.0_f32, BLUE);
    s.visuals.widgets.inactive.bg_fill = Color32::WHITE;
    s.visuals.widgets.inactive.weak_bg_fill = Color32::WHITE;
    s.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
    s.visuals.widgets.hovered.bg_fill = TINT;
    s.visuals.widgets.hovered.weak_bg_fill = TINT;
    s.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BLUE);
    s.visuals.widgets.active.bg_fill = TINT;
    s.visuals.widgets.active.weak_bg_fill = TINT;
    s.spacing.item_spacing = egui::vec2(10.0, 10.0);
    s.spacing.button_padding = egui::vec2(12.0, 8.0);
    s.spacing.interact_size = egui::vec2(40.0, 34.0);
    s.spacing.combo_width = 230.0;
    for (kind, size) in [
        (TextStyle::Body, 14.0),
        (TextStyle::Button, 13.0),
        (TextStyle::Small, 12.0),
        (TextStyle::Heading, 24.0),
    ] {
        s.text_styles.insert(kind, FontId::proportional(size));
    }
    s.visuals.window_stroke = Stroke::new(1.0_f32, LINE);
    s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
    s.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, MUTED);
    s.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(5);
    s.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(5);
    s.visuals.widgets.active.corner_radius = egui::CornerRadius::same(5);
    s.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, BLUE);
    s.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, BLUE);
    ctx.set_style(s);
}
pub fn primary(ui: &mut egui::Ui, label: &str, width: f32) -> egui::Response {
    ui.add_sized(
        [width, 36.0],
        egui::Button::new(egui::RichText::new(label).color(Color32::WHITE).strong())
            .fill(BLUE)
            .stroke(Stroke::NONE),
    )
}

/// Спокойная подсветка вкладки: фон рисуется под текстом и плавно исчезает.
pub fn tab_button(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let background = ui.painter().add(egui::Shape::Noop);
    let response = ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .color(if active { BLUE } else { MUTED })
                .strong(),
        )
        .frame(false)
        .min_size(egui::vec2(72.0, 36.0)),
    );
    let hovered = ui.is_enabled() && (response.hovered() || response.has_focus());
    let fade = ui
        .ctx()
        .animate_bool_with_time(response.id.with("tab_hover"), hovered, 0.15);
    ui.painter().set(
        background,
        egui::Shape::rect_filled(
            response.rect,
            6.0,
            Color32::from_rgba_unmultiplied(219, 231, 248, (190.0 * fade) as u8),
        ),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
