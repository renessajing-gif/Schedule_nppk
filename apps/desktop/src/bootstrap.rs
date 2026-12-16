//! Запуск нативного интерфейса.
pub fn run() {
    if let Err(error) = schedule_ui::shell::launch() {
        eprintln!("Не удалось запустить приложение: {error}");
        let _ = std::fs::write(
            std::env::temp_dir().join("schedule-startup-error.txt"),
            error.to_string(),
        );
        std::process::exit(1);
    }
}
