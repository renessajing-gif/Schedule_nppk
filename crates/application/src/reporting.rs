//! Плановая нагрузка. Два семестра — последовательные периоды, не две параллельные недели.
use schedule_domain::{
    catalogs::{Catalogs, Id},
    schedule::{Lesson, Subgroup},
    workload::Assignment,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Breakdown {
    #[default]
    Teachers,
    Groups,
    Rooms,
}

#[derive(Debug)]
pub struct LoadRow {
    pub name: String,
    pub entity: Option<(Id, u8)>,
    pub count: usize,
    pub hours: u64,
    pub weekly: f64,
    pub daily: f64,
}

#[derive(Default)]
struct Totals {
    related: BTreeSet<Id>,
    hours: u64,
}
impl Totals {
    fn add(&mut self, related: Id, hours: u32) {
        self.related.insert(related);
        self.hours += u64::from(hours);
    }
}

pub fn workload(
    c: &Catalogs,
    assignments: &[Assignment],
    kind: Breakdown,
    term: Option<(i32, u8)>,
    days: u8,
) -> Vec<LoadRow> {
    let selected = assignments
        .iter()
        .filter(|a| a.teacher.is_some() && term.is_none_or(|t| t == a.term()));
    let mut durations = BTreeMap::new();
    let mut totals = BTreeMap::<(Id, u8), Totals>::new();
    let mut split = BTreeSet::new();
    let mut group_subject_hours = BTreeMap::<(Id, u8, i32, u8, Id, bool), u32>::new();
    for a in selected.clone() {
        // Недель в семестре столько, сколько в самом длинном курсе, не сумма по дисциплинам.
        let weeks = durations.entry((a.year, a.semester)).or_insert(0);
        *weeks = a.weeks.max(*weeks);
        if a.subgroup != Subgroup::Whole {
            split.insert(a.group);
        }
    }
    for a in selected {
        match kind {
            Breakdown::Teachers => {
                if let Some(id) = a.teacher {
                    totals.entry((id, 0)).or_default().add(a.group, a.hours);
                }
            }
            Breakdown::Groups => {
                // Повтор одной дисциплины для двух параллельных подгрупп
                // не превращает одну пару группы в две пары. В каждой
                // строке подгруппы часы остаются планом этой подгруппы.
                let halves: Vec<u8> = if split.contains(&a.group) {
                    [1, 2]
                        .into_iter()
                        .filter(|half| a.subgroup.contains(*half))
                        .collect()
                } else {
                    vec![0]
                };
                for half in halves {
                    // Назначенные часы из раздела вакансий дополняют основной план.
                    let key = (
                        a.group,
                        half,
                        a.year,
                        a.semester,
                        a.discipline,
                        a.from_vacancy,
                    );
                    group_subject_hours
                        .entry(key)
                        .and_modify(|hours| *hours = (*hours).max(a.hours))
                        .or_insert(a.hours);
                }
            }
            Breakdown::Rooms => {
                if let Some(&(_, id)) = a.ranked_rooms(c).iter().min_by_key(|(rank, _)| *rank) {
                    totals.entry((id, 0)).or_default().add(a.group, a.hours);
                }
            }
        }
    }
    for ((group, half, _year, _semester, discipline, _vacancy), hours) in group_subject_hours {
        totals
            .entry((group, half))
            .or_default()
            .add(discipline, hours);
    }
    let weeks = durations
        .values()
        .map(|&n| f64::from(n))
        .sum::<f64>()
        .max(1.);
    let mut rows: Vec<_> = totals
        .into_iter()
        .filter_map(|((id, half), total)| {
            let name = match kind {
                Breakdown::Teachers => c.teachers.get(&id)?.clone(),
                Breakdown::Groups => {
                    let code = &c.groups.get(&id)?.code;
                    if half == 0 {
                        code.clone()
                    } else {
                        format!("{code} (подгруппа {half})")
                    }
                }
                Breakdown::Rooms => {
                    let r = c.rooms.get(&id)?;
                    format!("{} {}", r.number, r.kind).trim().to_owned()
                }
            };
            let weekly = total.hours as f64 / weeks;
            Some(LoadRow {
                name,
                entity: Some((id, half)),
                count: total.related.len(),
                hours: total.hours,
                weekly,
                daily: weekly / f64::from(days.max(1)),
            })
        })
        .collect();
    rows.sort_by_cached_key(|r| r.name.to_lowercase());
    rows
}

/// Реальная недельная занятость группы. Параллельные подгруппы в одном
/// времени считаются одной парой для группы, но остаются отдельными
/// занятиями для преподавателей и аудиторий.
pub fn scheduled_group_weekly(lessons: &[Lesson], group: Id, subgroup: u8) -> Option<f64> {
    if lessons.is_empty() {
        return None;
    }
    let mut weeks = [BTreeSet::new(), BTreeSet::new()];
    for lesson in lessons {
        let Some(attendee) = lesson
            .attendees
            .iter()
            .find(|a| a.group == group && (subgroup == 0 || a.subgroup.contains(subgroup)))
        else {
            continue;
        };
        let _ = attendee;
        for (index, week) in weeks.iter_mut().enumerate() {
            if lesson.weeks.includes(index as u8 + 1) {
                week.insert((lesson.day, lesson.slot));
            }
        }
    }
    if weeks.iter().all(BTreeSet::is_empty) {
        None
    } else {
        Some(
            weeks
                .iter()
                .map(|week| week.len() as f64 * 2.0)
                .max_by(f64::total_cmp)
                .unwrap_or_default(),
        )
    }
}
