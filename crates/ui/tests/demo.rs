use schedule_domain::schedule::*;
use schedule_ui::state::{Editor, Project};
#[test]
fn first_launch_creates_local_store_without_replacing_existing_data() {
    let dir = std::env::temp_dir().join(format!("schedule-first-run-{}", std::process::id()));
    let path = dir.join("project.json");
    let mut p = Project::open_or_create(&path).unwrap();
    assert!(path.is_file());
    p.institution = "Тест".into();
    p.save(&path).unwrap();
    assert_eq!(Project::open_or_create(&path).unwrap().institution, "Тест");
    std::fs::write(&path, b"broken").unwrap();
    assert!(Project::open_or_create(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"broken");
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn initial_demo_is_valid_and_matches_visible_counts() {
    let p = Project::demo();
    assert!(p.issues().is_empty());
    assert_eq!(p.count(1, 1, None), 8);
    assert_eq!(p.count(1, 2, None), 8);
    assert_eq!(p.count(2, 1, None), 0);
}
#[test]
fn adding_and_editing_keeps_correct_identity_and_counts() {
    let mut p = Project::demo();
    let e = Editor::empty(1, 3, 1, 1);
    let lesson = e.lesson(&p);
    let id = lesson.id;
    p.apply(lesson, false).unwrap();
    assert_eq!(p.count(1, 1, None), 9);
    let mut e = Editor::from_lesson(p.lessons.iter().find(|l| l.id == id).unwrap(), 1);
    e.weeks = Weeks::First;
    p.apply(e.lesson(&p), false).unwrap();
    assert_eq!(p.count(1, 2, None), 8);
    assert_eq!(p.lessons.len(), 9);
}
#[test]
fn cross_group_conflict_does_not_mutate_project() {
    let mut p = Project::demo();
    let lesson = Editor::empty(2, 1, 1, 1).lesson(&p);
    assert!(p.apply(lesson, false).is_err());
    assert_eq!(p.lessons.len(), 8);
}
#[test]
fn saturday_uses_remote_and_forbids_physical_education() {
    let mut p = Project::demo();
    let e = Editor::empty(1, 6, 1, 6);
    assert!(matches!(e.place, Place::Remote(_)));
    assert!(p.apply(e.lesson(&p), false).is_err());
}
#[test]
fn save_load_and_overwrite_round_trip() {
    let dir = std::env::temp_dir().join(format!("schedule-ui-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("project.json");
    let mut p = Project::demo();
    p.save(&path).unwrap();
    p.institution = "Колледж".into();
    p.save(&path).unwrap();
    let loaded = Project::load(&path).unwrap();
    assert_eq!(loaded.institution, "Колледж");
    assert_eq!(loaded.lessons, p.lessons);
    std::fs::write(&path, b"not json").unwrap();
    assert!(Project::load(&path).is_err());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
#[test]
fn approved_rooms_have_exact_membership_and_buildings() {
    let p = Project::demo();
    assert_eq!(p.catalogs.rooms.len(), 32);
    assert_eq!(
        p.catalogs
            .rooms
            .values()
            .filter(|r| r.building == "Основной корпус")
            .count(),
        22
    );
    assert_eq!(
        p.catalogs
            .rooms
            .values()
            .filter(|r| r.building == "Мастерские")
            .count(),
        10
    );
    assert!(p.catalogs.rooms.values().any(|r| r.number == "С/З"));
    assert!(p.catalogs.rooms.values().any(|r| r.number == "3м"));
    for room in p.catalogs.rooms.values() {
        assert_eq!(
            room.building,
            if room.number.ends_with('м') {
                "Мастерские"
            } else {
                "Основной корпус"
            }
        );
    }
}
#[test]
fn room_migration_preserves_lesson_references() {
    let mut p = Project::demo();
    p.catalogs.rooms.retain(|id, _| *id <= 6);
    p.catalogs.rooms.get_mut(&5).unwrap().building = "Второй корпус".into();
    p.catalogs.rooms.get_mut(&6).unwrap().number = "Спортзал".into();
    let lessons = p.lessons.clone();
    schedule_ui::state::add_institution_rooms(&mut p.catalogs);
    assert_eq!(p.lessons, lessons);
    assert_eq!(p.catalogs.rooms[&6].number, "С/З");
    assert_eq!(p.catalogs.rooms[&5].building, "Мастерские");
    assert_eq!(p.catalogs.rooms.len(), 32);
    assert!(p.issues().is_empty());
}
#[test]
fn invalid_pdf_request_is_rejected_before_font_access() {
    let p = Project::demo();
    let request = schedule_documents::pdf::DailyRequest {
        day: 7,
        week: 1,
        date_label: "".into(),
        groups: vec![1],
    };
    assert!(schedule_documents::pdf::daily_bytes(
        &p.catalogs,
        &p.lessons,
        &request,
        std::path::Path::new("missing.ttf")
    )
    .unwrap_err()
    .contains("Выберите"));
}

#[test]
fn legacy_catalogs_load_without_new_department_fields() {
    let p = Project::demo();
    let mut json = serde_json::to_value(p).unwrap();
    json["catalogs"]
        .as_object_mut()
        .unwrap()
        .remove("departments");
    json["catalogs"]
        .as_object_mut()
        .unwrap()
        .remove("teacher_details");
    json["version"] = serde_json::json!(1);
    let restored = Project::decode(&serde_json::to_vec(&json).unwrap()).unwrap();
    assert_eq!(restored.version, 3);
    assert!(restored.catalogs.departments.is_empty());
    assert_eq!(restored.catalogs.teachers.len(), 5);
}

#[test]
fn empty_project_seeds_only_approved_catalogs() {
    let p = Project::empty();
    assert!(p.issues().is_empty());
    let loaded = Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert_eq!(loaded.catalogs.teachers.len(), 2);
    assert!(loaded.catalogs.groups.is_empty());
    assert!(loaded.catalogs.disciplines.is_empty());
    assert_eq!(loaded.catalogs.rooms.len(), 32);
    for (number, name) in [("111", "Виниченко Е.П."), ("301", "Балдина И.П.")] {
        let (&id, _) = loaded
            .catalogs
            .rooms
            .iter()
            .find(|(_, r)| r.number == number)
            .unwrap();
        assert_eq!(loaded.room_claims(id), format!("1: {name}"));
    }
    assert!(loaded.lessons.is_empty());
    assert!(loaded.targets.is_empty());
}
