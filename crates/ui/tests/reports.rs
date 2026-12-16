use chrono::NaiveDate;
use eframe::{
    egui::{self, Event, Pos2},
    App as _,
};
use schedule_application::reporting::{workload, Breakdown};
use schedule_domain::{schedule::Subgroup, workload::Assignment};
use schedule_ui::{
    shell::{App, Tab},
    state::Project,
};

fn sample() -> Project {
    let mut p = Project::demo();
    let date = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
    let a = Assignment {
        year: 2026,
        semester: 1,
        start: date,
        end: date,
        group: 1,
        discipline: 1,
        teacher: Some(1),
        from_vacancy: false,
        hours: 32,
        weeks: 16,
        rooms: vec![(1, 2), (2, 3)],
        subgroup: Subgroup::Whole,
        combined: false,
        practice: false,
        current_week_only: false,
        lesson_type: "Лекция".into(),
    };
    p.assignments = vec![
        a.clone(),
        Assignment {
            discipline: 2,
            subgroup: Subgroup::One,
            hours: 16,
            ..a.clone()
        },
        Assignment {
            teacher: None,
            rooms: vec![],
            subgroup: Subgroup::Two,
            hours: 8,
            ..a.clone()
        },
        Assignment {
            semester: 2,
            weeks: 23,
            hours: 46,
            ..a
        },
    ];
    p
}
#[test]
fn correct_totals_by_period_subgroup_and_primary_room() {
    let p = sample();
    let report = |kind, term| workload(&p.catalogs, &p.assignments, kind, term, 6);
    let first = Some((2026, 1));
    let teachers = report(Breakdown::Teachers, first);
    assert_eq!(teachers.len(), 1);
    let t = &teachers[0];
    assert_eq!((t.count, t.hours, t.weekly, t.daily), (1, 48, 3., 0.5));
    let groups = report(Breakdown::Groups, first);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].name, "100/1 (подгруппа 1)");
    assert_eq!((groups[0].count, groups[0].hours), (2, 48));
    assert_eq!((groups[1].count, groups[1].hours), (1, 32));
    let rooms = report(Breakdown::Rooms, None);
    assert_eq!(rooms.len(), 1);
    assert!(rooms[0].name.starts_with("207"));
    assert_eq!(
        (rooms[0].count, rooms[0].hours, rooms[0].weekly),
        (1, 94, 94. / 39.)
    );
    assert_eq!(
        workload(&p.catalogs, &p.assignments, Breakdown::Teachers, first, 5)[0].daily,
        0.6
    );
    assert!(report(Breakdown::Rooms, Some((2025, 1))).is_empty());
}

#[test]
fn parallel_subgroups_count_as_one_group_pair() {
    let mut p = sample();
    p.lessons.clear();
    let lesson = |subgroup, id, room| schedule_domain::schedule::Lesson {
        id,
        discipline: 1,
        attendees: vec![schedule_domain::schedule::Attendance { group: 1, subgroup }],
        teachers: vec![1],
        day: 1,
        slot: 1,
        weeks: schedule_domain::schedule::Weeks::Both,
        place: schedule_domain::schedule::Place::Room(room),
        required_room_kind: None,
        locked: false,
        saturday_room_override: false,
    };
    p.lessons
        .extend([lesson(Subgroup::One, 100, 2), lesson(Subgroup::Two, 101, 3)]);
    let rows = schedule_application::reporting::workload(
        &p.catalogs,
        &p.assignments,
        Breakdown::Groups,
        None,
        6,
    );
    let row = rows.iter().find(|r| r.name.contains("100/1")).unwrap();
    let weekly = schedule_application::reporting::scheduled_group_weekly(&p.lessons, 1, 0).unwrap();
    assert_eq!(weekly, 2.0);
    assert!(row.hours > 36);
}

fn frame(
    app: &mut App,
    ctx: &egui::Context,
    width: f32,
    events: Vec<Event>,
) -> Vec<(String, Pos2)> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(width, 800.),
        )),
        events,
        ..Default::default()
    };
    let output = ctx.run(input, |c| app.update(c, &mut eframe::Frame::_new_kittest()));
    output
        .shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            egui::Shape::Text(t) => {
                Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5))
            }
            _ => None,
        })
        .collect()
}
fn setup(ctx: &egui::Context) -> App {
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.project = sample();
    app.modal = None;
    app.save_blocked = false;
    app
}
fn click_text(app: &mut App, ctx: &egui::Context, label: &str) {
    frame(app, ctx, 1400., vec![]);
    let items = frame(app, ctx, 1400., vec![]);
    let pos = items
        .iter()
        .rev()
        .find(|(s, _)| s == label)
        .unwrap_or_else(|| panic!("Нет элемента {label}: {items:?}"))
        .1;
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            1400.,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
}

#[test]
fn vacancy_button_assigns_hours_and_returns_to_regular_load() {
    let ctx = egui::Context::default();
    let mut app = setup(&ctx);
    let path = std::env::temp_dir().join(format!("schedule-vacancy-{}.json", std::process::id()));
    app.path = path.clone();
    app.project.assignments[2].from_vacancy = true;
    app.tab = Tab::Catalogs;
    app.catalog_kind = 5;
    frame(&mut app, &ctx, 1400., vec![]);
    let items = frame(&mut app, &ctx, 1400., vec![]);
    assert!(!items.iter().any(|(s, _)| s == "Вакансия"));
    assert!(items.iter().any(|(s, _)| s.starts_with("Назначений: 3")));
    for label in [
        "Показать вакансии",
        "Вакансия",
        "Вакансия",
        "Балдина И.П.",
        "Назначить",
    ] {
        click_text(&mut app, &ctx, label);
    }
    let saved = Project::load(&path).unwrap();
    let row = &saved.assignments[2];
    assert_eq!(
        saved.catalogs.teachers[&row.teacher.unwrap()],
        "Балдина И.П."
    );
    assert_eq!(row.hours, 8);
    click_text(&mut app, &ctx, "К общей нагрузке");
    let items = frame(&mut app, &ctx, 1400., vec![]);
    assert!(items.iter().any(|(s, _)| s.starts_with("Назначений: 4")));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn explicit_weekly_exception_and_saturday_format_only_apply_after_confirmation() {
    let ctx = egui::Context::default();
    let mut app = setup(&ctx);
    let path = std::env::temp_dir().join(format!("schedule-saturday-{}.json", std::process::id()));
    app.path = path.clone();
    app.project.active_term = Some((2026, 1));
    app.project.lessons.clear();
    app.project.assignments.truncate(1);
    app.project.assignments[0].hours = 38 * 16;
    app.project.assignments[0].rooms = vec![(1, 6)]; // С/З как ошибочный приоритет математики
    app.start_auto();
    click_text(&mut app, &ctx, "Очно в аудиториях");
    click_text(
        &mut app,
        &ctx,
        "Разрешить этим группам до 19 пар в неделю в этом семестре",
    );
    click_text(&mut app, &ctx, "Рассчитать");
    for _ in 0..100 {
        if frame(&mut app, &ctx, 1400., vec![])
            .iter()
            .any(|(s, _)| s == "Применить")
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(app.project.weekly_limit(1), 18);
    assert!(!app.project.term_options.saturday_in_person);
    click_text(&mut app, &ctx, "Применить");
    let saved = Project::load(&path).unwrap();
    assert_eq!(saved.weekly_limit(1), 19);
    assert_eq!(saved.weekly_limit(2), 18);
    assert!(saved.term_options.saturday_in_person);
    assert_eq!(saved.lessons.len(), 38);
    assert!(saved
        .lessons
        .iter()
        .all(|l| matches!(l.place,schedule_domain::schedule::Place::Room(id) if id!=6)));
    assert_eq!(saved.count(1, 1, None), 19);
    assert_eq!(saved.count(1, 2, None), 19);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn semester_selection_runs_only_the_other_term_and_preserves_original_grid() {
    let ctx = egui::Context::default();
    let mut app = setup(&ctx);
    let path = std::env::temp_dir().join(format!("schedule-terms-{}.json", std::process::id()));
    app.path = path.clone();
    app.project.active_term = Some((2026, 1));
    app.project.assignments[3].start = NaiveDate::from_ymd_opt(2027, 1, 11).unwrap();
    app.project.assignments[3].end = NaiveDate::from_ymd_opt(2027, 6, 20).unwrap();
    app.project.assignments[3].discipline = 3;
    app.project.settings.weekdays = 5;
    let original = app.project.lessons.clone();
    app.start_auto();
    for label in [
        "I семестр · 2026–2027",
        "II семестр · 2026–2027",
        "Рассчитать",
    ] {
        click_text(&mut app, &ctx, label);
    }
    for _ in 0..100 {
        if frame(&mut app, &ctx, 1400., vec![])
            .iter()
            .any(|(s, _)| s == "Применить")
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    click_text(&mut app, &ctx, "Применить");
    let saved = Project::load(&path).unwrap();
    assert_eq!(saved.active_term, Some((2026, 2)));
    assert_eq!(saved.lessons_for((2026, 1)), original);
    assert_eq!(saved.lessons.len(), 2);
    assert!(saved.lessons.iter().all(|l| l.discipline == 3));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn three_tables_and_checks_with_export_at_right() {
    let ctx = egui::Context::default();
    let mut app = setup(&ctx);
    app.tab = Tab::Reports;
    for width in [720., 960., 1600.] {
        for (tab, header) in [(0, "Преподаватель"), (1, "Группа"), (2, "Аудитория")]
        {
            app.reports.tab = tab;
            frame(&mut app, &ctx, width, vec![]);
            let items = frame(&mut app, &ctx, width, vec![]);
            assert!(items.iter().any(|(s, _)| s == header));
            assert!(!items.iter().any(|(s, _)| s == "Проверки и отчёты"));
            let export = items.iter().find(|(s, _)| s == "Экспорт").unwrap().1;
            assert!(
                export.x > width - 110. && export.x < width - 30.,
                "{export:?} / {width}"
            );
        }
    }
    app.reports.tab = 3;
    assert!(frame(&mut app, &ctx, 1400., vec![])
        .iter()
        .any(|(s, _)| s == "Лимит"));
}
#[test]
fn teacher_export_opens_weekly_dialog_for_selected_row() {
    let ctx = egui::Context::default();
    let mut app = setup(&ctx);
    app.tab = Tab::Reports;
    frame(&mut app, &ctx, 1400., vec![]);
    for label in ["Иванов И.И.", "Экспорт"] {
        let items = frame(&mut app, &ctx, 1400., vec![]);
        let pos = items.iter().find(|(s, _)| s == label).unwrap().1;
        for pressed in [true, false] {
            frame(
                &mut app,
                &ctx,
                1400.,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
    }
    assert!(app.print_open && app.print_week);
    assert_eq!(app.print_teacher, Some(1));
    let items = frame(&mut app, &ctx, 1400., vec![]);
    assert!(items.iter().any(|(s, _)| s == "Преподаватель · неделя"));
}

#[test]
fn save_click_shows_notice_only_for_success() {
    let ctx = egui::Context::default();
    let mut app = setup(&ctx);
    app.tab = Tab::Settings;
    app.settings_tab = 1;
    let path = std::env::temp_dir().join(format!("schedule-settings-{}.json", std::process::id()));
    app.path = path.clone();
    for blocked in [false, true] {
        app.save_blocked = blocked;
        frame(&mut app, &ctx, 1400., vec![]);
        let items = frame(&mut app, &ctx, 1400., vec![]);
        assert!(!items.iter().any(|(s, _)| s.contains("нулевую пару")));
        let pos = items.iter().find(|(s, _)| s == "Сохранить").unwrap().1;
        for pressed in [true, false] {
            frame(
                &mut app,
                &ctx,
                1400.,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        let items = frame(&mut app, &ctx, 1400., vec![]);
        assert_eq!(
            items
                .iter()
                .any(|(s, _)| s.contains("Настройки успешно сохранены")),
            !blocked
        );
        assert_eq!(app.modal.is_some(), blocked);
    }
    assert!(Project::load(&path).is_ok());
    std::fs::remove_file(path).unwrap();
}
