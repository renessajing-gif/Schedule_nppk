//! Закрепления и перевод академических часов в пары.
use crate::{
    catalogs::Id,
    schedule::{Subgroup, Weeks},
};

/// Исходные значения книги до сопоставления со справочниками.
#[derive(Debug, Default)]
pub struct LoadBook {
    pub year: i32,
    pub rows: Vec<LoadInput>,
    pub skipped: Vec<String>,
}

#[derive(Debug)]
pub struct LoadInput {
    pub group: String,
    pub subgroup: Subgroup,
    pub discipline: String,
    pub teacher: String,
    pub semester: u8,
    pub hours: u32,
    pub weeks: u16,
    pub rooms: Vec<(u16, String)>,
}

/// Отдельная строка семестра. Приоритет принадлежит назначению, а не кабинету.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct Assignment {
    pub year: i32,
    pub semester: u8,
    pub start: chrono::NaiveDate,
    pub end: chrono::NaiveDate,
    pub group: Id,
    pub discipline: Id,
    pub teacher: Option<Id>,
    pub from_vacancy: bool,
    pub hours: u32,
    pub weeks: u16,
    pub rooms: Vec<(u16, Id)>,
    pub subgroup: Subgroup,
    pub combined: bool,
    pub practice: bool,
    pub current_week_only: bool,
    pub lesson_type: String,
}

impl Assignment {
    pub fn term(&self) -> (i32, u8) {
        (self.year, self.semester)
    }

    pub fn pair_target(&self) -> u32 {
        let pairs = (f64::from(self.hours) / f64::from(self.weeks.max(1))).round() as u32;
        if self.current_week_only {
            pairs.div_ceil(2)
        } else {
            pairs
        }
    }

    /// Не меняет приоритеты Excel: после переназначения вакансии действует
    /// кабинет нового преподавателя, а не предыдущего.
    pub fn ranked_rooms(&self, c: &crate::catalogs::Catalogs) -> Vec<(u16, Id)> {
        let preferred = self
            .teacher
            .and_then(|t| c.preferred_rooms.get(&t))
            .copied();
        preferred
            .into_iter()
            .map(|id| (1, id))
            .chain(
                self.rooms
                    .iter()
                    .copied()
                    .filter(|(_, id)| Some(*id) != preferred),
            )
            .filter(|(_, id)| {
                c.rooms.get(id).is_some_and(|room| {
                    c.disciplines
                        .get(&self.discipline)
                        .is_some_and(|d| room.accepts(d))
                })
            })
            .collect()
    }

    pub fn matches(&self, lesson: &crate::schedule::Lesson) -> bool {
        self.discipline == lesson.discipline
            && self.teacher.is_some_and(|id| lesson.teachers.contains(&id))
            && lesson
                .attendees
                .iter()
                .any(|a| a.group == self.group && a.subgroup.overlaps(self.subgroup))
    }

    pub fn active(&self, date: chrono::NaiveDate) -> bool {
        self.start <= date && date <= self.end
    }
}
#[derive(Debug, Clone)]
pub struct Workload {
    pub group: Id,
    pub discipline: Id,
    pub subgroup: Subgroup,
    pub teachers: Vec<Id>,
    pub default_room: Option<Id>,
    pub semester: u8,
    pub semester_hours: u32,
    pub weekly_hours: u16,
    pub weeks: Weeks,
}
/// Для обеих недель среднее соответствует часам; для одной недели нечётный объём
/// невозможно выразить целыми парами без отдельного календарного исключения.
pub fn pairs(hours: u16, weeks: Weeks) -> Result<[u16; 2], &'static str> {
    match weeks {
        Weeks::Both => Ok([hours.div_ceil(2), hours / 2]),
        Weeks::First if hours.is_multiple_of(2) => Ok([hours / 2, 0]),
        Weeks::Second if hours.is_multiple_of(2) => Ok([0, hours / 2]),
        _ => Err("Нечётные часы одной недели требуют календарного распределения"),
    }
}
/// Число дистанционных пар в каждой неделе. Приоритет настройки:
/// дисциплина -> группа -> глобальная. Для одной пары формат чередуется.
pub fn remote_pairs(
    pairs: [u16; 2],
    allowed: bool,
    professional: bool,
    global: u8,
    group: Option<u8>,
    discipline: Option<u8>,
) -> Result<[u16; 2], &'static str> {
    if [Some(global), group, discipline]
        .into_iter()
        .flatten()
        .any(|v| v > 100)
    {
        return Err("Доля должна быть от 0 до 100");
    }
    if !allowed || professional {
        return Ok([0, 0]);
    }
    let share = u32::from(discipline.or(group).unwrap_or(global));
    if pairs == [1, 1] && share == 50 {
        return Ok([1, 0]);
    }
    Ok(pairs.map(|n| (u32::from(n) * share / 100) as u16))
}
