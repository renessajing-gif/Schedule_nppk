use chrono::NaiveDate;
use schedule_application::workload::{merge, teachers};
use schedule_domain::workload::LoadBook;
use schedule_ui::state::Project;

fn starts() -> [NaiveDate; 2] {
    [
        NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
        NaiveDate::from_ymd_opt(2027, 1, 11).unwrap(),
    ]
}
fn import(p: &mut Project, book: &LoadBook) {
    let links = teachers(&p.catalogs, book);
    merge(&mut p.catalogs, &mut p.assignments, book, &links, starts()).unwrap();
}

#[test]
#[ignore = "Проверка на предоставленной книге (не входит в репозиторий)"]
fn college_excel() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../нагрузка_общеобразовательный цикл 2026-2027.xlsx");
    let book = schedule_documents::workload_excel::read(&path).unwrap();
    assert_eq!(book.year, 2026);
    assert!(book.skipped.is_empty());
    assert_eq!(book.rows.len(), 451);
    let mut p = Project::empty();
    import(&mut p, &book);
    let c = &p.catalogs;
    println!(
        "groups {} disciplines {} teachers {} rooms {}",
        c.groups.len(),
        c.disciplines.len(),
        c.teachers.len(),
        c.rooms.len()
    );
    use schedule_application::reporting::{workload, Breakdown};
    for (kind, first, second) in [
        (Breakdown::Teachers, 6880, 10534),
        (Breakdown::Groups, 6880, 10534),
        (Breakdown::Rooms, 6880, 10488),
    ] {
        for (period, expected) in [
            (Some((2026, 1)), first),
            (Some((2026, 2)), second),
            (None, first + second),
        ] {
            let rows = workload(c, &p.assignments, kind, period, 6);
            assert_eq!(rows.iter().map(|r| r.hours).sum::<u64>(), expected);
        }
    }
    assert_eq!(c.groups.len(), 13);
    assert_eq!(c.disciplines.len(), 21);
    assert_eq!(p.assignments.iter().filter(|a| a.from_vacancy).count(), 48);
    assert_eq!(
        p.assignments
            .iter()
            .filter(|a| !a.from_vacancy)
            .map(|a| a.hours)
            .sum::<u32>(),
        17414
    );
    assert!(p.issues().is_empty());
    let row = p
        .assignments
        .iter()
        .find(|a| {
            c.groups[&a.group].code == "100/1"
                && c.disciplines[&a.discipline].name == "Информатика"
                && a.semester == 1
        })
        .unwrap();
    assert_eq!((row.weeks, row.hours), (16, 64));
    assert_eq!(c.teachers[&row.teacher.unwrap()], "Петрова В.П.");
    assert_eq!(
        row.rooms
            .iter()
            .map(|(n, id)| (*n, c.rooms[id].number.as_str()))
            .collect::<Vec<_>>(),
        [(2, "6"), (3, "107"), (3, "306")]
    );
    let gym = *c.rooms.iter().find(|(_, r)| r.number == "С/З").unwrap().0;
    for (name, weekly) in [("ФИЗИЧЕСКАЯ КУЛЬТУРА", 2), ("ФК УЧЕБНЫЙ МОДУЛЬ", 1)]
    {
        let rows: Vec<_> = p
            .assignments
            .iter()
            .filter(|a| c.disciplines[&a.discipline].name == name)
            .collect();
        assert_eq!(rows.len(), 24);
        for a in rows {
            assert_eq!(a.hours, u32::from(a.weeks) * weekly);
            assert_eq!(a.ranked_rooms(c), vec![(1, gym)]);
        }
    }
    let bytes = serde_json::to_vec(&p).unwrap();
    let mut reloaded = Project::decode(&bytes).unwrap();
    import(&mut reloaded, &book);
    assert_eq!(serde_json::to_vec(&reloaded).unwrap(), bytes);
}

fn sample() -> LoadBook {
    let row = |code: &str, teacher: &str, rank| schedule_domain::workload::LoadInput {
        group: code.into(),
        subgroup: schedule_domain::schedule::Subgroup::Whole,
        teacher: teacher.into(),
        discipline: "Математика".into(),
        semester: 1,
        weeks: 16,
        hours: 48,
        rooms: vec![(rank, "207".into()), (3, "107".into())],
    };
    LoadBook {
        year: 2026,
        rows: vec![
            row("100/1", "Петрова А. С.", 2),
            row("100/2", "Иванов И.И.", 1),
        ],
        skipped: vec![],
    }
}
#[test]
fn links_full_names_and_rejects_ambiguous_initials() {
    use schedule_application::workload::TeacherLink;
    use schedule_domain::catalogs::TeacherDetails;
    let mut p = Project::demo();
    let book = sample();
    p.catalogs.teacher_details.insert(
        2,
        TeacherDetails {
            full_name: "Петрова Анна Сергеевна".into(),
            department: 1,
            position: String::new(),
            note: String::new(),
        },
    );
    assert_eq!(
        teachers(&p.catalogs, &book)["Петрова А. С."],
        TeacherLink::Existing(2)
    );
    p.catalogs.teachers.insert(9, "Петрова А.С.".into());
    assert_eq!(
        teachers(&p.catalogs, &book)["Петрова А. С."],
        TeacherLink::Ambiguous
    );
}
#[test]
fn repeated_books_recognize_short_names_full_names_and_room_aliases() {
    use schedule_application::workload::TeacherLink;
    let mut p = Project::empty();
    let mut book = sample();
    book.rows[0].teacher = "Семёнова".into();
    book.rows[1].teacher = "СЕМЕНОВА Е. П.".into();
    book.rows[0].rooms = vec![
        (1, " 3 M ".into()),
        (2, "спорт.зал".into()),
        (2, "к / з".into()),
    ];
    import(&mut p, &book);
    let id = p.assignments[0].teacher.unwrap();
    assert_eq!(p.assignments[1].teacher, Some(id));
    assert_eq!(p.catalogs.teachers.len(), 3);
    assert_eq!(p.catalogs.rooms.len(), 32);
    book.rows[0].teacher = "  Семенова Елена Петровна ".into();
    book.rows[1].teacher = "Е.П. Семёнова".into();
    book.rows[0].group = "100 / 1".into();
    book.rows[0].discipline = " МАТЕМАТИКА. ".into();
    import(&mut p, &book);
    assert_eq!(
        (
            p.catalogs.teachers.len(),
            p.catalogs.groups.len(),
            p.catalogs.disciplines.len(),
            p.assignments.len()
        ),
        (3, 2, 1, 2)
    );
    assert!(p.assignments.iter().all(|a| a.teacher == Some(id)));
    assert_eq!(
        schedule_application::workload::teacher_matches(&p.catalogs, "СемёноваЕ.П."),
        vec![id]
    );
    book.rows[0].teacher = "Семенова А.Н.".into();
    assert_eq!(
        teachers(&p.catalogs, &book)["Семенова А.Н."],
        TeacherLink::Ambiguous
    );
    let mut p = Project::empty();
    p.catalogs.teachers.insert(15, "Семенова".into());
    book.rows[0].teacher = "Семёнова Е.П.".into();
    import(&mut p, &book);
    assert!(p.assignments.iter().all(|a| a.teacher == Some(15)));
}

#[test]
fn assigned_vacancy_is_counted_only_after_assignment_and_survives_import() {
    use schedule_application::reporting::{workload, Breakdown};
    let mut p = Project::empty();
    let mut b = sample();
    b.rows[1].group = b.rows[0].group.clone();
    b.rows[1].teacher.clear();
    b.rows[1].hours = 18;
    import(&mut p, &b);
    let report =
        |p: &Project, kind| workload(&p.catalogs, &p.assignments, kind, Some((2026, 1)), 6);
    assert_eq!(report(&p, Breakdown::Groups)[0].hours, 48);
    let id = *p
        .catalogs
        .teachers
        .iter()
        .find(|(_, n)| n.starts_with("Виниченко"))
        .unwrap()
        .0;
    p.assignments
        .iter_mut()
        .find(|a| a.teacher.is_none())
        .unwrap()
        .teacher = Some(id);
    import(&mut p, &b);
    let a = p.assignments.iter().find(|a| a.from_vacancy).unwrap();
    assert_eq!(a.teacher, Some(id));
    assert_eq!(report(&p, Breakdown::Groups)[0].hours, 66);
    assert_eq!(
        report(&p, Breakdown::Teachers)
            .iter()
            .find(|r| r.entity == Some((id, 0)))
            .unwrap()
            .hours,
        18
    );
    assert_eq!(
        a.ranked_rooms(&p.catalogs)[0],
        (1, p.catalogs.preferred_rooms[&id])
    );
}

#[test]
fn ranked_rooms_and_locks() {
    use schedule_domain::schedule::Place;
    use schedule_ui::state::Editor;
    let mut p = Project::demo();
    p.lessons.clear();
    import(&mut p, &sample());
    assert_eq!(
        (
            p.catalogs.groups.len(),
            p.catalogs.disciplines.len(),
            p.catalogs.teachers.len(),
            p.catalogs.rooms.len()
        ),
        (3, 6, 5, 32)
    );
    assert_eq!(p.room_claims(2), "1: Иванов И.И.  ·  2: Петрова А.С.");
    let day = starts()[0];
    assert_eq!(p.week_target(1, 1, day, 1), 2);
    assert_eq!(p.week_target(1, 1, day, 2), 1);
    let mut low = Editor::empty(1, 2, 1, 1);
    p.fill_assignment(&mut low, day);
    assert_eq!((low.teacher, low.place), (2, Place::Room(2)));
    p.apply(low.lesson(&p), false).unwrap();
    let mut high = Editor::empty(2, 2, 1, 1);
    p.fill_assignment(&mut high, day);
    assert_eq!((high.teacher, high.place), (1, Place::Room(2)));
    let moved = p.priority_move(&high.lesson(&p), day).unwrap();
    assert_eq!(moved.place, Place::Room(4));
    assert_eq!(p.lessons[0].place, Place::Room(2));
    p.lessons[0].locked = true;
    assert!(p.priority_move(&high.lesson(&p), day).is_none());
    p.fill_assignment(&mut high, day);
    assert_eq!(high.place, Place::Room(4));
    p.lessons.clear();
    high.place = Place::Room(2);
    p.apply(high.lesson(&p), false).unwrap();
    p.fill_assignment(&mut low, day);
    assert_eq!(low.place, Place::Room(4));
}
#[test]
fn workload_renders_in_catalogs_on_narrow_and_wide_screens() {
    use eframe::{egui, App as _};
    use schedule_ui::shell::{App, Tab};
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.project = Project::empty();
    app.modal = None;
    import(&mut app.project, &sample());
    app.tab = Tab::Catalogs;
    for (width, height) in [(720., 520.), (1400., 900.)] {
        for kind in [4, 5] {
            app.catalog_kind = kind;
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, height),
                    )),
                    ..Default::default()
                };
                let output = ctx.run(input, |ctx| {
                    app.update(ctx, &mut eframe::Frame::_new_kittest())
                });
                let texts: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|s| match &s.shape {
                        egui::Shape::Text(t) => Some(t.galley.text()),
                        _ => None,
                    })
                    .collect();
                assert!(texts.contains(&if kind == 4 {
                    "Группа 100/1"
                } else {
                    "Импорт Excel"
                }));
                if kind == 5 {
                    assert!(texts.contains(&"Математика"));
                }
            }
        }
    }
}
