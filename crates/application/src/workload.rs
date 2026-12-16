//! Сопоставление книги нагрузки с каталогами и повторный импорт.
use chrono::{Duration, NaiveDate};
use schedule_domain::{
    catalogs::*,
    schedule::Subgroup,
    workload::{Assignment, LoadBook},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeacherLink {
    Existing(Id),
    New(String),
    Ambiguous,
}

struct Name {
    surname: String,
    given: Vec<String>,
}
impl Name {
    fn parse(raw: &str) -> Self {
        // В отдельных ячейках нет пробела между фамилией и инициалами.
        let mut spaced = String::new();
        let mut lower = false;
        for ch in raw.chars() {
            if lower && ch.is_uppercase() {
                spaced.push(' ');
            }
            lower = ch.is_lowercase();
            spaced.push(ch);
        }
        let text = normalized(&spaced)
            .replace('ё', "е")
            .replace(['–', '—'], "-");
        let mut words: Vec<_> = text
            .split([' ', '.', ','])
            .filter(|s| !s.is_empty())
            .collect();
        // Из книг приходят оба порядка: «Иванов И.И.» и «И. И. Иванов».
        if words.len() > 1
            && words.last().is_some_and(|w| w.chars().count() > 2)
            && words[..words.len() - 1]
                .iter()
                .all(|s| s.chars().count() <= 2)
        {
            words.rotate_right(1);
        }
        let surname = words.first().copied().unwrap_or_default().to_owned();
        let mut given: Vec<_> = words.into_iter().skip(1).map(str::to_owned).collect();
        if given.len() == 1 && given[0].chars().count() == 2 {
            given = given[0].chars().map(|ch| ch.to_string()).collect();
        }
        Self { surname, given }
    }
    fn compatible(&self, other: &Self) -> bool {
        self.surname == other.surname
            && self.given.iter().zip(&other.given).all(|(a, b)| {
                a == b
                    || (a.chars().count() == 1 || b.chars().count() == 1)
                        && a.chars().next() == b.chars().next()
            })
    }
    fn specificity(&self) -> (usize, usize) {
        (self.given.len(), self.given.iter().map(String::len).sum())
    }
}

fn catalog_name(c: &Catalogs, id: Id) -> Name {
    Name::parse(
        c.teacher_details
            .get(&id)
            .map(|t| t.full_name.as_str())
            .filter(|name| !name.trim().is_empty())
            .unwrap_or(&c.teachers[&id]),
    )
}

pub fn teacher_matches(c: &Catalogs, name: &str) -> Vec<Id> {
    let key = Name::parse(name);
    c.teachers
        .keys()
        .copied()
        .filter(|id| key.compatible(&catalog_name(c, *id)))
        .collect()
}

pub fn same_surname(left: &str, right: &str) -> bool {
    Name::parse(left).surname == Name::parse(right).surname
}

pub fn name_variants(left: &str, right: &str) -> bool {
    Name::parse(left).compatible(&Name::parse(right))
}

/// Предложить объединение можно только при совпадении обоих инициалов,
/// если есть ровно одна короткая и одна полная карточка.
pub fn possible_duplicate(c: &Catalogs, name: &str) -> Option<(Id, Id)> {
    let matches = teacher_matches(c, name);
    let &[a, b] = matches.as_slice() else {
        return None;
    };
    let (short, full) = match (
        c.teacher_details.contains_key(&a),
        c.teacher_details.contains_key(&b),
    ) {
        (false, true) => (a, b),
        (true, false) => (b, a),
        _ => return None,
    };
    let key = catalog_name(c, short);
    let detail = catalog_name(c, full);
    (key.given.len() == 2
        && key.given.iter().all(|s| s.chars().count() == 1)
        && detail.given.len() >= 2
        && key.compatible(&detail))
    .then_some((short, full))
}

pub fn teachers(c: &Catalogs, book: &LoadBook) -> BTreeMap<String, TeacherLink> {
    let names: BTreeSet<_> = book
        .rows
        .iter()
        .map(|r| &r.teacher)
        .filter(|s| !s.is_empty())
        .collect();
    let mut names: Vec<_> = names.into_iter().map(|n| (n, Name::parse(n))).collect();
    // Полное ФИО и инициалы разбираем до коротких записей независимо от порядка листов.
    names.sort_by_key(|(_, n)| std::cmp::Reverse(n.specificity()));
    let catalog: Vec<_> = c
        .teachers
        .keys()
        .map(|&id| (id, catalog_name(c, id)))
        .collect();
    let mut links = BTreeMap::new();
    let mut new_names: Vec<(&Name, &String)> = Vec::new();
    for (raw, key) in &names {
        let known: Vec<_> = catalog.iter().filter(|(_, n)| key.compatible(n)).collect();
        let aliases: Vec<_> = new_names
            .iter()
            .filter(|(n, _)| key.compatible(n))
            .collect();
        let link = match (known.as_slice(), aliases.as_slice()) {
            ([(id, old)], []) => {
                // Например, в справочнике только фамилия, а в Excel два однофамильца.
                if (old.specificity() < key.specificity()
                    && names
                        .iter()
                        .any(|(_, n)| old.compatible(n) && !key.compatible(n)))
                    || names
                        .iter()
                        .any(|(_, n)| key.compatible(n) && !old.compatible(n))
                {
                    TeacherLink::Ambiguous
                } else {
                    TeacherLink::Existing(*id)
                }
            }
            ([], [(_, alias)]) => TeacherLink::New((*alias).clone()),
            ([], []) if !catalog.iter().any(|(_, n)| n.surname == key.surname) => {
                new_names.push((key, raw));
                TeacherLink::New((*raw).clone())
            }
            _ => TeacherLink::Ambiguous,
        };
        links.insert((*raw).clone(), link);
    }
    links
}

fn resolve_teacher(c: &mut Catalogs, name: &str) -> Result<Id, String> {
    if name.trim().is_empty() {
        return Err("Пустая фамилия преподавателя".into());
    }
    match teacher_matches(c, name).as_slice() {
        [id] => Ok(*id),
        [] => {
            let id = next(&c.teachers)?;
            c.teachers.insert(id, name.trim().into());
            Ok(id)
        }
        _ => Err(format!("Выберите однофамильца: {name}")),
    }
}

fn next<T>(map: &BTreeMap<Id, T>) -> Result<Id, String> {
    map.keys()
        .next_back()
        .copied()
        .unwrap_or_default()
        .checked_add(1)
        .ok_or_else(|| "Исчерпаны идентификаторы".into())
}
fn resolve<T>(
    map: &mut BTreeMap<Id, T>,
    key: &str,
    matches: impl Fn(&T) -> bool,
    create: impl FnOnce() -> T,
) -> Result<Id, String> {
    let mut ids = map.iter().filter(|(_, v)| matches(v)).map(|(id, _)| *id);
    if let Some(id) = ids.next() {
        return if ids.next().is_some() {
            Err(format!("Несколько совпадений в справочнике: {key}"))
        } else {
            Ok(id)
        };
    }
    let id = next(map)?;
    map.insert(id, create());
    Ok(id)
}
fn group(c: &mut Catalogs, code: &str) -> Result<Id, String> {
    let admission = (Base::Nine, StudyForm::FullTime);
    let key = normalized(code).replace(' ', "");
    let mut existing = c
        .groups
        .iter()
        .filter(|(_, g)| normalized(&g.code).replace(' ', "") == key);
    if let Some((id, _)) = existing.next() {
        if existing.next().is_some() {
            return Err(format!("Несколько групп с кодом {code}"));
        }
        return Ok(*id);
    }
    let title = "Специальность не указана (Excel)";
    let specialty = resolve(
        &mut c.specialties,
        title,
        |s| s.name == title && s.admissions.contains(&admission),
        || Specialty {
            name: title.into(),
            admissions: BTreeSet::from([admission]),
        },
    )?;
    let id = next(&c.groups)?;
    c.groups.insert(
        id,
        Group {
            code: code.into(),
            track: Track {
                specialty,
                base: admission.0,
                form: admission.1,
                course: 1,
            },
            weekly_limit: 18,
            saturday_limit: 3,
        },
    );
    Ok(id)
}
fn room_number(n: &str) -> String {
    let key = normalized(n).replace([' ', '.'], "").replace('m', "м");
    match key.as_str() {
        "спортзал" | "с/з" => "С/З".into(),
        "к/з" => "К/З".into(),
        _ => key,
    }
}

const INSTITUTION_ROOMS: [&str; 32] = [
    "4", "5", "6", "7", "107", "111", "К/З", "201", "204", "206", "207", "208", "С/З", "209",
    "301", "302", "303", "304", "305", "306", "307", "308", "3м", "4м", "5м", "6м", "8м", "14м",
    "15м", "18м", "20м", "21м",
];

/// Не меняем идентификаторы: на них ссылаются нагрузка и все сетки проекта.
pub fn add_institution_rooms(c: &mut Catalogs) {
    for number in INSTITUTION_ROOMS {
        let building = if number.ends_with('м') {
            "Мастерские"
        } else {
            "Основной корпус"
        };
        let existing = c
            .rooms
            .iter()
            .find(|(_, r)| room_number(&r.number) == number)
            .map(|(&id, _)| id);
        let Some(id) = existing.or_else(|| (1..=Id::MAX).find(|id| !c.rooms.contains_key(id)))
        else {
            continue;
        };
        let room = c.rooms.entry(id).or_insert_with(|| Room {
            number: number.into(),
            building: building.into(),
            kind: if number == "С/З" {
                "спортзал"
            } else {
                "обычная"
            }
            .into(),
            manager: None,
            mode: RoomMode::Common,
        });
        room.number = number.into();
        room.building = building.into();
        let teacher = match number {
            "111" => "Виниченко Е.П.",
            "301" => "Балдина И.П.",
            _ => continue,
        };
        if let Ok(teacher) = resolve_teacher(c, teacher) {
            c.preferred_rooms.insert(teacher, id);
        }
    }
}
fn subject(n: &str) -> String {
    match normalized(n)
        .replace('ё', "е")
        .replace(['–', '—'], "-")
        .trim_end_matches('.')
        .trim()
    {
        "фк" | "физкультура" => "физическая культура".into(),
        s => s.into(),
    }
}

/// Вызывать на копии проекта. При повторном импорте заменяются только пары
/// группа/дисциплина из книги за её учебный год, а не весь проект.
pub fn merge(
    c: &mut Catalogs,
    rows: &mut Vec<Assignment>,
    book: &LoadBook,
    links: &BTreeMap<String, TeacherLink>,
    starts: [NaiveDate; 2],
) -> Result<(), String> {
    if starts[0] >= starts[1] {
        return Err("Начало II семестра должно быть позже начала I семестра".into());
    }
    let mut incoming = BTreeMap::new();
    let mut resolved = BTreeMap::new();
    let mut sources = BTreeSet::new();
    for r in &book.rows {
        if !(1..=2).contains(&r.semester)
            || !(1..=53).contains(&r.weeks)
            || r.group.trim().is_empty()
            || r.discipline.trim().is_empty()
        {
            return Err("Проверьте группу, дисциплину, семестр и число недель".into());
        }
        let group = group(c, &r.group)?;
        let key = subject(&r.discipline);
        let discipline = resolve(
            &mut c.disciplines,
            &r.discipline,
            |d| subject(&d.name) == key,
            || Discipline {
                name: r.discipline.clone(),
                category: Category::General,
                remote_allowed: key != "физическая культура",
            },
        )?;
        let teacher = if r.teacher.is_empty() {
            None
        } else {
            let id = match links.get(&r.teacher) {
                Some(TeacherLink::Existing(id)) if c.teachers.contains_key(id) => *id,
                Some(TeacherLink::New(name)) => {
                    if let Some(&id) = resolved.get(name) {
                        id
                    } else {
                        let id = resolve_teacher(c, name)?;
                        resolved.insert(name, id);
                        id
                    }
                }
                _ => return Err(format!("Выберите преподавателя: {}", r.teacher)),
            };
            Some(id)
        };
        let mut rooms = Vec::new();
        for (rank, raw) in &r.rooms {
            let number = room_number(raw);
            let id = resolve(
                &mut c.rooms,
                raw,
                |room| room_number(&room.number) == number,
                || Room {
                    number: number.clone(),
                    building: if number.ends_with('м') {
                        "Мастерские"
                    } else {
                        "Основной корпус"
                    }
                    .into(),
                    kind: if number == "С/З" {
                        "Спорт.зал"
                    } else {
                        "Общего пользования"
                    }
                    .into(),
                    manager: None,
                    mode: RoomMode::Common,
                },
            )?;
            if !rooms.iter().any(|&(_, room)| room == id) {
                rooms.push((*rank, id));
            }
        }
        rooms.sort_by_key(|(rank, _)| *rank);
        let start = starts[usize::from(r.semester - 1)];
        let end = start
            .checked_add_signed(Duration::days(i64::from(r.weeks) * 7 - 1))
            .ok_or("Неверный период")?;
        if r.semester == 1 && end >= starts[1] {
            return Err("Семестры пересекаются. Проверьте даты начала.".into());
        }
        let from_vacancy = teacher.is_none();
        let key = (group, discipline, r.semester, from_vacancy);
        let mut previous = rows.iter().filter(|a| {
            a.year == book.year
                && (a.group, a.discipline, a.semester, a.from_vacancy) == key
                && (r.subgroup == Subgroup::Whole || a.subgroup == r.subgroup)
        });
        let old = previous.next().filter(|_| previous.next().is_none());
        let mut a = Assignment {
            year: book.year,
            semester: r.semester,
            start,
            end,
            group,
            discipline,
            teacher,
            from_vacancy,
            hours: r.hours,
            weeks: r.weeks,
            rooms,
            subgroup: r.subgroup,
            combined: false,
            practice: false,
            current_week_only: false,
            lesson_type: "Лекция".into(),
        };
        if let Some(old) = old {
            a.subgroup = old.subgroup;
            a.combined = old.combined;
            a.practice = old.practice;
            a.current_week_only = old.current_week_only;
            a.lesson_type.clone_from(&old.lesson_type);
            if from_vacancy {
                a.teacher = old.teacher;
            }
        }
        if r.subgroup == Subgroup::Two
            && incoming
                .get(&(key, Subgroup::One))
                .is_some_and(|first: &Assignment| first.teacher == a.teacher)
        {
            return Err(format!(
                "{} · {}: выберите разных преподавателей подгрупп",
                r.group, r.discipline
            ));
        }
        if incoming.insert((key, r.subgroup), a).is_some() {
            return Err(format!(
                "Повтор в книге: {}, {}, семестр {}",
                r.group, r.discipline, r.semester
            ));
        }
        sources.insert((group, discipline));
    }
    rows.retain(|a| a.year != book.year || !sources.contains(&(a.group, a.discipline)));
    rows.extend(incoming.into_values());
    validate(c, rows)
}

pub fn validate(c: &Catalogs, rows: &[Assignment]) -> Result<(), String> {
    for a in rows {
        if !c.groups.contains_key(&a.group)
            || !c.disciplines.contains_key(&a.discipline)
            || a.teacher.is_some_and(|id| !c.teachers.contains_key(&id))
            || a.rooms
                .iter()
                .any(|(p, id)| *p == 0 || !c.rooms.contains_key(id))
            || !(1..=2).contains(&a.semester)
            || !(1..=53).contains(&a.weeks)
            || a.hours == 0
            || a.end < a.start
        {
            return Err(
                "Неверный период, часы или связь со справочником в учебной нагрузке".into(),
            );
        }
    }
    Ok(())
}
