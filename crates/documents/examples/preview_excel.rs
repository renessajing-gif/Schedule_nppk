//! Предпросмотр связанной Excel-книги; запись в MySQL не выполняется.
use schedule_application::import::{self, Dataset, Kind};
use schedule_documents::excel_import;
fn run() -> Result<(), String> {
    let path = std::env::args()
        .nth(1)
        .ok_or("Укажите путь к Excel-книге")?;
    let mut data = Dataset::default();
    for (sheet, kind) in [
        ("Teachers", Kind::Teachers),
        ("Specialties", Kind::Specialties),
        ("Disciplines", Kind::Disciplines),
        ("Rooms", Kind::Rooms),
        ("Groups", Kind::Groups),
        ("Curriculum", Kind::Curriculum),
        ("Workload", Kind::Workload),
    ] {
        let table = excel_import::read(&path, sheet, 1)?;
        let mapping = import::suggest_mapping(kind, &table.headers);
        let preview = import::preview(&data, kind, &table.headers, &table.rows, &mapping);
        println!(
            "{sheet}: {} корректных строк, {} ошибок, {} предупреждений",
            preview.imported,
            preview.errors.len(),
            preview.warnings.len()
        );
        for e in preview.errors.iter().chain(&preview.warnings) {
            println!("  Строка {}: {}", e.row, e.message);
        }
        data = preview
            .confirm()
            .map_err(|_| format!("Импорт остановлен на листе {sheet}; ничего не сохранено"))?;
    }
    let semesters: std::collections::BTreeSet<_> = data.plan.iter().map(|p| p.semester).collect();
    let mut blocked = false;
    for semester in semesters {
        for issue in import::audit(&data, semester) {
            println!(
                "Семестр {semester}: {:?}: {}",
                issue.severity, issue.message
            );
            blocked |= issue.severity == schedule_domain::validation::Severity::Error;
        }
    }
    if blocked {
        return Err("Нагрузка требует исправлений; ничего не сохранено".into());
    }
    println!("Предпросмотр завершён. Данные проверены в памяти, база данных не изменялась.");
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
