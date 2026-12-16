//! Один валидатор для ручного редактирования, решателя и переносов.
use crate::{catalogs::*, curriculum::PlanRow, schedule::*, workload::Workload};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Automatic,
    Manual,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Confirmation,
    Warning,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    InvalidReference,
    InvalidValue,
    Duplicate,
    TeacherConflict,
    RoomConflict,
    GroupConflict,
    GroupWindows,
    WeeklyLimit,
    DailyLimit,
    TeacherWindows,
    SaturdayLimit,
    GymDiscipline,
    ProfessionalFormat,
    RemoteForbidden,
    RoomType,
    ManagerRoom,
    ExclusiveRoom,
    ManagerPriority,
    Locked,
    MissingTeacher,
    PlanMismatch,
    OddHours,
    WorkloadMismatch,
    RemoteDistribution,
}
#[derive(Debug, Clone)]
pub struct Issue {
    pub code: Code,
    pub severity: Severity,
    pub week: Option<u8>,
    pub lessons: Vec<Id>,
    pub message: String,
}
fn issue(code: Code, week: Option<u8>, lessons: Vec<Id>, message: impl Into<String>) -> Issue {
    Issue {
        code,
        severity: Severity::Error,
        week,
        lessons,
        message: message.into(),
    }
}
/// Параллельные подгруппы занимают один номер пары, нулевые часы не входят в сетку.
fn daily_slots(lessons: &[Lesson]) -> BTreeMap<(u8, Id, u8), BTreeSet<u8>> {
    let mut days = BTreeMap::new();
    for lesson in lessons.iter().filter(|l| l.slot != 0) {
        for week in [1, 2].into_iter().filter(|&w| lesson.weeks.includes(w)) {
            for a in &lesson.attendees {
                days.entry((week, a.group, lesson.day))
                    .or_insert_with(BTreeSet::new)
                    .insert(lesson.slot);
            }
        }
    }
    days
}

pub fn daily_limits(lessons: &[Lesson], previous: &[Lesson], limit: u8) -> Vec<Issue> {
    let mut old = None;
    daily_slots(lessons)
        .into_iter()
        .filter_map(|(key @ (week, group, day), slots)| {
            let count = slots.len();
            // Старую сетку с несколькими перегрузками можно исправлять по одной.
            if count <= usize::from(limit)
                || old
                    .get_or_insert_with(|| daily_slots(previous))
                    .get(&key)
                    .is_some_and(|before| before.len() >= count)
            {
                return None;
            }
            Some(issue(
                Code::DailyLimit,
                Some(week),
                vec![],
                format!("Группа {group}, день {day}: {count} пар при дневном максимуме {limit}"),
            ))
        })
        .collect()
}

/// `previous` обязательно передавать при автоматической перестройке существующего расписания.
pub fn validate(c: &Catalogs, lessons: &[Lesson], previous: &[Lesson], mode: Mode) -> Vec<Issue> {
    let mut out = validate_catalogs(c);
    out.extend(daily_limits(
        lessons,
        if mode == Mode::Manual { previous } else { &[] },
        MAX_DAILY_PAIRS,
    ));
    let mut ids = BTreeSet::new();
    for l in lessons {
        let mut add = |code, msg: &str| out.push(issue(code, None, vec![l.id], msg));
        if !ids.insert(l.id) {
            add(Code::Duplicate, "Повторяется идентификатор занятия");
        }
        if !(1..=6).contains(&l.day) || !(1..=6).contains(&l.slot) || l.attendees.is_empty() {
            add(
                Code::InvalidValue,
                "Неверный день, номер пары или пустой список групп",
            );
        }
        if l.teachers.is_empty() {
            add(Code::MissingTeacher, "Не назначен преподаватель");
        }
        if l.teachers.len() > 2
            || l.teachers.iter().collect::<BTreeSet<_>>().len() != l.teachers.len()
        {
            add(
                Code::InvalidValue,
                "Допускаются один или два разных преподавателя",
            );
        }
        for t in &l.teachers {
            if !c.teachers.contains_key(t) {
                add(
                    Code::InvalidReference,
                    "Преподаватель отсутствует в справочнике",
                );
            }
        }
        for (i, a) in l.attendees.iter().enumerate() {
            if !c.groups.contains_key(&a.group) {
                add(Code::InvalidReference, "Группа отсутствует в справочнике");
            }
            if l.attendees[..i]
                .iter()
                .any(|b| b.group == a.group && b.subgroup.overlaps(a.subgroup))
            {
                add(Code::Duplicate, "Повторяются участники общего занятия");
            }
        }
        match c.disciplines.get(&l.discipline) {
            None => add(
                Code::InvalidReference,
                "Дисциплина отсутствует в справочнике",
            ),
            Some(d) => {
                if d.category == Category::Professional
                    && (l.day == 6 || matches!(l.place, Place::Remote(_)))
                {
                    add(
                        Code::ProfessionalFormat,
                        "Профильные дисциплины только очно с понедельника по пятницу",
                    );
                }
                if (!d.remote_allowed || d.is_physical_education())
                    && matches!(l.place, Place::Remote(_))
                {
                    add(
                        Code::RemoteForbidden,
                        "Дисциплина не допускается дистанционно",
                    );
                }
            }
        }
        if let Place::Room(id) = l.place {
            match c.rooms.get(&id) {
                None => add(
                    Code::InvalidReference,
                    "Аудитория отсутствует в справочнике",
                ),
                Some(r) => {
                    if let Some(d) = c.disciplines.get(&l.discipline).filter(|d| !r.accepts(d)) {
                        // Не мешать исправлению старой сетки по одной паре.
                        if mode != Mode::Manual || !previous.contains(l) {
                            let group = l
                                .attendees
                                .first()
                                .and_then(|a| c.groups.get(&a.group))
                                .map_or("?", |g| g.code.as_str());
                            add(Code::GymDiscipline, &format!(
                                "Группа {group}, день {}, пара {}: кабинет не подходит для «{}». Физкультура и учебный модуль ФК проводятся только в С/З; другие дисциплины — в остальных кабинетах.",
                                l.day, l.slot, d.name
                            ));
                        }
                    }
                    if l.required_room_kind
                        .as_ref()
                        .is_some_and(|kind| kind != &r.kind)
                    {
                        add(Code::RoomType, "Тип аудитории не подходит занятию");
                    }
                    if r.mode == RoomMode::Exclusive
                        && !r.manager.is_some_and(|t| l.teachers.contains(&t))
                    {
                        add(Code::ExclusiveRoom, "Кабинет доступен только заведующему");
                    }
                }
            }
            for t in &l.teachers {
                let own: Vec<_> = c
                    .rooms
                    .iter()
                    .filter(|(_, r)| r.manager == Some(*t))
                    .map(|(id, _)| *id)
                    .collect();
                if !own.is_empty() && !own.contains(&id) {
                    add(
                        Code::ManagerRoom,
                        "Занятие заведующего должно проходить в его кабинете",
                    );
                }
            }
        }
    }
    if mode == Mode::Automatic {
        for old in previous.iter().filter(|l| l.locked) {
            if !lessons.iter().any(|l| l == old) {
                out.push(issue(
                    Code::Locked,
                    None,
                    vec![old.id],
                    "Автомат не может менять или удалять закреплённое занятие",
                ));
            }
        }
    }
    for week in [1, 2] {
        let active: Vec<_> = lessons.iter().filter(|l| l.weeks.includes(week)).collect();
        for (i, a) in active.iter().enumerate() {
            for b in &active[i + 1..] {
                if a.day != b.day || a.slot != b.slot {
                    continue;
                }
                for (bad, code, msg) in [
                    (
                        a.teachers.iter().any(|t| b.teachers.contains(t)),
                        Code::TeacherConflict,
                        "Преподаватель занят одновременно",
                    ),
                    (
                        matches!(a.place, Place::Room(_)) && a.place == b.place,
                        Code::RoomConflict,
                        "Аудитория занята одновременно",
                    ),
                    (
                        a.attendees.iter().any(|x| {
                            b.attendees
                                .iter()
                                .any(|y| x.group == y.group && x.subgroup.overlaps(y.subgroup))
                        }),
                        Code::GroupConflict,
                        "Группа или подгруппа занята одновременно",
                    ),
                ] {
                    if bad {
                        out.push(issue(code, Some(week), vec![a.id, b.id], msg));
                    }
                }
            }
            if let Place::Room(id) = a.place {
                if let Some(r) = c.rooms.get(&id) {
                    if r.mode == RoomMode::Priority {
                        if let Some(manager) = r.manager {
                            if !a.teachers.contains(&manager)
                                && active.iter().any(|b| {
                                    b.day == a.day
                                        && b.slot == a.slot
                                        && b.teachers.contains(&manager)
                                })
                            {
                                out.push(issue(Code::ManagerPriority,Some(week),vec![a.id],"Кабинет заведующего занят другим преподавателем во время занятия заведующего"));
                            }
                        }
                    }
                }
            }
        }
        for (id, g) in &c.groups {
            let count = |half: u8, saturday: bool| {
                active
                    .iter()
                    .filter(|l| {
                        (!saturday || l.day == 6)
                            && l.attendees
                                .iter()
                                .any(|a| a.group == *id && a.subgroup.contains(half))
                    })
                    .count()
            };
            let total = count(1, false).max(count(2, false));
            if total > usize::from(g.weekly_limit) {
                let mut e = issue(
                    Code::WeeklyLimit,
                    Some(week),
                    vec![],
                    format!(
                        "Группа {}: {} пар при лимите {}",
                        g.code, total, g.weekly_limit
                    ),
                );
                if mode == Mode::Manual {
                    e.severity = Severity::Confirmation;
                }
                out.push(e);
            }
            if count(1, true).max(count(2, true)) > usize::from(g.saturday_limit) {
                out.push(issue(
                    Code::SaturdayLimit,
                    Some(week),
                    vec![],
                    format!("Превышен лимит субботы у группы {}", g.code),
                ));
            }
        }
        let mut slots: BTreeMap<(Id, u8), BTreeSet<u8>> = BTreeMap::new();
        for l in &active {
            if (1..=6).contains(&l.slot) {
                for t in &l.teachers {
                    slots.entry((*t, l.day)).or_default().insert(l.slot);
                }
            }
        }
        for ((teacher, day), values) in slots {
            if let (Some(first), Some(last)) = (values.first(), values.last()) {
                if usize::from(last - first + 1) - values.len() > 1 {
                    out.push(issue(Code::TeacherWindows,Some(week),vec![],format!("Преподаватель {teacher}, день {day}: больше одной свободной пары между занятиями")));
                }
            }
        }
        // Для каждой половины группы занятия в течение дня должны идти подряд.
        // Параллельные занятия разных половин считаются занятыми слотами обеих.
        for (group, definition) in &c.groups {
            for half in [1, 2] {
                for day in 1..=6 {
                    let values: BTreeSet<_> = active
                        .iter()
                        .filter(|l| l.day == day && (1..=6).contains(&l.slot))
                        .filter(|l| {
                            l.attendees
                                .iter()
                                .any(|a| a.group == *group && a.subgroup.contains(half))
                        })
                        .map(|l| l.slot)
                        .collect();
                    if let (Some(first), Some(last)) = (values.first(), values.last()) {
                        if usize::from(last - first + 1) - values.len() > 0 {
                            out.push(issue(
                                Code::GroupWindows,
                                Some(week),
                                vec![],
                                format!(
                                    "Группа {}: окно между занятиями, день {day}",
                                    definition.code
                                ),
                            ));
                        }
                    }
                }
            }
        }
    }
    out
}
pub fn validate_catalogs(c: &Catalogs) -> Vec<Issue> {
    let mut out = vec![];
    for (teacher, room) in &c.preferred_rooms {
        if !c.teachers.contains_key(teacher) || !c.rooms.contains_key(room) {
            out.push(issue(
                Code::InvalidReference,
                None,
                vec![],
                "Приоритет кабинета ссылается на отсутствующую запись",
            ));
        }
    }
    for (id, details) in &c.teacher_details {
        if !c.teachers.contains_key(id) || !c.departments.contains_key(&details.department) {
            out.push(issue(
                Code::InvalidReference,
                None,
                vec![],
                "Преподаватель ссылается на отсутствующую кафедру",
            ));
        }
    }
    for (id, department) in &c.departments {
        if department.head.is_some_and(|head| {
            !c.teachers.contains_key(&head)
                || c.teacher_details
                    .get(&head)
                    .is_some_and(|t| t.department != *id)
        }) {
            out.push(issue(
                Code::InvalidReference,
                None,
                vec![],
                "Некорректный руководитель кафедры",
            ));
        }
    }
    for (id, g) in &c.groups {
        if g.code.trim().is_empty() || g.track.course == 0 || g.weekly_limit == 0 {
            out.push(issue(
                Code::InvalidValue,
                None,
                vec![],
                format!("Неверные параметры группы {id}"),
            ));
        }
        if !c
            .specialties
            .get(&g.track.specialty)
            .is_some_and(|s| s.admissions.contains(&(g.track.base, g.track.form)))
        {
            out.push(issue(
                Code::InvalidReference,
                None,
                vec![],
                format!("Для группы {id} нет специальности или набора на выбранной базе/форме"),
            ));
        }
    }
    for (id, r) in &c.rooms {
        if r.manager.is_some_and(|t| !c.teachers.contains_key(&t))
            || (r.mode != RoomMode::Common && r.manager.is_none())
        {
            out.push(issue(
                Code::InvalidReference,
                None,
                vec![],
                format!("Неверный заведующий кабинетом {id}"),
            ));
        }
    }
    out
}
pub fn validate_workload(
    c: &Catalogs,
    plan: &[PlanRow],
    rows: &[Workload],
    semester: u8,
) -> Vec<Issue> {
    let mut out = vec![];
    let mut plan_keys = BTreeSet::new();
    for p in plan.iter().filter(|p| p.semester == semester) {
        if !plan_keys.insert((p.track.clone(), p.semester, p.discipline)) {
            out.push(issue(
                Code::Duplicate,
                None,
                vec![],
                "Повтор строки учебного плана",
            ));
        }
        if p.hours == 0 || p.track.course == 0 || p.semester == 0 {
            out.push(issue(
                Code::InvalidValue,
                None,
                vec![],
                "Некорректные часы, курс или семестр плана",
            ));
        }
        if !c.disciplines.contains_key(&p.discipline)
            || !c
                .specialties
                .get(&p.track.specialty)
                .is_some_and(|s| s.admissions.contains(&(p.track.base, p.track.form)))
        {
            out.push(issue(
                Code::InvalidReference,
                None,
                vec![],
                "Учебный план ссылается на неизвестную дисциплину или набор",
            ));
        }
    }
    let mut keys = BTreeSet::new();
    for row in rows.iter().filter(|r| r.semester == semester) {
        let key = (row.group, row.discipline, row.subgroup);
        if !keys.insert(key) {
            out.push(issue(
                Code::Duplicate,
                None,
                vec![],
                "Повторная строка нагрузки",
            ));
        }
        if row.teachers.is_empty() {
            out.push(issue(
                Code::MissingTeacher,
                None,
                vec![],
                "В нагрузке отсутствует преподаватель",
            ));
        }
        if row.teachers.len() > 2
            || row.teachers.iter().collect::<BTreeSet<_>>().len() != row.teachers.len()
            || row.weekly_hours == 0
            || row.semester_hours == 0
        {
            out.push(issue(
                Code::InvalidValue,
                None,
                vec![],
                "Неверные часы или состав преподавателей в нагрузке",
            ));
        }
        if row.teachers.iter().any(|t| !c.teachers.contains_key(t))
            || !c.disciplines.contains_key(&row.discipline)
            || row.default_room.is_some_and(|r| !c.rooms.contains_key(&r))
        {
            out.push(issue(
                Code::InvalidReference,
                None,
                vec![],
                "Не найдены справочные данные нагрузки",
            ));
        }
        if row.weekly_hours % 2 != 0 {
            let mut e = issue(
                Code::OddHours,
                None,
                vec![],
                "Нечётные часы: требуется распределение по двум неделям",
            );
            e.severity = Severity::Warning;
            out.push(e);
        }
        if crate::workload::pairs(row.weekly_hours, row.weeks).is_err() {
            out.push(issue(
                Code::InvalidValue,
                None,
                vec![],
                "Нечётные часы нельзя разместить целыми парами только в одной типовой неделе",
            ));
        }
        match c.groups.get(&row.group) {
            None => out.push(issue(
                Code::InvalidReference,
                None,
                vec![],
                "Группа нагрузки не найдена",
            )),
            Some(g) => {
                let matches: Vec<_> = plan
                    .iter()
                    .filter(|p| {
                        p.track == g.track
                            && p.semester == semester
                            && p.discipline == row.discipline
                    })
                    .collect();
                if matches.len() != 1 || matches[0].hours != row.semester_hours {
                    out.push(issue(
                        Code::PlanMismatch,
                        None,
                        vec![],
                        "Часы нагрузки не совпадают с единственной строкой учебного плана",
                    ));
                }
            }
        }
    }
    for (group, g) in &c.groups {
        for p in plan
            .iter()
            .filter(|p| p.track == g.track && p.semester == semester)
        {
            let found: Vec<_> = rows
                .iter()
                .filter(|r| {
                    r.semester == semester && r.group == *group && r.discipline == p.discipline
                })
                .map(|r| r.subgroup)
                .collect();
            if !(found == [Subgroup::Whole]
                || (found.len() == 2
                    && found.contains(&Subgroup::One)
                    && found.contains(&Subgroup::Two)))
            {
                out.push(issue(
                    Code::PlanMismatch,
                    None,
                    vec![],
                    format!(
                        "Группа {}: нужна вся группа либо обе подгруппы по дисциплине {}",
                        g.code, p.discipline
                    ),
                ));
            }
        }
    }
    out
}
/// Сверка фактической расстановки с нагрузкой отдельно для каждой подгруппы и недели.
pub fn validate_placement(rows: &[Workload], lessons: &[Lesson]) -> Vec<Issue> {
    let mut out = vec![];
    for l in lessons {
        for a in &l.attendees {
            let matching: Vec<_> = rows
                .iter()
                .filter(|r| {
                    r.group == a.group && r.discipline == l.discipline && r.subgroup == a.subgroup
                })
                .collect();
            if matching.len() != 1
                || matching[0]
                    .teachers
                    .iter()
                    .copied()
                    .collect::<BTreeSet<_>>()
                    != l.teachers.iter().copied().collect::<BTreeSet<_>>()
            {
                out.push(issue(
                    Code::WorkloadMismatch,
                    None,
                    vec![l.id],
                    "Занятие не соответствует единственному закреплению нагрузки",
                ));
            }
        }
    }
    for row in rows {
        if let Ok(expected) = crate::workload::pairs(row.weekly_hours, row.weeks) {
            for week in [1, 2] {
                let actual = lessons
                    .iter()
                    .filter(|l| {
                        l.weeks.includes(week)
                            && l.discipline == row.discipline
                            && l.attendees
                                .iter()
                                .any(|a| a.group == row.group && a.subgroup == row.subgroup)
                    })
                    .count();
                if actual != usize::from(expected[usize::from(week - 1)]) {
                    out.push(issue(
                        Code::WorkloadMismatch,
                        Some(week),
                        vec![],
                        format!(
                            "Группа {}, дисциплина {}: размещено {actual}, требуется {}",
                            row.group,
                            row.discipline,
                            expected[usize::from(week - 1)]
                        ),
                    ));
                }
            }
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct RemotePolicy {
    pub global: u8,
    pub groups: BTreeMap<Id, u8>,
    pub disciplines: BTreeMap<Id, u8>,
}
impl Default for RemotePolicy {
    fn default() -> Self {
        Self {
            global: 50,
            groups: BTreeMap::new(),
            disciplines: BTreeMap::new(),
        }
    }
}
pub fn validate_remote_distribution(
    c: &Catalogs,
    rows: &[Workload],
    lessons: &[Lesson],
    policy: &RemotePolicy,
) -> Vec<Issue> {
    let mut out = vec![];
    if policy.global > 100
        || policy
            .groups
            .values()
            .chain(policy.disciplines.values())
            .any(|v| *v > 100)
    {
        out.push(issue(
            Code::InvalidValue,
            None,
            vec![],
            "Доля дистанционных пар должна быть в пределах 0..100",
        ));
        return out;
    }
    for row in rows {
        let Some(d) = c.disciplines.get(&row.discipline) else {
            continue;
        };
        let Ok(pairs) = crate::workload::pairs(row.weekly_hours, row.weeks) else {
            continue;
        };
        let Ok(expected) = crate::workload::remote_pairs(
            pairs,
            d.remote_allowed,
            d.category == Category::Professional,
            policy.global,
            policy.groups.get(&row.group).copied(),
            policy.disciplines.get(&row.discipline).copied(),
        ) else {
            continue;
        };
        for week in [1, 2] {
            let relevant: Vec<_> = lessons
                .iter()
                .filter(|l| {
                    l.weeks.includes(week)
                        && l.discipline == row.discipline
                        && l.attendees
                            .iter()
                            .any(|a| a.group == row.group && a.subgroup == row.subgroup)
                })
                .collect();
            let remote = relevant
                .iter()
                .filter(|l| matches!(l.place, Place::Remote(_)))
                .count();
            if remote != usize::from(expected[usize::from(week - 1)])
                || relevant
                    .iter()
                    .any(|l| matches!(l.place, Place::Remote(_)) && l.day != 6)
            {
                out.push(issue(Code::RemoteDistribution,Some(week),vec![],format!("Группа {}, дисциплина {}: дистанционных пар {remote}, требуется {} в субботу",row.group,row.discipline,expected[usize::from(week-1)])));
            }
        }
    }
    out
}

/// Полная проверка готового расписания семестра, включая план, закрепления и формат.
/// Для промежуточной ручной расстановки используйте validate: неразмещённая нагрузка
/// остаётся в отчёте, а не запрещает сохранить каждую отдельную правку.
pub fn validate_complete(
    c: &Catalogs,
    plan: &[PlanRow],
    rows: &[Workload],
    lessons: &[Lesson],
    semester: u8,
    policy: &RemotePolicy,
) -> Vec<Issue> {
    let mut out = validate(c, lessons, &[], Mode::Automatic);
    out.extend(validate_workload(c, plan, rows, semester));
    let relevant: Vec<_> = rows
        .iter()
        .filter(|r| r.semester == semester)
        .cloned()
        .collect();
    out.extend(validate_placement(&relevant, lessons));
    out.extend(validate_remote_distribution(c, &relevant, lessons, policy));
    out
}
