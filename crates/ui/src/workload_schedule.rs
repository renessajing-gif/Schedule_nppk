//! Подстановка назначения и проверяемое предложение обмена кабинетами.
use crate::state::{Editor, Project};
use chrono::NaiveDate;
use schedule_domain::{
    catalogs::{Id, RoomMode},
    schedule::*,
    validation::Severity,
    workload::Assignment,
};

fn overlaps(a: &Lesson, b: &Lesson) -> bool {
    a.id != b.id
        && a.day == b.day
        && a.slot == b.slot
        && (a.weeks == Weeks::Both || b.weeks == Weeks::Both || a.weeks == b.weeks)
}
impl Project {
    pub fn room_claims(&self, room: Id) -> String {
        self.assignments
            .iter()
            .filter_map(|a| {
                let teacher = a.teacher?;
                let (rank, _) = a
                    .ranked_rooms(&self.catalogs)
                    .into_iter()
                    .find(|(_, id)| *id == room)?;
                Some((rank, &self.catalogs.teachers[&teacher]))
            })
            .chain(
                self.catalogs
                    .preferred_rooms
                    .iter()
                    .filter(|(_, id)| **id == room)
                    .map(|(teacher, _)| (1, &self.catalogs.teachers[teacher])),
            )
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|(rank, name)| format!("{rank}: {name}"))
            .collect::<Vec<_>>()
            .join("  ·  ")
    }

    pub fn week_target(&self, group: Id, discipline: Id, date: NaiveDate, week: u8) -> usize {
        let mut weekly = [0.0_f64; 2];
        let mut imported = false;
        for row in self
            .assignments
            .iter()
            .filter(|a| a.group == group && a.discipline == discipline)
        {
            imported = true;
            if self.in_schedule(row, date) && row.teacher.is_some() {
                for half in [1, 2] {
                    if row.subgroup.contains(half) {
                        weekly[usize::from(half - 1)] +=
                            f64::from(row.hours) / f64::from(row.weeks);
                    }
                }
            }
        }
        if !imported {
            return usize::from(*self.targets.get(&discipline).unwrap_or(&0));
        }
        let hours = weekly[0].max(weekly[1]).round() as usize;
        // После балансировки не требуем ещё одну нечётную пару, если она уже стоит на чётной.
        let first = self.count(group, 1, Some(discipline));
        let second = self.count(group, 2, Some(discipline));
        let first_target = if first + second <= hours {
            hours.div_ceil(2).clamp(first, hours - second)
        } else {
            hours.div_ceil(2)
        };
        if week == 1 {
            first_target
        } else {
            hours - first_target
        }
    }
    pub fn fill_assignment(&self, e: &mut Editor, date: NaiveDate) {
        if e.id.is_none() && e.day == 6 && self.term_options.saturday_in_person {
            if let Some((&room, _)) = self
                .catalogs
                .rooms
                .iter()
                .find(|(_, r)| r.mode == RoomMode::Common && !r.is_gym())
            {
                e.place = Place::Room(room);
            }
        }
        let Some(row) = self
            .assignments
            .iter()
            .filter(|a| {
                a.group == e.group
                    && a.discipline == e.discipline
                    && self.in_schedule(a, date)
                    && a.teacher.is_some()
            })
            .min_by_key(|a| a.subgroup != e.subgroup)
        else {
            return;
        };
        e.teacher = row.teacher.unwrap();
        e.subgroup = row.subgroup;
        if e.day == 6 && matches!(e.place, Place::Remote(_)) {
            return;
        }
        let mut lesson = e.lesson(self);
        let ranked = row.ranked_rooms(&self.catalogs);
        let discipline = &self.catalogs.disciplines[&row.discipline];
        if row.rooms.is_empty() || ranked.is_empty() {
            if let Some((&id, _)) = self
                .catalogs
                .rooms
                .iter()
                .filter(|(_, r)| r.accepts(discipline))
                .filter(|(_, r)| r.manager == Some(e.teacher) || r.mode == RoomMode::Common)
                .filter(|(id, _)| {
                    !self
                        .lessons
                        .iter()
                        .any(|l| overlaps(l, &lesson) && l.place == Place::Room(**id))
                })
                .min_by_key(|(id, r)| {
                    (
                        r.manager != Some(e.teacher),
                        self.catalogs.preferred_rooms.get(&e.teacher) != Some(*id),
                        discipline.is_physical_education() && !r.is_gym(),
                    )
                })
            {
                e.place = Place::Room(id);
            }
            return;
        }
        let mut fallback = None;
        for (_, room) in ranked {
            let r = &self.catalogs.rooms[&room];
            if r.mode == RoomMode::Exclusive && r.manager != Some(e.teacher) {
                continue;
            }
            fallback.get_or_insert(room);
            lesson.place = Place::Room(room);
            if !self
                .lessons
                .iter()
                .any(|l| overlaps(l, &lesson) && l.place == lesson.place)
                || self.priority_move(&lesson, date).is_some()
            {
                e.place = lesson.place;
                return;
            }
        }
        // Не скрываем конфликт, если среди приоритетных нет свободных мест.
        if let Some(id) = fallback {
            e.place = Place::Room(id);
        }
    }
    fn assignment_at(&self, lesson: &Lesson, date: NaiveDate) -> Option<&Assignment> {
        self.assignments
            .iter()
            .find(|a| self.in_schedule(a, date) && a.matches(lesson))
    }
    /// Перенос только с согласия диспетчера. Существующее занятие не удаляем,
    /// не трогаем закреплённые пары и не обходим жёсткие ограничения кабинетов.
    pub fn priority_move(&self, lesson: &Lesson, date: NaiveDate) -> Option<Lesson> {
        let Place::Room(room) = lesson.place else {
            return None;
        };
        let rank = |a: &Assignment| {
            a.ranked_rooms(&self.catalogs)
                .into_iter()
                .find(|(_, id)| *id == room)
                .map(|(rank, _)| rank)
        };
        let mut occupied = self
            .lessons
            .iter()
            .filter(|l| l.place == lesson.place && overlaps(l, lesson));
        let other = occupied.next()?;
        if other.locked || occupied.next().is_some() {
            return None;
        }
        let old = self.assignment_at(other, date)?;
        if rank(self.assignment_at(lesson, date)?)? >= rank(old)? {
            return None;
        }
        for (_, alternative) in old.ranked_rooms(&self.catalogs) {
            if alternative == room {
                continue;
            }
            let mut moved = other.clone();
            moved.place = Place::Room(alternative);
            let mut draft = self.clone();
            draft.lessons = draft.candidate(moved.clone());
            if !draft
                .check_candidate(lesson.clone())
                .iter()
                .any(|i| i.severity == Severity::Error)
            {
                return Some(moved);
            }
        }
        None
    }
}
