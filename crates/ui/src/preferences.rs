//! Параметры проекта. Настройки автоподбора сохраняются независимо от ручной сетки.
use chrono::{Datelike, NaiveDate};
use schedule_domain::{
    schedule::{Lesson, MAX_DAILY_PAIRS},
    validation::{Code, Issue, Severity},
};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectSettings {
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub hours_per_lesson: u8,
    pub max_per_day: u8,
    pub weeks: u8,
    pub weekdays: u8,
    pub auto_first: u8,
    pub auto_last: u8,
    pub subgroups: u8,
    pub teacher_room_priority: bool,
}
impl Default for ProjectSettings {
    fn default() -> Self {
        let year = chrono::Local::now().year();
        Self {
            start: NaiveDate::from_ymd_opt(year, 1, 1).unwrap(),
            end: NaiveDate::from_ymd_opt(year, 12, 31).unwrap(),
            hours_per_lesson: 2,
            max_per_day: MAX_DAILY_PAIRS,
            weeks: 2,
            weekdays: 6,
            auto_first: 1,
            auto_last: 6,
            subgroups: 2,
            teacher_room_priority: true,
        }
    }
}
impl ProjectSettings {
    pub fn validate(&self) -> Result<(), String> {
        if self.start > self.end {
            return Err("Начало учебного периода должно быть не позже окончания".into());
        }
        if self.hours_per_lesson != 2 || self.weeks != 2 || self.subgroups != 2 {
            return Err(
                "Текущая модель: 2 академических часа в паре, 2 недели и 2 подгруппы".into(),
            );
        }
        if !(5..=6).contains(&self.weekdays)
            || !(1..=MAX_DAILY_PAIRS).contains(&self.max_per_day)
            || !(1..=6).contains(&self.auto_first)
            || !(self.auto_first..=6).contains(&self.auto_last)
        {
            return Err("Проверьте число дней, дневной максимум (1–4) и диапазон пар 1–6".into());
        }
        Ok(())
    }
    pub fn issues(&self, lessons: &[Lesson]) -> Vec<Issue> {
        let mut out = vec![];
        let mut add = |week, ids, message| {
            out.push(Issue {
                code: Code::InvalidValue,
                severity: Severity::Error,
                week,
                lessons: ids,
                message,
            })
        };
        if let Err(e) = self.validate() {
            add(None, vec![], e);
            return out;
        }
        for l in lessons {
            if l.day > self.weekdays {
                add(
                    None,
                    vec![l.id],
                    "Занятие стоит вне выбранной учебной недели".into(),
                );
            }
        }
        if self.max_per_day < MAX_DAILY_PAIRS {
            out.extend(schedule_domain::validation::daily_limits(
                lessons,
                &[],
                self.max_per_day,
            ));
        }
        out
    }
}
