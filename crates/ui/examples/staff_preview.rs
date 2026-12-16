//! Ручная проверка предпросмотра DOCX. Рабочие данные не меняются без подтверждения.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("Укажите DOCX")?;
    let document = schedule_documents::department_docx::read(std::path::Path::new(&path))?;
    eframe::run_native(
        "Предпросмотр импорта",
        eframe::NativeOptions::default(),
        Box::new(move |cc| {
            let mut app = schedule_ui::shell::App::new(cc);
            app.tab = schedule_ui::shell::Tab::Catalogs;
            app.staff_import = Some(schedule_ui::import_wizard::StaffWizard::from_document(
                &app.project.catalogs,
                "Приказ о составе кафедр".into(),
                document,
            ));
            Ok(Box::new(app))
        }),
    )?;
    Ok(())
}
