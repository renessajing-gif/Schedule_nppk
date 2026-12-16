//! Исключения не изменяют типовые недели. Необработанные блокировки выдаются как ошибки.
use crate::{
    catalogs::{Catalogs, Id},
    schedule::*,
    semester::{Date, Semester},
    validation::{self, Issue, Mode},
};
use chrono::Datelike;
use std::collections::BTreeSet;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayAction {
    Transfer,
    Cancel,
    Remote,
}
#[derive(Debug, Clone)]
pub struct DayRule {
    pub date: Date,
    pub slots: BTreeSet<u8>,
    pub groups: BTreeSet<Id>,
    pub disciplines: BTreeSet<Id>,
    pub action: DayAction,
}
impl DayRule {
    pub fn applies(&self, date: Date, l: &Lesson) -> bool {
        self.date == date
            && (self.slots.is_empty() || self.slots.contains(&l.slot))
            && (self.groups.is_empty()
                || l.attendees.iter().any(|a| self.groups.contains(&a.group)))
            && (self.disciplines.is_empty() || self.disciplines.contains(&l.discipline))
    }
}
#[derive(Debug, Clone)]
pub struct DatedLesson {
    pub date: Date,
    pub lesson: Lesson,
}
#[derive(Debug, Clone)]
pub struct Replacement {
    pub date: Date,
    pub original_id: Id,
    pub replacement: Option<DatedLesson>,
}
#[derive(Debug, Clone)]
pub struct TeacherChange {
    pub from: Date,
    pub old: Id,
    pub new: Id,
    pub groups: BTreeSet<Id>,
    pub disciplines: BTreeSet<Id>,
}
/// Материализация диапазона без изменения шаблона. Замены преподавателя применяются
/// последовательно по дате вступления в силу; прошедшие даты остаются неизменными.
pub fn materialize(
    semester: &Semester,
    template: &[Lesson],
    changes: &[Replacement],
    teachers: &[TeacherChange],
) -> Result<Vec<DatedLesson>, String> {
    semester.validate().map_err(str::to_string)?;
    let mut out = vec![];
    for date in semester
        .start
        .iter_days()
        .take_while(|d| *d <= semester.end)
    {
        let day = date.weekday().number_from_monday() as u8;
        let week = semester.week_on(date).ok_or("Дата вне семестра")?;
        for lesson in template
            .iter()
            .filter(|l| l.day == day && l.weeks.includes(week))
        {
            out.push(DatedLesson {
                date,
                lesson: lesson.clone(),
            });
        }
    }
    let mut keys = BTreeSet::new();
    for change in changes {
        if !keys.insert((change.date, change.original_id)) {
            return Err("Повторное исключение для одного занятия".into());
        }
        let index = out
            .iter()
            .position(|l| l.date == change.date && l.lesson.id == change.original_id)
            .ok_or("Исходное занятие исключения не найдено")?;
        out.remove(index);
        if let Some(new) = &change.replacement {
            if semester.week_on(new.date).is_none() || new.date.weekday().number_from_monday() > 6 {
                return Err("Перенос вне семестра или на воскресенье".into());
            }
            if new.lesson.id != change.original_id {
                return Err("Перенос должен сохранять идентификатор занятия".into());
            }
            out.push(new.clone());
        }
    }
    let mut sorted: Vec<_> = teachers.iter().collect();
    sorted.sort_by_key(|t| t.from);
    for item in &mut out {
        item.lesson.day = item.date.weekday().number_from_monday() as u8;
        for t in &sorted {
            if item.date >= t.from
                && (t.groups.is_empty()
                    || item
                        .lesson
                        .attendees
                        .iter()
                        .any(|a| t.groups.contains(&a.group)))
                && (t.disciplines.is_empty() || t.disciplines.contains(&item.lesson.discipline))
            {
                for teacher in &mut item.lesson.teachers {
                    if *teacher == t.old {
                        *teacher = t.new;
                    }
                }
            }
        }
    }
    Ok(out)
}
#[derive(Debug, Default)]
pub struct CalendarReport {
    pub schedule: Vec<(Date, Vec<Issue>)>,
    pub blocked: Vec<String>,
}
/// Проверяет фактические календарные недели, включая лимиты после переносов.
/// Изменения не сохраняются этой функцией; вызывающий код обязан отклонить ошибки.
pub fn validate_calendar(
    c: &Catalogs,
    lessons: &[DatedLesson],
    rules: &[DayRule],
    mode: Mode,
) -> CalendarReport {
    let mut report = CalendarReport::default();
    let mut weeks = std::collections::BTreeMap::<Date, Vec<Lesson>>::new();
    for item in lessons {
        let weekday = item.date.weekday().number_from_monday() as u8;
        if weekday > 6 {
            report
                .blocked
                .push(format!("{}: занятие в воскресенье", item.date));
            continue;
        }
        for rule in rules.iter().filter(|r| r.applies(item.date, &item.lesson)) {
            if rule.action != DayAction::Remote || matches!(item.lesson.place, Place::Room(_)) {
                report.blocked.push(format!(
                    "{}: занятие {} требует обработки {:?}",
                    item.date, item.lesson.id, rule.action
                ));
            }
        }
        if let Some(monday) = item
            .date
            .checked_sub_signed(chrono::Duration::days(i64::from(weekday - 1)))
        {
            let mut l = item.lesson.clone();
            l.day = weekday;
            l.weeks = Weeks::First;
            weeks.entry(monday).or_default().push(l);
        }
    }
    for (date, mut rows) in weeks {
        let original: Vec<_> = rows.iter().map(|l| l.id).collect();
        let mut occurrences = BTreeSet::new();
        for (i, l) in rows.iter_mut().enumerate() {
            if !occurrences.insert((l.day, l.id)) {
                report
                    .blocked
                    .push(format!("{date}: повтор экземпляра занятия {}", l.id));
            }
            l.id = i as Id;
        }
        let mut issues = validation::validate(c, &rows, &[], mode);
        for issue in &mut issues {
            for id in &mut issue.lessons {
                *id = original[*id as usize];
            }
        }
        report.schedule.push((date, issues));
    }
    report
}
