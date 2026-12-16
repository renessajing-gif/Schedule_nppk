//! Активная сетка находится в Project.lessons и Project.special. При смене
//! семестра переносим её целиком, не копируя занятия в соседний семестр.
use crate::state::Project;
use chrono::NaiveDate;
use schedule_domain::{
    catalogs::{Catalogs, Id},
    schedule::{Lesson, Place, SpecialHours},
    validation::{self, Code, Mode, Severity},
    workload::Assignment,
};
use std::collections::BTreeSet;

pub type Term = (i32, u8);

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct TermOptions {
    pub saturday_in_person: bool,
    pub extra_pair: BTreeSet<Id>,
}
impl TermOptions {
    fn limit(&self, id: Id, base: u16) -> u16 {
        if base == 18 && self.extra_pair.contains(&id) {
            19
        } else {
            base
        }
    }
    fn effective_catalogs<'a>(&self, original: &'a Catalogs) -> std::borrow::Cow<'a, Catalogs> {
        let mut c = std::borrow::Cow::Borrowed(original);
        for id in &self.extra_pair {
            if let Some(group) = c.to_mut().groups.get_mut(id) {
                group.weekly_limit = self.limit(*id, group.weekly_limit);
            }
        }
        c
    }
}

pub fn label((year, semester): Term) -> String {
    format!(
        "{} семестр · {year}–{}",
        if semester == 1 { "I" } else { "II" },
        year.saturating_add(1)
    )
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct TermGrid {
    term: Term,
    #[serde(default)]
    options: TermOptions,
    lessons: Vec<Lesson>,
    special: SpecialHours,
}

impl Project {
    pub fn has_gym_conflict(&self, lessons: &[Lesson]) -> bool {
        lessons.iter().any(|l| match l.place {
            Place::Room(id) => self.catalogs.rooms.get(&id).is_some_and(|r| {
                self.catalogs
                    .disciplines
                    .get(&l.discipline)
                    .is_some_and(|d| !r.accepts(d))
            }),
            _ => false,
        })
    }
    pub fn options_for(&self, term: Term) -> TermOptions {
        if self.active_term == Some(term) {
            return self.term_options.clone();
        }
        self.other_terms
            .iter()
            .find(|g| g.term == term)
            .map(|g| g.options.clone())
            .unwrap_or_default()
    }
    pub fn weekly_limit(&self, group: Id) -> u16 {
        self.term_options
            .limit(group, self.catalogs.groups[&group].weekly_limit)
    }
    pub fn schedule_catalogs(&self) -> std::borrow::Cow<'_, Catalogs> {
        self.term_options.effective_catalogs(&self.catalogs)
    }
    pub fn extra_pair_groups(&self, term: Term) -> BTreeSet<Id> {
        let mut targets = std::collections::BTreeMap::new();
        for a in self
            .assignments
            .iter()
            .filter(|a| a.term() == term && a.teacher.is_some())
        {
            for half in [1, 2].into_iter().filter(|&half| a.subgroup.contains(half)) {
                *targets.entry((a.group, half)).or_insert(0u64) += u64::from(a.pair_target());
            }
        }
        self.catalogs
            .groups
            .iter()
            .filter_map(|(&id, g)| {
                let needed = [1, 2]
                    .into_iter()
                    .filter_map(|half| targets.get(&(id, half)))
                    .max()?;
                (g.weekly_limit == 18 && (37..=38).contains(needed)).then_some(id)
            })
            .collect()
    }
    pub(crate) fn teacher_in_schedule(&self, id: Id) -> bool {
        let used = |lessons: &[Lesson], special: &SpecialHours| {
            lessons.iter().any(|l| l.teachers.contains(&id))
                || special
                    .monday
                    .values()
                    .chain(special.thursday.values())
                    .any(|h| h.teacher == Some(id))
        };
        used(&self.lessons, &self.special)
            || self
                .other_terms
                .iter()
                .any(|grid| used(&grid.lessons, &grid.special))
    }
    pub fn terms(&self) -> BTreeSet<Term> {
        self.assignments
            .iter()
            .map(Assignment::term)
            .chain(self.active_term)
            .chain(self.other_terms.iter().map(|grid| grid.term))
            .collect()
    }

    pub fn term_dates(&self, term: Term) -> Option<(NaiveDate, NaiveDate)> {
        let rows = self.assignments.iter().filter(|a| a.term() == term);
        Some((
            rows.clone().map(|a| a.start).min()?,
            rows.map(|a| a.end).max()?,
        ))
    }

    pub fn schedule_dates(&self) -> (NaiveDate, NaiveDate) {
        let period = (self.settings.start, self.settings.end);
        let Some(bounds) = self.active_term.and_then(|term| self.term_dates(term)) else {
            return period;
        };
        // В старом проекте период мог быть вручную ограничен только II семестром.
        // Не показываем его календарь и даты печати поверх сетки I семестра.
        let intersection = (bounds.0.max(period.0), bounds.1.min(period.1));
        if intersection.0 <= intersection.1 {
            intersection
        } else {
            bounds
        }
    }

    pub(crate) fn initial_date(&self, today: NaiveDate) -> NaiveDate {
        use chrono::Datelike;
        let (start, end) = self.schedule_dates();
        let mut date = if self.active_term.is_some() && today > end {
            start
        } else {
            today.max(start)
        };
        while date.weekday().number_from_monday() > u32::from(self.settings.weekdays) {
            let Some(next) = date.succ_opt() else {
                break;
            };
            date = next;
        }
        date
    }

    /// У v24 одна безымянная сетка. Сохраняем её в том семестре, где
    /// совпадает больше всего пар (группа, предмет, преподаватель, подгруппа).
    pub fn ensure_term(&mut self, today: NaiveDate) {
        if self.active_term.is_some() {
            return;
        }
        self.active_term = self.terms().into_iter().max_by_key(|&term| {
            let rows: Vec<_> = self
                .assignments
                .iter()
                .filter(|a| a.term() == term)
                .collect();
            let matches = self
                .lessons
                .iter()
                .filter(|l| rows.iter().any(|a| a.matches(l)))
                .count();
            let distance = rows
                .iter()
                .map(|a| {
                    if today < a.start {
                        (a.start - today).num_days()
                    } else if today > a.end {
                        (today - a.end).num_days()
                    } else {
                        0
                    }
                })
                .min()
                .unwrap_or(i64::MAX);
            (
                matches,
                std::cmp::Reverse(distance),
                std::cmp::Reverse(term),
            )
        });
    }

    pub fn lessons_for(&self, term: Term) -> &[Lesson] {
        if self.active_term.is_none_or(|active| active == term) {
            return &self.lessons;
        }
        self.other_terms
            .iter()
            .find(|grid| grid.term == term)
            .map_or(&[], |grid| grid.lessons.as_slice())
    }

    pub fn in_schedule(&self, a: &Assignment, date: NaiveDate) -> bool {
        self.active_term
            .map_or_else(|| a.active(date), |term| a.term() == term)
    }

    pub fn switch_term(&mut self, term: Term) {
        if !self.terms().contains(&term) || self.active_term == Some(term) {
            return;
        }
        self.ensure_term(chrono::Local::now().date_naive());
        let Some(old) = self.active_term else {
            return;
        };
        if old == term {
            return;
        }
        let previous = TermGrid {
            term: old,
            options: std::mem::take(&mut self.term_options),
            lessons: std::mem::take(&mut self.lessons),
            special: std::mem::take(&mut self.special),
        };
        if let Some(index) = self.other_terms.iter().position(|g| g.term == term) {
            let next = self.other_terms.swap_remove(index);
            self.term_options = next.options;
            self.lessons = next.lessons;
            self.special = next.special;
        }
        self.other_terms.push(previous);
        self.active_term = Some(term);
    }

    pub(crate) fn validate_other_terms(&self) -> Result<(), String> {
        let mut seen = BTreeSet::new();
        if let Some(term) = self.active_term {
            if !(1..=2).contains(&term.1) {
                return Err("Некорректный семестр".into());
            }
            seen.insert(term);
        }
        for grid in &self.other_terms {
            if self.active_term.is_none()
                || !(1..=2).contains(&grid.term.1)
                || !seen.insert(grid.term)
            {
                return Err("Некорректная или повторная сетка семестра".into());
            }
            grid.special.validate(&self.catalogs)?;
            if let Some(issue) = validation::validate(
                &grid.options.effective_catalogs(&self.catalogs),
                &grid.lessons,
                &[],
                Mode::Manual,
            )
            .into_iter()
            .chain(self.settings.issues(&grid.lessons))
            .find(|i| {
                i.severity == Severity::Error
                    && !matches!(i.code, Code::DailyLimit | Code::GymDiscipline)
            }) {
                return Err(format!("{}: {}", label(grid.term), issue.message));
            }
        }
        Ok(())
    }
}
