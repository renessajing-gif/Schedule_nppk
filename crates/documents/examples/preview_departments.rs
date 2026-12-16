use schedule_application::staff_import::{apply, review};
use schedule_domain::catalogs::Catalogs;
fn main() -> Result<(), String> {
    let path = std::env::args_os().nth(1).ok_or("Укажите DOCX")?;
    let document = schedule_documents::department_docx::read(std::path::Path::new(&path))?;
    let source = Catalogs::default();
    let rows = review(&source, &document);
    println!("Кафедр: {}; сотрудников: {}; руководителей: {}; строк с замечаниями: {}; выбрано по умолчанию: {}",document.departments.len(),document.staff.len(),document.staff.iter().filter(|r|r.leader).count(),document.staff.iter().filter(|r|!r.warnings.is_empty()).count(),rows.iter().filter(|r|r.selected).count());
    let once = apply(&source, &document.departments, &rows)?;
    let repeated = apply(&once, &document.departments, &review(&once, &document))?;
    assert_eq!(once.teachers, repeated.teachers);
    assert_eq!(once.departments.len(), repeated.departments.len());
    println!(
        "Повторный импорт не создаёт дубликатов. Проверка только в памяти; данные не сохранены."
    );
    Ok(())
}
