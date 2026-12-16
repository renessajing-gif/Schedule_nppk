//! Адаптер приказа: заголовок кафедры и следующая таблица ФИО / Должность.
use schedule_domain::catalogs::{normalized, StaffDocument, StaffRecord};
use std::{io::Read, path::Path};
fn text(node: roxmltree::Node<'_, '_>) -> String {
    node.descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "t")
        .filter_map(|n| n.text())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn parse_xml(xml: &str) -> Result<StaffDocument, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("Некорректный XML: {e}"))?;
    let body = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "body")
        .ok_or("В документе нет основного текста")?;
    let mut result = StaffDocument::default();
    let mut department = None;
    let mut pending = false;
    for node in body.children().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "p" => {
                let value = text(node);
                let lower = value.to_lowercase();
                if let Some(index) = lower.find("кафедра ") {
                    let prefix = &value[..index];
                    if prefix
                        .chars()
                        .all(|c| c.is_ascii_digit() || c == '.' || c.is_whitespace())
                    {
                        if pending {
                            return Err(
                                "После заголовка кафедры не найдена таблица сотрудников".into()
                            );
                        }
                        let name = value[index..].trim().to_string();
                        if result
                            .departments
                            .iter()
                            .any(|d| normalized(d) == normalized(&name))
                        {
                            return Err(format!("Повтор заголовка: {name}"));
                        }
                        result.departments.push(name.clone());
                        department = Some(name);
                        pending = true;
                    }
                }
            }
            "tbl" => {
                let rows: Vec<Vec<String>> = node
                    .children()
                    .filter(|n| n.is_element() && n.tag_name().name() == "tr")
                    .map(|row| {
                        row.children()
                            .filter(|n| n.is_element() && n.tag_name().name() == "tc")
                            .map(text)
                            .collect()
                    })
                    .collect();
                if rows.is_empty() {
                    continue;
                }
                let headers = &rows[0];
                let name_col = headers
                    .iter()
                    .position(|h| normalized(h).replace(['.', ' '], "") == "фио");
                let position_col = headers.iter().position(|h| normalized(h) == "должность");
                let (Some(name_col), Some(position_col)) = (name_col, position_col) else {
                    if pending {
                        return Err(
                            "Таблица кафедры должна содержать колонки Ф.И.О. и Должность".into(),
                        );
                    }
                    continue;
                };
                let name = department
                    .clone()
                    .ok_or("Таблица сотрудников без заголовка кафедры")?;
                let number_col = headers.iter().position(|h| h.contains('№'));
                let mut previous = 0;
                let before = result.staff.len();
                for (row_index, row) in rows.iter().enumerate().skip(1) {
                    if row.iter().all(|c| c.is_empty()) {
                        continue;
                    }
                    let full_name = row.get(name_col).ok_or("Неполная строка ФИО")?.clone();
                    let position = row
                        .get(position_col)
                        .ok_or("Неполная строка должности")?
                        .clone();
                    if full_name.is_empty() || position.is_empty() {
                        return Err(format!(
                            "{name}, строка {}: не заполнены ФИО или должность",
                            row_index + 1
                        ));
                    }
                    let mut warnings = vec![];
                    if let Some(number) = number_col
                        .and_then(|i| row.get(i))
                        .and_then(|v| v.trim_end_matches('.').parse::<u32>().ok())
                    {
                        if number != previous + 1 {
                            warnings.push(format!(
                                "Пропуск или повтор нумерации: после {previous} указан {number}"
                            ));
                        }
                        previous = number;
                    }
                    let parts: Vec<_> = full_name.split_whitespace().collect();
                    if parts.len() != 3 {
                        warnings.push("Проверьте состав полного ФИО".into());
                    }
                    if parts
                        .last()
                        .is_some_and(|p| p.ends_with("вны") || p.ends_with("вича"))
                    {
                        warnings
                            .push("Возможная опечатка в отчестве; проверьте по документу".into());
                    }
                    let leader = position.to_lowercase().contains("руководитель кафедры");
                    result.staff.push(StaffRecord {
                        department: name.clone(),
                        name: full_name,
                        position,
                        leader,
                        warnings,
                    });
                }
                if result.staff.len() == before {
                    return Err(format!("В кафедре {name} нет сотрудников"));
                }
                pending = false;
            }
            _ => {}
        }
    }
    if pending || result.staff.is_empty() {
        return Err("Не найдены заполненные таблицы кафедр".into());
    }
    Ok(result)
}
pub fn read(path: &Path) -> Result<StaffDocument, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() > 20 * 1024 * 1024 {
        return Err("Файл превышает 20 МБ".into());
    }
    let mut archive =
        zip::ZipArchive::new(file).map_err(|_| "Нужен файл DOCX, а не DOC или скан")?;
    let part = archive
        .by_name("word/document.xml")
        .map_err(|_| "В файле нет содержимого Word")?;
    if part.size() > 16 * 1024 * 1024 {
        return Err("Текст документа превышает 16 МБ".into());
    }
    let mut xml = String::new();
    part.take(16 * 1024 * 1024 + 1)
        .read_to_string(&mut xml)
        .map_err(|e| e.to_string())?;
    if xml.len() > 16 * 1024 * 1024 {
        return Err("Слишком большой XML".into());
    }
    parse_xml(&xml)
}
