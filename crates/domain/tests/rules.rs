use schedule_domain::{
    calendar::*, catalogs::*, schedule::*, semester::*, validation::*, workload::*,
};
use std::collections::BTreeSet;
fn catalogs() -> Catalogs {
    let mut c = Catalogs::default();
    c.teachers.extend([
        (1, "Иванов".into()),
        (2, "Петров".into()),
        (3, "Сидоров".into()),
    ]);
    c.specialties.insert(
        1,
        Specialty {
            name: "ИС".into(),
            admissions: BTreeSet::from([(Base::Nine, StudyForm::FullTime)]),
        },
    );
    for id in [1, 2] {
        c.groups.insert(
            id,
            Group {
                code: format!("{id}01"),
                track: Track {
                    specialty: 1,
                    base: Base::Nine,
                    form: StudyForm::FullTime,
                    course: 1,
                },
                weekly_limit: 18,
                saturday_limit: 3,
            },
        );
    }
    c.disciplines.insert(
        1,
        Discipline {
            name: "История".into(),
            category: Category::General,
            remote_allowed: true,
        },
    );
    for id in [1, 2] {
        c.rooms.insert(
            id,
            Room {
                number: id.to_string(),
                building: "А".into(),
                kind: "обычная".into(),
                manager: None,
                mode: RoomMode::Common,
            },
        );
    }
    c
}
fn lesson(id: Id) -> Lesson {
    Lesson {
        id,
        discipline: 1,
        attendees: vec![Attendance {
            group: 1,
            subgroup: Subgroup::Whole,
        }],
        teachers: vec![1],
        day: 1,
        slot: 1,
        weeks: Weeks::Both,
        place: Place::Room(1),
        required_room_kind: None,
        locked: false,
        saturday_room_override: false,
    }
}
fn has(c: &Catalogs, ls: &[Lesson], code: Code) -> bool {
    validate(c, ls, &[], Mode::Automatic)
        .iter()
        .any(|e| e.code == code)
}
#[test]
fn valid_lesson_has_no_issues() {
    assert!(validate(&catalogs(), &[lesson(1)], &[], Mode::Automatic).is_empty());
}
#[test]
fn conflicts_cover_both_weeks_and_all_resources() {
    let issues = validate(&catalogs(), &[lesson(1), lesson(2)], &[], Mode::Automatic);
    for code in [
        Code::TeacherConflict,
        Code::RoomConflict,
        Code::GroupConflict,
    ] {
        for week in [1, 2] {
            assert!(issues
                .iter()
                .any(|e| e.code == code && e.week == Some(week)));
        }
    }
}
#[test]
fn separate_weeks_do_not_conflict() {
    let mut a = lesson(1);
    a.weeks = Weeks::First;
    let mut b = lesson(2);
    b.weeks = Weeks::Second;
    assert!(!has(&catalogs(), &[a, b], Code::GroupConflict));
}
#[test]
fn two_teachers_are_both_reserved() {
    let mut a = lesson(1);
    a.teachers = vec![1, 2];
    let mut b = lesson(2);
    b.teachers = vec![2];
    assert!(has(&catalogs(), &[a, b], Code::TeacherConflict));
}
#[test]
fn subgroup_parallelism_and_whole_group_conflict() {
    let mut a = lesson(1);
    a.attendees[0].subgroup = Subgroup::One;
    let mut b = lesson(2);
    b.attendees[0].subgroup = Subgroup::Two;
    b.teachers = vec![2];
    b.place = Place::Room(2);
    assert!(validate(&catalogs(), &[a.clone(), b.clone()], &[], Mode::Automatic).is_empty());
    a.attendees[0].subgroup = Subgroup::Whole;
    assert!(has(&catalogs(), &[a, b], Code::GroupConflict));
}
#[test]
fn subgroup_weekly_limit_uses_heavier_half_not_sum() {
    let mut c = catalogs();
    c.groups.get_mut(&1).unwrap().weekly_limit = 1;
    let mut a = lesson(1);
    a.attendees[0].subgroup = Subgroup::One;
    let mut b = lesson(2);
    b.slot = 2;
    b.attendees[0].subgroup = Subgroup::Two;
    assert!(!has(&c, &[a, b], Code::WeeklyLimit));
}
#[test]
fn remote_platforms_do_not_reserve_room() {
    let mut a = lesson(1);
    a.day = 6;
    a.place = Place::Remote(Platform::Max);
    let mut b = a.clone();
    b.id = 2;
    b.teachers = vec![2];
    b.attendees[0].group = 2;
    assert!(validate(&catalogs(), &[a, b], &[], Mode::Automatic).is_empty());
}
#[test]
fn saturday_still_checks_teachers() {
    let mut a = lesson(1);
    a.day = 6;
    a.place = Place::Remote(Platform::Moodle);
    let mut b = a.clone();
    b.id = 2;
    b.attendees[0].group = 2;
    assert!(has(&catalogs(), &[a, b], Code::TeacherConflict));
}
#[test]
fn teacher_gaps_count_empty_slots_not_gap_blocks() {
    let a = lesson(1);
    let mut b = lesson(2);
    b.slot = 4;
    assert!(has(
        &catalogs(),
        &[a.clone(), b.clone()],
        Code::TeacherWindows
    ));
    b.slot = 3;
    assert!(!has(&catalogs(), &[a, b], Code::TeacherWindows));
}
#[test]
fn group_must_not_have_windows_between_lessons() {
    let a = lesson(1);
    let mut b = lesson(2);
    b.slot = 3;
    assert!(has(
        &catalogs(),
        &[a.clone(), b.clone()],
        Code::GroupWindows
    ));
    b.slot = 2;
    assert!(!has(&catalogs(), &[a, b], Code::GroupWindows));
}
#[test]
fn gaps_are_per_day_and_week() {
    let a = lesson(1);
    let mut b = lesson(2);
    b.slot = 6;
    b.day = 2;
    assert!(!has(&catalogs(), &[a, b], Code::TeacherWindows));
}
#[test]
fn manual_limit_requires_confirmation() {
    let mut c = catalogs();
    c.groups.get_mut(&1).unwrap().weekly_limit = 1;
    let a = lesson(1);
    let mut b = lesson(2);
    b.slot = 2;
    let rows = [a, b];
    assert!(has(&c, &rows, Code::WeeklyLimit));
    assert!(validate(&c, &rows, &[], Mode::Manual)
        .iter()
        .any(|e| e.code == Code::WeeklyLimit && e.severity == Severity::Confirmation));
}
#[test]
fn saturday_allows_regular_classrooms_without_override() {
    let mut a = lesson(1);
    a.day = 6;
    for mode in [Mode::Automatic, Mode::Manual] {
        assert!(validate(&catalogs(), std::slice::from_ref(&a), &[], mode).is_empty());
    }
}
#[test]
fn gym_reserved_for_pe_even_with_generic_room_kind() {
    let mut c = catalogs();
    c.rooms.get_mut(&1).unwrap().number = "с/з".into();
    for mode in [Mode::Automatic, Mode::Manual] {
        assert!(validate(&c, &[lesson(1)], &[], mode)
            .iter()
            .any(|i| i.code == Code::GymDiscipline && i.severity == Severity::Error));
    }
    c.disciplines.get_mut(&1).unwrap().name = "ФИЗИЧЕСКАЯ КУЛЬТУРА".into();
    assert!(!has(&c, &[lesson(1)], Code::GymDiscipline));
    c.disciplines.get_mut(&1).unwrap().name = "ФК УЧЕБНЫЙ МОДУЛЬ".into();
    assert!(!has(&c, &[lesson(1)], Code::GymDiscipline));
    c.disciplines.get_mut(&1).unwrap().name = "Другой учебный модуль".into();
    assert!(has(&c, &[lesson(1)], Code::GymDiscipline));
}
#[test]
fn physical_education_requires_gym_in_manual_and_automatic_modes() {
    for name in ["ФИЗИЧЕСКАЯ КУЛЬТУРА", "ФК УЧЕБНЫЙ МОДУЛЬ", "ФК учебная"]
    {
        let mut c = catalogs();
        c.disciplines.get_mut(&1).unwrap().name = name.into();
        for mode in [Mode::Automatic, Mode::Manual] {
            assert!(validate(&c, &[lesson(1)], &[], mode)
                .iter()
                .any(|i| i.code == Code::GymDiscipline && i.severity == Severity::Error));
            let mut remote = lesson(1);
            remote.place = Place::Remote(Platform::Max);
            assert!(validate(&c, &[remote], &[], mode)
                .iter()
                .any(|i| i.code == Code::RemoteForbidden));
        }
        c.rooms.get_mut(&1).unwrap().number = "С/З".into();
        assert!(!has(&c, &[lesson(1)], Code::GymDiscipline));
    }
}
#[test]
fn profile_cannot_be_remote_or_saturday() {
    let mut c = catalogs();
    c.disciplines.get_mut(&1).unwrap().category = Category::Professional;
    let mut a = lesson(1);
    a.place = Place::Remote(Platform::Max);
    assert!(has(&c, &[a.clone()], Code::ProfessionalFormat));
    a.place = Place::Room(1);
    a.day = 6;
    assert!(has(&c, &[a], Code::ProfessionalFormat));
}
#[test]
fn remote_permission_independent_of_category() {
    let mut c = catalogs();
    c.disciplines.get_mut(&1).unwrap().remote_allowed = false;
    let mut a = lesson(1);
    a.place = Place::Remote(Platform::Max);
    assert!(has(&c, &[a], Code::RemoteForbidden));
}
#[test]
fn required_room_type_is_checked() {
    let mut a = lesson(1);
    a.required_room_kind = Some("компьютерный".into());
    assert!(has(&catalogs(), &[a], Code::RoomType));
}
#[test]
fn room_building_does_not_create_conflicts() {
    let a = lesson(1);
    let mut b = lesson(2);
    b.place = Place::Room(2);
    assert!(!has(&catalogs(), &[a, b], Code::RoomConflict));
}
#[test]
fn manager_own_room_and_exclusive_rules() {
    let mut c = catalogs();
    let r = c.rooms.get_mut(&2).unwrap();
    r.manager = Some(1);
    r.mode = RoomMode::Exclusive;
    assert!(has(&c, &[lesson(1)], Code::ManagerRoom));
    let mut a = lesson(1);
    a.teachers = vec![2];
    a.place = Place::Room(2);
    assert!(has(&c, &[a], Code::ExclusiveRoom));
}
#[test]
fn priority_room_only_when_manager_is_free() {
    let mut c = catalogs();
    let r = c.rooms.get_mut(&1).unwrap();
    r.manager = Some(2);
    r.mode = RoomMode::Priority;
    assert!(!has(&c, &[lesson(1)], Code::ManagerPriority));
    let mut b = lesson(2);
    b.teachers = vec![2];
    b.place = Place::Remote(Platform::Max);
    b.attendees[0].group = 2;
    assert!(has(&c, &[lesson(1), b], Code::ManagerPriority));
}
#[test]
fn locked_lesson_cannot_be_deleted_or_changed_by_solver() {
    let mut a = lesson(1);
    a.locked = true;
    assert!(validate(&catalogs(), &[], &[a.clone()], Mode::Automatic)
        .iter()
        .any(|e| e.code == Code::Locked));
    let mut b = a.clone();
    b.slot = 2;
    assert!(validate(&catalogs(), &[b], &[a], Mode::Automatic)
        .iter()
        .any(|e| e.code == Code::Locked));
}
#[test]
fn saturday_limit_is_independent() {
    let mut c = catalogs();
    c.groups.get_mut(&1).unwrap().saturday_limit = 0;
    let mut a = lesson(1);
    a.day = 6;
    a.place = Place::Remote(Platform::Max);
    assert!(has(&c, &[a], Code::SaturdayLimit));
}
#[test]
fn invalid_input_returns_diagnostics_without_panicking() {
    let mut a = lesson(1);
    a.slot = 0;
    a.day = 255;
    a.discipline = 99;
    a.teachers.clear();
    assert!(has(&catalogs(), &[a.clone()], Code::InvalidValue));
    assert!(has(&catalogs(), &[a], Code::MissingTeacher));
}
#[test]
fn odd_hours_and_remote_rounding() {
    assert_eq!(pairs(3, Weeks::Both), Ok([2, 1]));
    assert!(pairs(3, Weeks::First).is_err());
    assert_eq!(
        remote_pairs([1, 1], true, false, 50, None, None),
        Ok([1, 0])
    );
    assert_eq!(
        remote_pairs([3, 3], true, false, 50, None, None),
        Ok([1, 1])
    );
    assert_eq!(
        remote_pairs([4, 4], true, false, 50, Some(75), Some(25)),
        Ok([1, 1])
    );
}
fn date(s: &str) -> Date {
    s.parse().unwrap()
}
#[test]
fn semester_switches_on_monday_even_when_start_is_midweek() {
    let s = Semester {
        start: date("2026-09-02"),
        end: date("2026-12-31"),
        first_week: 2,
    };
    assert_eq!(s.week_on(date("2026-09-05")), Some(2));
    assert_eq!(s.week_on(date("2026-09-07")), Some(1));
    assert_eq!(s.week_on(date("2026-09-01")), None);
}
#[test]
fn teacher_change_preserves_past_dates() {
    let s = Semester {
        start: date("2026-09-07"),
        end: date("2026-09-14"),
        first_week: 1,
    };
    let t = TeacherChange {
        from: date("2026-09-14"),
        old: 1,
        new: 2,
        groups: BTreeSet::new(),
        disciplines: BTreeSet::new(),
    };
    let result = materialize(&s, &[lesson(1)], &[], &[t]).unwrap();
    assert_eq!(result[0].lesson.teachers, vec![1]);
    assert_eq!(result[1].lesson.teachers, vec![2]);
}
#[test]
fn date_transfer_does_not_change_template() {
    let s = Semester {
        start: date("2026-09-07"),
        end: date("2026-09-14"),
        first_week: 1,
    };
    let l = lesson(1);
    let change = Replacement {
        date: date("2026-09-07"),
        original_id: 1,
        replacement: Some(DatedLesson {
            date: date("2026-09-08"),
            lesson: l.clone(),
        }),
    };
    let result = materialize(&s, std::slice::from_ref(&l), &[change], &[]).unwrap();
    assert_eq!(l.day, 1);
    assert!(result
        .iter()
        .any(|x| x.date == date("2026-09-08") && x.lesson.day == 2));
    assert!(result
        .iter()
        .any(|x| x.date == date("2026-09-14") && x.lesson.day == 1));
}
#[test]
fn holiday_is_reported_until_processed() {
    let d = date("2026-09-07");
    let rule = DayRule {
        date: d,
        slots: BTreeSet::new(),
        groups: BTreeSet::new(),
        disciplines: BTreeSet::new(),
        action: DayAction::Transfer,
    };
    let report = validate_calendar(
        &catalogs(),
        &[DatedLesson {
            date: d,
            lesson: lesson(1),
        }],
        &[rule],
        Mode::Automatic,
    );
    assert_eq!(report.blocked.len(), 1);
}

fn workload() -> Workload {
    Workload {
        group: 1,
        discipline: 1,
        subgroup: Subgroup::Whole,
        teachers: vec![1],
        default_room: None,
        semester: 1,
        semester_hours: 72,
        weekly_hours: 4,
        weeks: Weeks::Both,
    }
}
#[test]
fn mixed_format_and_placement_reports_are_separate_from_conflicts() {
    let c = catalogs();
    let rows = [workload()];
    let a = lesson(1);
    let mut b = lesson(2);
    b.slot = 2;
    assert!(validate_placement(&rows, &[a.clone(), b.clone()]).is_empty());
    assert!(!validate_remote_distribution(
        &c,
        &rows,
        &[a.clone(), b.clone()],
        &RemotePolicy::default()
    )
    .is_empty());
    b.day = 6;
    b.place = Place::Remote(Platform::Max);
    assert!(validate_remote_distribution(&c, &rows, &[a, b], &RemotePolicy::default()).is_empty());
}
#[test]
fn placement_detects_wrong_teacher_and_unassigned_extra_lesson() {
    let mut l = lesson(1);
    l.teachers = vec![2];
    assert!(validate_placement(&[workload()], &[l])
        .iter()
        .any(|i| i.code == Code::WorkloadMismatch));
}
#[test]
fn invalid_plan_and_missing_subgroup_are_reported() {
    let c = catalogs();
    let plan = [schedule_domain::curriculum::PlanRow {
        track: c.groups[&1].track.clone(),
        semester: 1,
        discipline: 1,
        hours: 72,
    }];
    let mut w = workload();
    w.subgroup = Subgroup::One;
    assert!(validate_workload(&c, &plan, &[w], 1)
        .iter()
        .any(|i| i.code == Code::PlanMismatch));
    let mut plan = plan;
    plan[0].hours = 0;
    assert!(validate_workload(&c, &plan, &[], 1)
        .iter()
        .any(|i| i.code == Code::InvalidValue));
}
#[test]
fn calendar_accepts_two_occurrences_of_same_template_on_different_dates() {
    let a = DatedLesson {
        date: date("2026-09-07"),
        lesson: lesson(1),
    };
    let mut b = a.clone();
    b.date = date("2026-09-08");
    b.lesson.day = 2;
    let r = validate_calendar(&catalogs(), &[a, b], &[], Mode::Automatic);
    assert!(r.blocked.is_empty());
    assert!(r.schedule.iter().all(|(_, issues)| issues.is_empty()));
}
#[test]
fn hours_accounting_does_not_infer_conducted_from_date() {
    use schedule_domain::accounting::*;
    let b = HourBalance::from_statuses(
        8,
        [
            Status::Scheduled,
            Status::Conducted,
            Status::Transferred,
            Status::NotConducted,
        ],
    );
    assert_eq!(b.conducted, 2);
    assert_eq!(b.transferred, 2);
    assert_eq!(b.not_conducted, 2);
    assert_eq!(b.scheduled, 2);
}
