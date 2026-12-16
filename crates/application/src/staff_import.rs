//! Подготовка и атомарное применение двух связанных справочников.
use schedule_domain::catalogs::*;
use std::collections::BTreeSet;
#[derive(Clone)]
pub struct ReviewRow {
    pub record: StaffRecord,
    pub selected: bool,
    pub target: Option<Id>,
}
pub fn short_name(name: &str) -> String {
    let mut parts = name.split_whitespace();
    let surname = parts.next().unwrap_or("");
    let initials = parts
        .filter_map(|p| p.chars().next())
        .map(|c| format!("{c}."))
        .collect::<String>();
    format!("{surname} {initials}").trim().to_string()
}
pub fn review(c: &Catalogs, document: &StaffDocument) -> Vec<ReviewRow> {
    document
        .staff
        .iter()
        .cloned()
        .map(|mut record| {
            let matches: Vec<_> = c
                .teachers
                .iter()
                .filter(|(id, name)| {
                    normalized(
                        c.teacher_details
                            .get(id)
                            .map(|d| d.full_name.as_str())
                            .unwrap_or(name.as_str()),
                    ) == normalized(&record.name)
                })
                .map(|(id, _)| *id)
                .collect();
            let position = record.position.to_lowercase();
            let teaching = position.contains("преподаватель")
                || position.contains("мастер производственного обучения");
            let mut selected = teaching;
            if !teaching {
                record.warnings.push(
                    "Должность не педагогическая: включите сотрудника только при необходимости"
                        .into(),
                );
            }
            if matches.len() > 1 {
                selected = false;
                record
                    .warnings
                    .push("Несколько совпадений ФИО: выберите существующую запись вручную".into());
            }
            let target = if matches.len() == 1 {
                Some(matches[0])
            } else {
                None
            };
            if target.is_none() && !crate::workload::teacher_matches(c, &record.name).is_empty() {
                selected = false;
                record
                    .warnings
                    .push("Есть запись с такими инициалами: укажите соответствие вручную".into());
            }
            if record.warnings.iter().any(|w| w.contains("отчестве")) {
                selected = false;
            }
            ReviewRow {
                record,
                selected,
                target,
            }
        })
        .collect()
}
fn next<T>(map: &std::collections::BTreeMap<Id, T>) -> Result<Id, String> {
    map.keys()
        .next_back()
        .copied()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| "Исчерпаны идентификаторы".into())
}
pub fn apply(
    source: &Catalogs,
    departments: &[String],
    rows: &[ReviewRow],
) -> Result<Catalogs, String> {
    let mut c = source.clone();
    let mut names = BTreeSet::new();
    let mut targets = BTreeSet::new();
    let mut heads = BTreeSet::new();
    for name in departments {
        if name.trim().is_empty() {
            return Err("Пустое название кафедры".into());
        }
        let matches = c
            .departments
            .values()
            .filter(|d| normalized(&d.name) == normalized(name))
            .count();
        if matches > 1 {
            return Err(format!("Неоднозначная кафедра: {name}"));
        }
        if matches == 0 {
            c.departments.insert(
                next(&c.departments)?,
                Department {
                    name: name.clone(),
                    head: None,
                },
            );
        }
    }
    for row in rows.iter().filter(|r| r.selected) {
        let r = &row.record;
        if r.name.trim().is_empty() || r.position.trim().is_empty() {
            return Err("ФИО и должность обязательны".into());
        }
        if !names.insert(normalized(&r.name)) {
            return Err(format!("Повтор ФИО среди выбранных строк: {}", r.name));
        }
        let department = c
            .departments
            .iter()
            .find(|(_, d)| normalized(&d.name) == normalized(&r.department))
            .map(|(id, _)| *id)
            .ok_or_else(|| format!("Неизвестная кафедра: {}", r.department))?;
        let target = if let Some(id) = row.target {
            if !c.teachers.contains_key(&id) {
                return Err("Выбранный преподаватель больше не существует".into());
            }
            id
        } else {
            if !crate::workload::teacher_matches(&c, &r.name).is_empty() {
                return Err(format!(
                    "{} уже существует: выберите запись для обновления",
                    r.name
                ));
            }
            next(&c.teachers)?
        };
        if !targets.insert(target) {
            return Err("Несколько строк изменяют одного преподавателя".into());
        }
        let mut note = c
            .teacher_details
            .get(&target)
            .map(|d| d.note.clone())
            .unwrap_or_default();
        if r.position.to_lowercase().contains("по согласованию")
            && !note.to_lowercase().contains("по согласованию")
        {
            if !note.is_empty() {
                note.push_str("; ");
            }
            note.push_str("По согласованию");
        }
        if !r.leader && c.departments.get(&department).and_then(|d| d.head) == Some(target) {
            c.departments
                .get_mut(&department)
                .ok_or("Кафедра не найдена")?
                .head = None;
        }
        c.teachers.insert(target, short_name(&r.name));
        c.teacher_details.insert(
            target,
            TeacherDetails {
                full_name: r.name.trim().into(),
                department,
                position: r.position.clone(),
                note,
            },
        );
        if r.leader {
            if !heads.insert(department) {
                return Err("Выбраны два руководителя одной кафедры".into());
            }
            c.departments
                .get_mut(&department)
                .ok_or("Кафедра не найдена")?
                .head = Some(target);
        }
    }
    for (id, d) in &mut c.departments {
        if d.head.is_some_and(|teacher| {
            c.teacher_details
                .get(&teacher)
                .is_some_and(|t| t.department != *id)
        }) {
            d.head = None;
        }
    }
    Ok(c)
}
