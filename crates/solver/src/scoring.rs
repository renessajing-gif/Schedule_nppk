//! Мягкие критерии: штрафы не отменяют жёсткие ограничения.
use schedule_domain::{
    catalogs::{Catalogs, Category, Id},
    schedule::Lesson,
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug, Clone)]
pub struct Weights {
    pub group_gaps: u32,
    pub late_start: u32,
    pub uneven_discipline: u32,
    pub difficult_last: u32,
    pub uneven_days: u32,
    pub saturday_alternation: u32,
    pub professional_late: u32,
}
impl Default for Weights {
    fn default() -> Self {
        Self {
            group_gaps: 10,
            late_start: 3,
            uneven_discipline: 2,
            difficult_last: 4,
            uneven_days: 2,
            saturday_alternation: 1,
            professional_late: 3,
        }
    }
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Score {
    pub penalty: u64,
}
/// Каждый вес можно отключить нулём. Считаем половины группы отдельно,
/// чтобы параллельные занятия не создавали ложных окон и перегрузки.
pub fn evaluate(c: &Catalogs, lessons: &[Lesson], difficult: &BTreeSet<Id>, w: &Weights) -> Score {
    let mut penalty = 0_u64;
    for group in c.groups.keys() {
        for half in [1, 2] {
            let mut saturday: [BTreeSet<Id>; 2] = Default::default();
            for week in [1, 2] {
                let relevant: Vec<_> = lessons
                    .iter()
                    .filter(|l| {
                        l.weeks.includes(week)
                            && l.attendees
                                .iter()
                                .any(|a| a.group == *group && a.subgroup.contains(half))
                    })
                    .collect();
                let mut load = [0_u64; 6];
                let mut disciplines = BTreeMap::<Id, [u64; 6]>::new();
                for day in 1..=6 {
                    let day_lessons: Vec<_> = relevant
                        .iter()
                        .filter(|l| l.day == day && (1..=6).contains(&l.slot))
                        .collect();
                    let slots: BTreeSet<_> = day_lessons.iter().map(|l| l.slot).collect();
                    load[usize::from(day - 1)] = slots.len() as u64;
                    if let (Some(first), Some(last)) = (slots.first(), slots.last()) {
                        penalty += (u64::from(last - first + 1) - slots.len() as u64)
                            * u64::from(w.group_gaps);
                        penalty += u64::from(first - 1) * u64::from(w.late_start);
                        for l in day_lessons {
                            if difficult.contains(&l.discipline) && l.slot == *last {
                                penalty += u64::from(w.difficult_last);
                            }
                            if c.disciplines
                                .get(&l.discipline)
                                .is_some_and(|d| d.category == Category::Professional)
                            {
                                penalty += u64::from(l.slot - 1) * u64::from(w.professional_late);
                            }
                            disciplines.entry(l.discipline).or_default()[usize::from(day - 1)] += 1;
                            if day == 6 {
                                saturday[usize::from(week - 1)].insert(l.discipline);
                            }
                        }
                    }
                }
                for i in 0..6 {
                    for j in i + 1..6 {
                        penalty += load[i].abs_diff(load[j]) * u64::from(w.uneven_days);
                    }
                }
                for counts in disciplines.values() {
                    for n in counts {
                        penalty += n.saturating_sub(1) * u64::from(w.uneven_discipline);
                    }
                }
            }
            penalty += saturday[0].intersection(&saturday[1]).count() as u64
                * u64::from(w.saturday_alternation);
        }
    }
    Score { penalty }
}
