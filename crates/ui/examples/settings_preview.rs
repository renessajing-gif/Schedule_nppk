//! Ручная проверка страниц настроек без изменения рабочего проекта.
fn main() -> eframe::Result {
    let tab = std::env::args()
        .nth(1)
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    eframe::run_native(
        "Проверка настроек",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default().with_inner_size([1000.0, 720.0]),
            ..Default::default()
        },
        Box::new(move |cc| {
            let mut app = schedule_ui::shell::App::new(cc);
            app.tab = schedule_ui::shell::Tab::Settings;
            app.settings_tab = tab.min(3);
            Ok(Box::new(app))
        }),
    )
}
