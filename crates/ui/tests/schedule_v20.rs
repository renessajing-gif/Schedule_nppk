use schedule_domain::{schedule::*, semester::Date, validation::Severity};
use schedule_solver::search::{self, Limits, Plan};
use schedule_ui::state::{Editor, Project};
use std::{
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

fn run(p: &Project, date: Date) -> Plan {
    let start = Instant::now();
    let s = &p.settings;
    let limits = Limits {
        term: p
            .assignments
            .iter()
            .find(|a| a.active(date))
            .unwrap()
            .term(),
        week: 1,
        days: s.weekdays,
        daily: s.max_per_day,
        first: s.auto_first,
        last: s.auto_last,
        teacher_priority: true,
        saturday_in_person: p.term_options.saturday_in_person,
    };
    let plan = search::generate(
        &p.schedule_catalogs(),
        &p.lessons,
        &p.assignments,
        &limits,
        start + Duration::from_secs(90),
        &AtomicBool::new(false),
    )
    .unwrap();
    println!(
        "{date}: {:?} added, {} unplaced rows, {} vacancies; {:?}",
        plan.counts,
        plan.unplaced.len(),
        plan.vacancies,
        start.elapsed()
    );
    plan
}
#[test]
fn regular_subjects_take_saturday_before_mdk_even_if_mdk_has_more_hours() {
    use schedule_domain::workload::{LoadBook, LoadInput};
    let date = Date::from_ymd_opt(2026, 9, 1).unwrap();
    let mut p = Project::empty();
    let book = LoadBook {
        year: 2026,
        skipped: vec![],
        rows: [
            ("МДК.01.02 Практикум", "Зайцев Н.И.", 8),
            ("Математика", "Зорина С.С.", 4),
        ]
        .into_iter()
        .map(|(d, t, h)| LoadInput {
            group: "123".into(),
            discipline: d.into(),
            teacher: t.into(),
            semester: 1,
            weeks: 16,
            hours: 16 * h,
            subgroup: Subgroup::Whole,
            rooms: vec![],
        })
        .collect(),
    };
    let links = schedule_application::workload::teachers(&p.catalogs, &book);
    schedule_application::workload::merge(
        &mut p.catalogs,
        &mut p.assignments,
        &book,
        &links,
        [date, Date::from_ymd_opt(2027, 1, 11).unwrap()],
    )
    .unwrap();
    for in_person in [true, false] {
        p.term_options.saturday_in_person = in_person;
        let plan = run(&p, date);
        assert_eq!(plan.added.len(), 12);
        assert_eq!(plan.added.iter().filter(|l| l.day == 6).count(), 4);
        for lesson in plan.added {
            if p.catalogs.disciplines[&lesson.discipline].is_mdk() {
                assert!(lesson.day <= 5 && matches!(lesson.place, Place::Room(_)));
            } else {
                assert_eq!(lesson.day, 6);
                assert_eq!(matches!(lesson.place, Place::Room(_)), in_person);
            }
        }
    }
}

#[test]
#[ignore = "Обе сетки и лимиты проверяются на копии проекта v25"]
fn saturday_and_weekly_budget() {
    let file = std::path::PathBuf::from(std::env::var_os("SCHEDULE_LEGACY_TEST").unwrap());
    let mut p = Project::load(&file).unwrap();
    let term = (2026, 2);
    p.switch_term(term);
    let start = p.term_dates(term).unwrap().0;
    let groups = p.extra_pair_groups(term);
    assert_eq!(
        groups
            .iter()
            .map(|id| p.catalogs.groups[id].code.as_str())
            .collect::<std::collections::BTreeSet<_>>(),
        std::collections::BTreeSet::from(["100/1", "100/2", "113", "141", "171"])
    );
    p.lessons.retain(|l| l.locked);
    for in_person in [false, true] {
        for extend in [false, true] {
            p.term_options.saturday_in_person = in_person;
            p.term_options.extra_pair = if extend {
                groups.clone()
            } else {
                Default::default()
            };
            let plan = run(&p, start);
            let mdk: Vec<_> = plan
                .added
                .iter()
                .filter(|l| l.day == 6 && p.catalogs.disciplines[&l.discipline].is_mdk())
                .collect();
            println!(
                "in_person {in_person} extended {extend} mdk {} diagnostics {:?} {:?}",
                mdk.len(),
                plan.limit_warnings,
                plan.unplaced
            );
            assert!(plan.saturday_warnings.is_empty());
            assert!(mdk.is_empty());
            assert!(!p.has_gym_conflict(&plan.added));
            for lesson in &plan.added {
                let subject = &p.catalogs.disciplines[&lesson.discipline];
                if subject.is_physical_education()
                    && p.assignments
                        .iter()
                        .any(|a| a.term() == term && a.matches(lesson) && !a.rooms.is_empty())
                {
                    assert!(
                        matches!(lesson.place,Place::Room(id) if p.catalogs.rooms[&id].is_gym())
                    );
                }
            }
            assert!(plan
                .added
                .iter()
                .filter(|l| l.day == 6)
                .all(|l| matches!(l.place, Place::Room(_)) == in_person));
            if extend {
                assert_eq!(plan.counts, [265, 265]);
                assert!(plan.unplaced.is_empty());
            } else {
                assert_eq!(plan.counts, [260, 260]);
                assert_eq!(plan.limit_warnings.len(), 5);
                assert!(plan.unplaced.iter().all(|s| s.contains("недельный лимит")));
            }
            let mut saved = p.clone();
            saved.lessons = plan.added;
            assert!(saved.issues().is_empty());
            let mut restored = Project::decode(&serde_json::to_vec(&saved).unwrap()).unwrap();
            restored.switch_term((2026, 1));
            for id in &groups {
                assert_eq!(restored.weekly_limit(*id), 18);
            }
            restored.switch_term(term);
            assert_eq!(restored.term_options.saturday_in_person, in_person);
            for id in &groups {
                assert_eq!(restored.weekly_limit(*id), if extend { 19 } else { 18 });
            }
        }
    }
}
#[test]
#[ignore = "Использует обе исходные книги колледжа"]
fn specialty_excel() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let book =
        schedule_documents::workload_excel::read(&dir.join("нагрузка 2026-2027_для Морозова.xlsx"))
            .unwrap();
    assert_eq!(book.year, 2026);
    let starts = [
        Date::from_ymd_opt(2026, 9, 1).unwrap(),
        Date::from_ymd_opt(2027, 1, 11).unwrap(),
    ];
    let general = schedule_documents::workload_excel::read(
        &dir.join("нагрузка_общеобразовательный цикл 2026-2027.xlsx"),
    )
    .unwrap();
    for combined in [false, true] {
        let mut p = Project::empty();
        if !combined {
            schedule_ui::state::add_institution_rooms(&mut p.catalogs);
        }
        let mut import = |b| {
            let links = schedule_application::workload::teachers(&p.catalogs, b);
            schedule_application::workload::merge(
                &mut p.catalogs,
                &mut p.assignments,
                b,
                &links,
                starts,
            )
            .unwrap();
        };
        if combined {
            import(&general);
        }
        import(&book);
        import(&book);
        assert_eq!(p.catalogs.groups.len(), if combined { 15 } else { 2 });
        let language = p
            .catalogs
            .disciplines
            .iter()
            .find(|(_, d)| d.name.starts_with("Иностранный язык в"))
            .unwrap()
            .0;
        let rows: Vec<_> = p
            .assignments
            .iter()
            .filter(|a| a.discipline == *language)
            .collect();
        assert_eq!(rows.len(), 8);
        for a in rows {
            assert_eq!(
                (a.hours, a.weeks),
                if a.semester == 1 { (24, 12) } else { (22, 11) }
            );
            let teacher = &p.catalogs.teachers[&a.teacher.unwrap()];
            assert!(teacher.starts_with(if a.subgroup == Subgroup::One {
                "Панченко"
            } else {
                "Фролова"
            }));
            assert!(!teacher.contains('/'));
            assert_eq!(p.week_target(a.group, *language, a.start, 1), 1);
        }
        for date in starts {
            let plan = run(&p, date);
            assert!(plan.saturday_warnings.is_empty());
            assert_eq!(
                plan.counts.iter().sum::<usize>(),
                if combined {
                    if date == starts[0] {
                        502
                    } else {
                        520
                    }
                } else {
                    72
                }
            );
            for group in p.catalogs.groups.keys() {
                for week in [1, 2] {
                    for day in 1..=6 {
                        let slots = plan
                            .added
                            .iter()
                            .filter(|l| {
                                l.day == day
                                    && l.weeks.includes(week)
                                    && l.attendees.iter().any(|a| a.group == *group)
                            })
                            .map(|l| l.slot)
                            .collect::<std::collections::BTreeSet<_>>();
                        assert!(slots.len() <= 4);
                        if day == 6 {
                            assert!(slots.len() >= 2);
                        }
                    }
                }
            }
            let pairs: Vec<_> = plan
                .added
                .iter()
                .filter(|l| l.discipline == *language)
                .collect();
            assert_eq!(pairs.len(), 8);
            for l in &pairs {
                assert!(pairs.iter().any(|r| r.day == l.day
                    && r.slot == l.slot
                    && r.weeks == l.weeks
                    && r.attendees[0].group == l.attendees[0].group
                    && r.attendees[0].subgroup != l.attendees[0].subgroup
                    && r.teachers != l.teachers
                    && r.place != l.place));
            }
            let mut result = p.clone();
            if !combined && date == starts[0] {
                use schedule_documents::pdf::*;
                let pair = pairs.iter().find(|l| l.weeks.includes(1)).unwrap();
                let req = DailyRequest {
                    day: pair.day,
                    week: 1,
                    date_label: "Нагрузка".into(),
                    groups: p.catalogs.groups.keys().copied().collect(),
                };
                let monday = Date::from_ymd_opt(2026, 9, 7).unwrap();
                let week = TeacherWeek {
                    teacher: pair.teachers[0],
                    monday,
                    week: 1,
                    weekdays: 6,
                    start: starts[0],
                    end: starts[1],
                };
                if windows_font().is_file() {
                    save_daily(
                        &p.catalogs,
                        &plan.added,
                        &req,
                        &dir.join(".local/v24-groups.pdf"),
                    )
                    .unwrap();
                    save_teacher_week(
                        &p.special,
                        &p.catalogs,
                        &plan.added,
                        &week,
                        &dir.join(".local/v24-week.pdf"),
                    )
                    .unwrap();
                }
            }
            result.lessons = plan.added;
            assert!(result.issues().is_empty());
            assert!(run(&result, date).added.is_empty());
        }
    }
}

#[test]
#[ignore = "Проверка копии локального проекта v24, путь в SCHEDULE_LEGACY_TEST"]
fn legacy_rebuild() {
    let path = std::path::PathBuf::from(std::env::var_os("SCHEDULE_LEGACY_TEST").unwrap());
    let mut p = Project::load(&path).unwrap();
    let saved_term = p.active_term.unwrap();
    let saved_lessons = p.lessons.clone();
    let saved_hours = p.special.clone();
    let teacher_count = p.catalogs.teachers.len();
    assert_eq!(p.settings.max_per_day, 4);
    let starts = [
        Date::from_ymd_opt(2026, 9, 1).unwrap(),
        Date::from_ymd_opt(2027, 1, 11).unwrap(),
    ];
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let original_counts = (
        p.catalogs.groups.len(),
        p.catalogs.disciplines.len(),
        p.assignments.len(),
    );
    for name in [
        "нагрузка 2026-2027_для Морозова.xlsx",
        "нагрузка_общеобразовательный цикл 2026-2027.xlsx",
    ] {
        let book = schedule_documents::workload_excel::read(&directory.join(name)).unwrap();
        let mut links = schedule_application::workload::teachers(&p.catalogs, &book);
        // При отказе от объединения можно выбрать карточку с текущей нагрузкой.
        for (name, link) in &mut links {
            use schedule_application::workload::{possible_duplicate, TeacherLink};
            if *link == TeacherLink::Ambiguous {
                let (short, _) = possible_duplicate(&p.catalogs, name).unwrap();
                *link = TeacherLink::Existing(short);
            }
        }
        schedule_application::workload::merge(
            &mut p.catalogs,
            &mut p.assignments,
            &book,
            &links,
            starts,
        )
        .unwrap();
    }
    assert_eq!(saved_term, (2026, 2));
    assert_eq!(p.catalogs.teachers.len(), teacher_count);
    assert_eq!(
        original_counts,
        (
            p.catalogs.groups.len(),
            p.catalogs.disciplines.len(),
            p.assignments.len()
        )
    );
    assert_eq!(p.catalogs.rooms.len(), 32);
    p.switch_term((2026, 3 - saved_term.1));
    assert!(p.lessons.is_empty());
    let mut p = Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap();
    p.switch_term(saved_term);
    assert_eq!(p.lessons, saved_lessons);
    assert_eq!(p.special, saved_hours);
    for date in starts {
        p.switch_term(if date == starts[0] {
            (2026, 1)
        } else {
            (2026, 2)
        });
        p.lessons.retain(|l| l.locked);
        let plan = run(&p, date);
        assert!(plan.saturday_warnings.is_empty());
        p.lessons.extend(plan.added);
        assert!(p.issues().is_empty());
        p = Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap();
    }
    assert!(!p.lessons_for((2026, 1)).is_empty());
    assert!(!p.lessons_for((2026, 2)).is_empty());
}

#[test]
fn separate_terms_keep_slots_locks_specials_and_personal_room_priorities() {
    use schedule_application::workload::{merge, teachers};
    use schedule_domain::workload::{LoadBook, LoadInput};
    let mut p = Project::empty();
    p.settings.weekdays = 5;
    let starts = [
        Date::from_ymd_opt(2026, 9, 1).unwrap(),
        Date::from_ymd_opt(2027, 1, 11).unwrap(),
    ];
    p.settings.start = starts[1];
    p.settings.end = Date::from_ymd_opt(2027, 6, 20).unwrap();
    let b = LoadBook {
        year: 2026,
        skipped: vec![],
        rows: [
            (1, "Виниченко", "История"),
            (2, "Балдина Ирина Петровна", "Право"),
        ]
        .into_iter()
        .map(|(semester, t, d)| LoadInput {
            group: "231".into(),
            discipline: d.into(),
            teacher: t.into(),
            semester,
            weeks: 10,
            hours: 20,
            rooms: vec![(1, "4".into())],
            subgroup: Subgroup::Whole,
        })
        .collect(),
    };
    let links = teachers(&p.catalogs, &b);
    merge(&mut p.catalogs, &mut p.assignments, &b, &links, starts).unwrap();
    assert_eq!(p.catalogs.teachers.len(), 2);
    p.ensure_term(starts[0]);
    for (idx, room) in ["111", "301"].iter().enumerate() {
        let term = (2026, idx as u8 + 1);
        p.switch_term(term);
        assert!(p.lessons.is_empty());
        assert!(p.special.monday.is_empty());
        assert_eq!(p.schedule_dates().0, starts[idx]);
        let a = p.assignments.iter().find(|a| a.term() == term).unwrap();
        let id = p.catalogs.preferred_rooms[&a.teacher.unwrap()];
        assert_eq!(&p.catalogs.rooms[&id].number, room);
        let mut editor = Editor::empty(a.group, 1, 1, a.discipline);
        p.fill_assignment(&mut editor, starts[idx]);
        assert_eq!(editor.place, Place::Room(id));
        let plan = run(&p, starts[idx]);
        assert_eq!(plan.counts, [1, 1]);
        assert!(plan
            .added
            .iter()
            .all(|l| a.matches(l) && l.place == Place::Room(id)));
        p.special.monday.insert(
            a.group,
            SpecialHour {
                teacher: a.teacher,
                room: Some(id),
            },
        );
        p.lessons = plan.added;
        p.lessons[0].locked = true;
    }
    let mut restored = Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap();
    for term in [(2026, 1), (2026, 2)] {
        restored.switch_term(term);
        let a = restored
            .assignments
            .iter()
            .find(|a| a.term() == term)
            .unwrap();
        assert_eq!(restored.special.monday[&a.group].teacher, a.teacher);
        assert_eq!(restored.lessons.len(), 2);
        assert!(restored.lessons[0].locked);
        assert!(restored.lessons.iter().all(|l| a.matches(l)));
        assert!(run(&restored, a.start).added.is_empty());
    }
}

#[test]
fn split_pairs_reserve_both_rooms_and_complete_manual_half() {
    use schedule_domain::workload::{LoadBook, LoadInput};
    let start = Date::from_ymd_opt(2026, 9, 1).unwrap();
    let mut p = Project::demo();
    p.lessons.clear();
    p.settings.weekdays = 5;
    let book = LoadBook {
        year: 2026,
        skipped: vec![],
        rows: [Subgroup::One, Subgroup::Two]
            .into_iter()
            .map(|subgroup| LoadInput {
                group: "100/1".into(),
                discipline: "Иностранный язык".into(),
                subgroup,
                teacher: if subgroup == Subgroup::One {
                    "Иванов И.И."
                } else {
                    "Петрова А.С."
                }
                .into(),
                semester: 1,
                hours: 32,
                weeks: 16,
                rooms: if subgroup == Subgroup::One {
                    vec![(1, "207".into()), (2, "107".into())]
                } else {
                    vec![(1, "207".into())]
                },
            })
            .collect(),
    };
    let links = schedule_application::workload::teachers(&p.catalogs, &book);
    schedule_application::workload::merge(
        &mut p.catalogs,
        &mut p.assignments,
        &book,
        &links,
        [start, Date::from_ymd_opt(2027, 1, 11).unwrap()],
    )
    .unwrap();
    let plan = run(&p, start);
    assert_eq!(plan.counts, [1, 1]);
    assert_eq!(plan.added.len(), 4);
    assert_eq!(plan.added[0].place, Place::Room(4));
    assert_eq!(plan.added[1].place, Place::Room(2));
    let mut first = plan.added[0].clone();
    first.day = 3;
    first.slot = 4;
    first.locked = true;
    p.lessons.push(first.clone());
    let next = run(&p, start);
    assert_eq!(next.added.len(), 3);
    let second = next.added.iter().find(|l| l.weeks == first.weeks).unwrap();
    assert_eq!(
        (second.day, second.slot, second.place),
        (3, 4, Place::Room(2))
    );
    p.lessons.extend(next.added);
    assert!(p.issues().is_empty());
    assert!(run(&p, start).added.is_empty());
    p.lessons.clear();
    p.assignments[0].rooms.truncate(1);
    assert!(run(&p, start).added.is_empty());
}

#[test]
#[ignore = "Использует исходную книгу колледжа"]
fn schedule_from_excel() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../нагрузка_общеобразовательный цикл 2026-2027.xlsx");
    let book = schedule_documents::workload_excel::read(&path).unwrap();
    let starts = [
        Date::from_ymd_opt(2026, 9, 1).unwrap(),
        Date::from_ymd_opt(2027, 1, 11).unwrap(),
    ];
    for date in starts {
        let mut p = Project::empty();
        let links = schedule_application::workload::teachers(&p.catalogs, &book);
        schedule_application::workload::merge(
            &mut p.catalogs,
            &mut p.assignments,
            &book,
            &links,
            starts,
        )
        .unwrap();
        let plan = run(&p, date);
        assert_eq!(plan.vacancies, 24);
        assert_eq!(plan.added.len(), if date == starts[0] { 430 } else { 448 });
        if date == starts[0] {
            assert!(plan.unplaced.is_empty());
        }
        assert!(plan.saturday_warnings.is_empty());
        assert!(plan.added.iter().any(|l| l.day == 4 && l.slot == 1));
        assert!(plan
            .added
            .iter()
            .all(|l| l.slot >= 1 && l.slot <= last_slot(l.day)));
        p.lessons = plan.added;
        assert!(p.issues().is_empty());
        assert!(run(&p, date).added.is_empty());
        let bytes = serde_json::to_vec_pretty(&p).unwrap();
        assert!(Project::decode(&bytes).is_ok());
    }
}
#[test]
fn zero_hours_are_separate_and_checked() {
    let mut p = Project::demo();
    assert_eq!(p.special.get(1, 1), None);
    assert!(p
        .catalogs
        .groups
        .keys()
        .all(|id| p.special.get(4, *id).is_some()));
    let h = SpecialHour {
        teacher: Some(1),
        room: Some(2),
    };
    p.special.monday.insert(1, h);
    p.special.thursday.insert(1, h);
    let copy = Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert_eq!(copy.special, p.special);
    assert_eq!(copy.count(1, 1, None), 8);
    p.special.monday.insert(2, h);
    assert!(p.special.validate(&p.catalogs).is_err());
    let old = Editor::empty(1, 4, 6, 2).lesson(&p);
    assert!(p.apply(old.clone(), false).is_err());
    p.special.monday.remove(&2);
    p.lessons.clear();
    p.lessons.push(old);
    assert_eq!(p.issues()[0].severity, Severity::Warning);
    assert!(Project::decode(&serde_json::to_vec(&p).unwrap()).is_ok());
}
#[test]
#[ignore = "Встроенный шрифт Windows; файлы для проверки печати"]
fn pdf_special_hours() {
    use schedule_documents::pdf::*;
    let mut p = Project::demo();
    p.special.monday.insert(
        1,
        SpecialHour {
            teacher: Some(2),
            room: Some(1),
        },
    );
    for day in [1, 2, 4] {
        let req = DailyRequest {
            day,
            week: 2,
            date_label: "День".into(),
            groups: vec![1, 2, 3],
        };
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../.local/v20-proof-{day}.pdf"));
        save_daily_with_hours(&p.special, &p.catalogs, &p.lessons, &req, &path).unwrap();
    }
}

#[test]
fn auto_respects_manual_parity_limits_and_cancellation() {
    use schedule_domain::workload::{LoadBook, LoadInput};
    let date = Date::from_ymd_opt(2026, 9, 1).unwrap();
    let mut p = Project::demo();
    p.lessons.clear();
    let book = LoadBook {
        year: 2026,
        rows: vec![LoadInput {
            group: "100/1".into(),
            subgroup: Subgroup::Whole,
            discipline: "Математика".into(),
            teacher: "Иванов И.И.".into(),
            semester: 1,
            hours: 32,
            weeks: 16,
            rooms: vec![(1, "207".into())],
        }],
        skipped: vec![],
    };
    let links = schedule_application::workload::teachers(&p.catalogs, &book);
    schedule_application::workload::merge(
        &mut p.catalogs,
        &mut p.assignments,
        &book,
        &links,
        [date, Date::from_ymd_opt(2027, 1, 11).unwrap()],
    )
    .unwrap();
    p.settings.weekdays = 5;
    p.settings.max_per_day = 1;
    p.settings.auto_first = 3;
    p.settings.auto_last = 3;
    let mut manual = Editor::empty(1, 1, 1, 1);
    manual.weeks = Weeks::First;
    manual.locked = true;
    let lesson = manual.lesson(&p);
    p.lessons.push(lesson.clone());
    let plan = run(&p, date);
    assert_eq!(plan.counts, [0, 1]);
    assert_eq!(plan.added[0].slot, 3);
    assert_eq!(plan.added[0].place, Place::Room(2));
    assert_eq!(p.lessons, vec![lesson]);
    p.lessons.extend(plan.added);
    assert!(run(&p, date).added.is_empty());
    let limits = Limits {
        term: p
            .assignments
            .iter()
            .find(|a| a.active(date))
            .unwrap()
            .term(),
        week: 1,
        days: 5,
        daily: 1,
        first: 1,
        last: 5,
        teacher_priority: true,
        saturday_in_person: false,
    };
    for cancelled in [false, true] {
        let deadline = Instant::now() + Duration::from_secs(if cancelled { 90 } else { 0 });
        assert!(search::generate(
            &p.catalogs,
            &p.lessons,
            &p.assignments,
            &limits,
            deadline,
            &AtomicBool::new(cancelled)
        )
        .is_err());
    }
}
