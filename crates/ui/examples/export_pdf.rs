use schedule_ui::state::Project;
fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().collect();
    let path = args.get(1).ok_or("Укажите PDF-файл")?;
    let mut p = Project::demo();
    if args.get(2).is_some_and(|v| v == "eight") {
        for id in 4..=8 {
            let mut g = p.catalogs.groups[&1].clone();
            g.code = format!("100/{id}");
            p.catalogs.groups.insert(id, g);
        }
    }
    let request = schedule_documents::pdf::DailyRequest {
        day: 1,
        week: 1,
        date_label: "07.12.2026".into(),
        groups: p.catalogs.groups.keys().copied().collect(),
    };
    schedule_documents::pdf::save_daily(
        &p.catalogs,
        &p.lessons,
        &request,
        std::path::Path::new(path),
    )?;
    println!("PDF: {path}");
    Ok(())
}
