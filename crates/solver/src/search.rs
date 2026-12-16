//! Жадное дополнение двух типовых недель. Существующие занятия неизменны.
use schedule_domain::{catalogs::*, schedule::*, validation::Severity, workload::Assignment};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

pub struct Limits {
    pub first: u8,
    pub last: u8,
    pub days: u8,
    pub daily: u8,
    pub teacher_priority: bool,
    pub saturday_in_person: bool,
    pub term: (i32, u8),
    pub week: u8,
}
#[derive(Default)]
pub struct Plan {
    pub added: Vec<Lesson>,
    pub unplaced: Vec<String>,
    pub limit_warnings: Vec<String>,
    pub saturday_warnings: Vec<String>,
    pub vacancies: usize,
    pub active: usize,
    pub counts: [usize; 2],
}

// У каждой группы и преподавателя шесть дневных масок занятых пар.
#[derive(Default, Clone)]
struct Calendar([u8; 6]);
impl Calendar {
    fn at(&self, day: u8) -> u8 {
        self.0[usize::from(day - 1)]
    }
    fn add(&mut self, l: &Lesson) {
        self.0[usize::from(l.day - 1)] |= 1 << l.slot;
    }
    fn total(&self) -> u32 {
        self.0.iter().map(|x| x.count_ones()).sum()
    }
}
fn gaps(mask: u8) -> u32 {
    if mask == 0 {
        0
    } else {
        8 - mask.leading_zeros() - mask.trailing_zeros() - mask.count_ones()
    }
}
#[derive(Default, Clone)]
struct Occupancy {
    groups: BTreeMap<(Id, u8), Calendar>,
    teachers: BTreeMap<Id, Calendar>,
    rooms: BTreeMap<Id, Calendar>,
    subjects: BTreeMap<(Id, Id, u8), usize>,
    preferred: BTreeMap<Id, Calendar>,
}
impl Occupancy {
    fn slots(&self, group: Id, day: u8) -> u8 {
        [1, 2]
            .into_iter()
            .filter_map(|half| self.groups.get(&(group, half)))
            .fold(0, |mask, g| mask | g.at(day))
    }
    fn add(&mut self, l: &Lesson, c: &Catalogs) {
        for a in &l.attendees {
            for h in [1, 2] {
                if a.subgroup.contains(h) {
                    self.groups.entry((a.group, h)).or_default().add(l);
                }
            }
            *self
                .subjects
                .entry((a.group, l.discipline, l.day))
                .or_default() += 1;
        }
        for t in &l.teachers {
            self.teachers.entry(*t).or_default().add(l);
        }
        if let Place::Room(id) = l.place {
            self.rooms.entry(id).or_default().add(l);
            if let Some(room) = c.rooms.get(&id).filter(|r| r.mode == RoomMode::Priority) {
                if let Some(manager) = room.manager {
                    self.preferred.entry(manager).or_default().add(l);
                }
            }
        }
    }
}

#[derive(Clone)]
struct Participant<'a> {
    row: &'a Assignment,
    teacher: Id,
    rooms: Vec<(u16, Id)>,
}
#[derive(Clone)]
struct Task<'a> {
    participants: Vec<Participant<'a>>,
    fixed: Option<(usize, u8, u8)>,
    remaining: u32,
    placed: [u32; 2],
}
struct Choice {
    cost: u32,
    day: u8,
    slot: u8,
    places: Vec<Place>,
}
fn usable_rooms(c: &Catalogs, a: &Assignment, teacher: Id) -> Vec<(u16, Id)> {
    let own = c.rooms.values().any(|r| r.manager == Some(teacher));
    let ranked = a.ranked_rooms(c);
    let discipline = &c.disciplines[&a.discipline];
    let pe = discipline.is_physical_education();
    let mut rooms = Vec::new();
    for (&id, r) in &c.rooms {
        if !r.accepts(discipline)
            || own && r.manager != Some(teacher)
            || r.mode == RoomMode::Exclusive && r.manager != Some(teacher)
        {
            continue;
        }
        let rank = ranked
            .iter()
            .find(|(_, room)| *room == id)
            .map(|(rank, _)| *rank);
        if own
            || rank.is_some()
            || ((a.rooms.is_empty() || ranked.is_empty()) && r.mode == RoomMode::Common)
        {
            rooms.push((rank.unwrap_or(u16::MAX), id));
        }
    }
    rooms.sort_by_key(|&(rank, id)| {
        (
            rank,
            c.preferred_rooms.get(&teacher) != Some(&id),
            pe && !c.rooms[&id].is_gym(),
            id,
        )
    });
    rooms
}

impl Task<'_> {
    // Если у второй подгруппы только один кабинет, первая может уступить его.
    fn choose_rooms(
        &self,
        c: &Catalogs,
        busy: &Occupancy,
        day: u8,
        bit: u8,
        places: &mut Vec<Place>,
        cost: &mut u32,
    ) -> bool {
        let Some(p) = self.participants.get(places.len()) else {
            return true;
        };
        for &(rank, id) in &p.rooms {
            if places.contains(&Place::Room(id))
                || busy.rooms.get(&id).is_some_and(|r| r.at(day) & bit != 0)
            {
                continue;
            }
            let room = &c.rooms[&id];
            if room.mode == RoomMode::Priority
                && room.manager.is_some_and(|m| {
                    m != p.teacher
                        && (self.participants.iter().any(|other| other.teacher == m)
                            || busy.teachers.get(&m).is_some_and(|t| t.at(day) & bit != 0))
                })
            {
                continue;
            }
            places.push(Place::Room(id));
            if self.choose_rooms(c, busy, day, bit, places, cost) {
                if c.preferred_rooms
                    .get(&p.teacher)
                    .is_some_and(|&preferred| id != preferred)
                {
                    *cost += 2;
                }
                if rank != u16::MAX {
                    *cost += u32::from(rank.saturating_sub(1).min(10));
                }
                return true;
            }
            places.pop();
        }
        false
    }

    fn best(
        &self,
        c: &Catalogs,
        busy: &Occupancy,
        limits: &Limits,
        saturday_only: bool,
    ) -> Option<Choice> {
        let a = self.participants[0].row;
        let group = &c.groups[&a.group];
        let discipline = &c.disciplines[&a.discipline];
        let empty = Calendar::default();
        let halves: Vec<_> = [1, 2]
            .into_iter()
            .filter(|&h| self.participants.iter().any(|p| p.row.subgroup.contains(h)))
            .map(|h| busy.groups.get(&(a.group, h)).unwrap_or(&empty))
            .collect();
        if halves
            .iter()
            .any(|g| g.total() >= u32::from(group.weekly_limit))
        {
            return None;
        }
        let mut best: Option<Choice> = None;
        let mdk = discipline.is_mdk();
        for day in 1..=limits.days {
            let saturday = day == 6;
            let remote = saturday && !limits.saturday_in_person;
            if saturday_only && !saturday {
                continue;
            }
            if (remote && (!discipline.remote_allowed || discipline.is_physical_education()))
                || (saturday && discipline.category == Category::Professional)
            {
                continue;
            }
            let mut limit = u16::from(limits.daily.min(MAX_DAILY_PAIRS));
            if saturday {
                limit = limit.min(group.saturday_limit);
            }
            let slots = busy.slots(a.group, day);
            let load = slots.count_ones();
            if saturday_only && load >= 2 {
                continue;
            }
            let repeats = *busy
                .subjects
                .get(&(a.group, a.discipline, day))
                .unwrap_or(&0) as u32;
            'slot: for slot in limits.first..=limits.last.min(last_slot(day)) {
                if self.fixed.is_some_and(|(_, d, s)| (day, slot) != (d, s)) {
                    continue;
                }
                let bit = 1 << slot;
                if (slots | bit).count_ones() > u32::from(limit)
                    || halves
                        .iter()
                        .any(|g| g.at(day) & bit != 0 || gaps(g.at(day) | bit) > 0)
                {
                    continue;
                }
                let mut windows = 0;
                for p in &self.participants {
                    let teacher = busy.teachers.get(&p.teacher).unwrap_or(&empty).at(day);
                    let occupied =
                        teacher | busy.preferred.get(&p.teacher).unwrap_or(&empty).at(day);
                    if occupied & bit != 0 || gaps(teacher | bit) > 1 {
                        continue 'slot;
                    }
                    windows += gaps(teacher | bit);
                }
                let mut places = Vec::with_capacity(self.participants.len());
                let mut rank = 0;
                if remote {
                    places.resize(
                        self.participants.len(),
                        Place::Remote(Platform::MaxAndMoodle),
                    );
                } else if !self.choose_rooms(c, busy, day, bit, &mut places, &mut rank) {
                    continue;
                }
                let score = load * 9
                    + repeats * 32
                    + u32::from(slot) * 3
                    + windows * 5
                    + u32::from(saturday)
                        * if mdk {
                            500
                        } else if self.participants.len() == 2 {
                            200
                        } else {
                            42
                        }
                    + rank * if limits.teacher_priority { 6 } else { 1 };
                if best.as_ref().is_none_or(|v| score < v.cost) {
                    best = Some(Choice {
                        cost: score,
                        day,
                        slot,
                        places,
                    });
                }
            }
        }
        best
    }
}

fn excess_pairs(c: &Catalogs, tasks: &[Task], initial: &[Occupancy; 2]) -> BTreeMap<Id, u64> {
    let mut needed = BTreeMap::new();
    for task in tasks {
        for p in &task.participants {
            for half in [1, 2].into_iter().filter(|&h| p.row.subgroup.contains(h)) {
                *needed.entry((p.row.group, half)).or_insert(0u64) += u64::from(task.remaining);
            }
        }
    }
    let mut over = BTreeMap::new();
    for (key @ (group, _), n) in needed {
        let used: u64 = initial
            .iter()
            .map(|occ| u64::from(occ.groups.get(&key).map_or(0, Calendar::total)))
            .sum();
        let excess = (used + n).saturating_sub(u64::from(c.groups[&group].weekly_limit) * 2);
        let old = over.entry(group).or_insert(0);
        *old = excess.max(*old);
    }
    over.retain(|_, n| *n > 0);
    over
}

const ORDER_VARIANTS: u32 = 64;

fn order_tasks(
    tasks: &mut [Task],
    limits: &Limits,
    attempt: u32,
    demand: &BTreeMap<Id, u64>,
    c: &Catalogs,
) {
    // Во втором проходе сначала размещаем занятия с наименьшим выбором
    // кабинетов (например, обе дисциплины ФК конкурируют за один С/З).
    // Ранжирование самих кабинетов и жёсткие запреты действуют во всех попытках.
    tasks.sort_by_key(|t| {
        let p = &t.participants[0];
        let priority = if limits.teacher_priority && attempt < 32 {
            p.rooms.first().map_or(u16::MAX, |r| r.0)
        } else {
            0
        };
        let order = if attempt == 0 {
            p.row.group
        } else {
            // Разные порядки при равном приоритете, воспроизводимые при повторном запуске.
            (p.row.group ^ p.row.discipline.rotate_left(8) ^ (attempt * 997))
                .wrapping_mul(2654435761)
        };
        let pressure = match attempt % ORDER_VARIANTS {
            32..=39 => u64::from(t.remaining),
            40..=47 => 0,
            n @ 48.. => demand[&p.teacher] + u64::from(t.remaining) * (u64::from(n) - 47),
            n if n % 3 == 0 => demand[&p.teacher],
            _ => u64::from(t.remaining) * 100 + demand[&p.teacher],
        };
        let scarcity = if attempt >= ORDER_VARIANTS {
            t.participants
                .iter()
                .map(|p| p.rooms.len())
                .min()
                .unwrap_or_default()
        } else {
            0
        };
        (
            t.fixed.is_none(),
            scarcity,
            !t.participants
                .iter()
                .any(|p| c.preferred_rooms.contains_key(&p.teacher)),
            std::cmp::Reverse(t.participants.len()),
            priority,
            std::cmp::Reverse(pressure),
            if attempt < 32 { p.rooms.len() } else { 0 },
            order,
        )
    });
}

fn place_tasks(
    c: &Catalogs,
    limits: &Limits,
    tasks: &mut [Task],
    busy: &mut [Occupancy; 2],
    mut id: Id,
    attempt: u32,
    check_time: impl Fn() -> Result<(), &'static str>,
) -> Result<Plan, String> {
    let mut candidate = Plan::default();
    // Сначала дополнить ручные подгруппы, затем зарезервировать по две
    // субботние пары из реальной нагрузки. Подгруппы по возможности оставляем очно.
    enum Phase {
        Manual,
        SaturdayWhole,
        SaturdayAny,
        SaturdayMdk,
        Regular,
    }
    for phase in [
        Phase::Manual,
        Phase::SaturdayWhole,
        Phase::SaturdayAny,
        Phase::SaturdayMdk,
        Phase::Regular,
    ] {
        let saturday = matches!(
            phase,
            Phase::SaturdayWhole | Phase::SaturdayAny | Phase::SaturdayMdk
        );
        if saturday && (limits.days < 6 || limits.daily < 2) {
            continue;
        }
        loop {
            let mut changed = false;
            let largest = tasks.iter().map(|t| t.remaining).max().unwrap_or(0);
            for task in tasks.iter_mut().filter(|t| t.remaining > 0) {
                check_time()?;
                let a = task.participants[0].row;
                if matches!(phase, Phase::Regular)
                    && task.remaining.saturating_add(attempt % 4) < largest.min(8)
                    && changed
                {
                    continue;
                }
                if matches!(phase, Phase::Manual) && task.fixed.is_none()
                    || matches!(phase, Phase::SaturdayWhole) && a.subgroup != Subgroup::Whole
                    || (saturday
                        && c.disciplines[&a.discipline].is_mdk()
                            != matches!(phase, Phase::SaturdayMdk))
                {
                    continue;
                }
                let choices = busy.iter().enumerate().filter_map(|(i, occ)| {
                    if a.current_week_only && i + 1 != usize::from(limits.week)
                        || task.fixed.is_some_and(|(w, _, _)| i != w)
                    {
                        return None;
                    }
                    let mut choice = task.best(c, occ, limits, saturday)?;
                    let count = occ
                        .groups
                        .get(&(a.group, if a.subgroup == Subgroup::Two { 2 } else { 1 }))
                        .map_or(0, Calendar::total);
                    choice.cost += count * 20 + task.placed[i] * 110;
                    Some((i, choice))
                });
                let Some((index, choice)) = choices.min_by_key(|(_, v)| v.cost) else {
                    continue;
                };
                for (p, place) in task.participants.iter().zip(choice.places) {
                    id = id
                        .checked_add(1)
                        .ok_or("Нет свободных идентификаторов пар")?;
                    let l = Lesson {
                        id,
                        discipline: a.discipline,
                        attendees: vec![Attendance {
                            group: a.group,
                            subgroup: p.row.subgroup,
                        }],
                        teachers: vec![p.teacher],
                        day: choice.day,
                        slot: choice.slot,
                        weeks: if index == 0 {
                            Weeks::First
                        } else {
                            Weeks::Second
                        },
                        place,
                        required_room_kind: None,
                        locked: false,
                        saturday_room_override: false,
                    };
                    busy[index].add(&l, c);
                    candidate.added.push(l);
                }
                candidate.counts[index] += 1;
                task.remaining -= 1;
                task.placed[index] += 1;
                changed = true;
            }
            if !changed {
                break;
            }
        }
    }
    Ok(candidate)
}

pub fn generate(
    c: &Catalogs,
    existing: &[Lesson],
    assignments: &[Assignment],
    limits: &Limits,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<Plan, String> {
    let check_time = || {
        if cancel.load(Ordering::Relaxed) {
            Err("Расчёт отменён")
        } else if Instant::now() >= deadline {
            Err("Истекло время автосоставления. Расписание не изменено.")
        } else {
            Ok(())
        }
    };
    check_time()?;
    if !(1..=2).contains(&limits.term.1)
        || !(1..=6).contains(&limits.days)
        || !(1..=6).contains(&limits.first)
        || !(limits.first..=6).contains(&limits.last)
        || !(1..=2).contains(&limits.week)
    {
        return Err("Проверьте параметры расписания".into());
    }
    if existing.iter().any(|l| l.day == 4 && l.slot == 6) {
        return Err("Перенесите старые шестые пары четверга перед расчётом.".into());
    }
    if let Some(issue) = crate::constraints::check(c, existing, existing)
        .into_iter()
        .find(|i| i.severity == Severity::Error)
    {
        return Err(issue.message);
    }
    let mut plan = Plan::default();
    let mut busy: [Occupancy; 2] = Default::default();
    let mut id = 0;
    for l in existing {
        id = id.max(l.id);
        for (index, occ) in busy.iter_mut().enumerate() {
            if l.weeks.includes(index as u8 + 1) {
                occ.add(l, c);
            }
        }
    }
    // Ручные пары вычитаются ровно один раз, даже при нескольких строках нагрузки.
    let mut credit = BTreeMap::new();
    for l in existing {
        for att in &l.attendees {
            for t in &l.teachers {
                let slots = credit
                    .entry((att.group, l.discipline, *t, att.subgroup))
                    .or_insert_with(Vec::new);
                for i in 0..2 {
                    if l.weeks.includes(i + 1) {
                        slots.push((usize::from(i), l.day, l.slot));
                    }
                }
            }
        }
    }
    let mut tasks = Vec::new();
    let mut demand = BTreeMap::new();
    let mut bundles: Vec<(Vec<Participant>, u32)> = Vec::new();
    let mut pairs = BTreeMap::new();
    let mut active_groups = std::collections::BTreeSet::new();
    for a in assignments.iter().filter(|a| a.term() == limits.term) {
        check_time()?;
        let Some(teacher) = a.teacher else {
            plan.vacancies += 1;
            continue;
        };
        if a.weeks == 0
            || !c.groups.contains_key(&a.group)
            || !c.teachers.contains_key(&teacher)
            || !c.disciplines.contains_key(&a.discipline)
        {
            return Err("Проверьте связи и недели в учебной нагрузке".into());
        }
        plan.active += 1;
        active_groups.insert(a.group);
        let target = a.pair_target();
        *demand.entry(teacher).or_insert(0u64) += u64::from(target);
        let p = Participant {
            row: a,
            teacher,
            rooms: usable_rooms(c, a, teacher),
        };
        if a.subgroup != Subgroup::Whole {
            let key = (
                a.group,
                a.discipline,
                a.year,
                a.semester,
                a.from_vacancy,
                a.current_week_only,
                target,
            );
            let index = *pairs.entry(key).or_insert(bundles.len());
            if let Some((bundle, _)) = bundles.get_mut(index) {
                if bundle.len() != 1
                    || bundle[0].row.subgroup == a.subgroup
                    || bundle[0].teacher == teacher
                {
                    return Err(format!(
                        "Проверьте подгруппы и преподавателей: {} · {}",
                        c.groups[&a.group].code, c.disciplines[&a.discipline].name
                    ));
                }
                bundle.push(p);
                continue;
            }
        }
        bundles.push((vec![p], target));
    }
    for (participants, mut remaining) in bundles {
        let a = participants[0].row;
        let mut manual = BTreeMap::new();
        for (index, p) in participants.iter().enumerate() {
            let available = credit
                .entry((a.group, a.discipline, p.teacher, p.row.subgroup))
                .or_default();
            let mut taken = 0;
            available.retain(|&slot| {
                if taken == remaining
                    || a.current_week_only && slot.0 + 1 != usize::from(limits.week)
                {
                    return true;
                }
                taken += 1;
                manual.entry(slot).or_insert_with(Vec::new).push(index);
                false
            });
        }
        if manual.len() > remaining as usize {
            return Err(format!(
                "{} · {}: совместите ручные пары подгрупп по времени",
                c.groups[&a.group].code, c.disciplines[&a.discipline].name
            ));
        }
        let mut placed = [0; 2];
        for (slot, credited) in manual {
            remaining -= 1;
            placed[slot.0] += 1;
            if credited.len() < participants.len() {
                let other = participants[1 - credited[0]].clone();
                tasks.push(Task {
                    participants: vec![other],
                    fixed: Some(slot),
                    remaining: 1,
                    placed: [0; 2],
                });
            }
        }
        if remaining > 0 {
            tasks.push(Task {
                participants,
                fixed: None,
                remaining,
                placed,
            });
        }
    }
    let base_tasks = tasks;
    let initial = busy;
    let mut best = None;
    // Не искать вариант лучше теоретического предела недельной нагрузки.
    let over = excess_pairs(c, &base_tasks, &initial);
    let unavoidable = over.values().sum::<u64>();
    for (&id, &extra) in &over {
        let group = &c.groups[&id];
        let max = u64::from(group.weekly_limit) * 2;
        plan.limit_warnings.push(format!(
            "{}: нужно {} пар за две недели, лимит {} × 2 = {max}. Не помещается: {extra}.",
            group.code,
            max + extra,
            group.weekly_limit
        ));
    }
    for attempt in 0..2 * ORDER_VARIANTS {
        let mut tasks = base_tasks.clone();
        let mut busy = initial.clone();
        order_tasks(&mut tasks, limits, attempt, &demand, c);
        let candidate = place_tasks(c, limits, &mut tasks, &mut busy, id, attempt, check_time)?;
        let missing = if limits.days == 6 {
            active_groups
                .iter()
                .map(|&group| {
                    busy.iter()
                        .map(|occ| 2u32.saturating_sub(occ.slots(group, 6).count_ones()))
                        .sum::<u32>()
                })
                .sum::<u32>()
        } else {
            0
        };
        let left = tasks.iter().map(|t| u64::from(t.remaining)).sum::<u64>();
        let saturday_mdk = candidate
            .added
            .iter()
            .filter(|l| l.day == 6 && c.disciplines[&l.discipline].is_mdk())
            .count();
        let score = (
            missing,
            left,
            saturday_mdk,
            tasks.iter().filter(|t| t.remaining > 0).count(),
        );
        if best.as_ref().is_none_or(|(old, _, _, _)| score < *old) {
            best = Some((score, candidate, tasks, busy));
        }
        if (missing == 0 && left == unavoidable && saturday_mdk == 0) || base_tasks.len() < 2 {
            break;
        }
    }
    let (_, candidate, tasks, busy) = best.unwrap();
    plan.added = candidate.added;
    plan.counts = candidate.counts;
    for task in tasks.iter().filter(|t| t.remaining > 0) {
        let a = task.participants[0].row;
        let teachers = task
            .participants
            .iter()
            .map(|p| c.teachers[&p.teacher].as_str())
            .collect::<Vec<_>>()
            .join(" / ");
        let group = &c.groups[&a.group];
        let full = busy
            .iter()
            .enumerate()
            .filter(|(i, _)| !a.current_week_only || *i + 1 == usize::from(limits.week))
            .all(|(_, occ)| {
                task.participants.iter().any(|p| {
                    [1, 2].into_iter().any(|half| {
                        p.row.subgroup.contains(half)
                            && occ
                                .groups
                                .get(&(a.group, half))
                                .is_some_and(|cal| cal.total() >= u32::from(group.weekly_limit))
                    })
                })
            });
        let reason = if full {
            "недельный лимит группы"
        } else if task.participants.iter().any(|p| p.rooms.is_empty()) {
            "нет подходящего кабинета или свободного дистанционного слота"
        } else {
            "нет общего свободного времени при заданных ограничениях"
        };
        plan.unplaced.push(format!(
            "{} · {} · {} — не размещено пар: {} ({reason})",
            group.code, c.disciplines[&a.discipline].name, teachers, task.remaining
        ));
    }
    if limits.days == 6 {
        for group in active_groups {
            for (i, occ) in busy.iter().enumerate() {
                let count = occ.slots(group, 6).count_ones();
                if count < 2 {
                    plan.saturday_warnings.push(format!("{} · неделя {}: в субботу {count} из 2 пар. Проверьте формат, лимиты и занятость.", c.groups[&group].code, i+1));
                }
            }
        }
    }
    check_time()?;
    let mut result = existing.to_vec();
    result.extend_from_slice(&plan.added);
    if let Some(issue) = crate::constraints::check(c, &result, existing)
        .into_iter()
        .find(|i| i.severity == Severity::Error)
    {
        return Err(issue.message);
    }
    check_time()?;
    Ok(plan)
}
