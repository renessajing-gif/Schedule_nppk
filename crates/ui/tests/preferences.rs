use schedule_ui::{
    preferences::ProjectSettings,
    state::{Editor, Project},
};
#[test]
fn reversed_period_and_invalid_range_are_rejected() {
    let mut s = ProjectSettings::default();
    s.start = s.end.succ_opt().unwrap();
    assert!(s.validate().is_err());
    let s = ProjectSettings {
        auto_first: 5,
        auto_last: 2,
        ..Default::default()
    };
    assert!(s.validate().is_err());
}
#[test]
fn legacy_projects_get_defaults_and_new_settings_roundtrip() {
    let p = Project::demo();
    let mut old = serde_json::to_value(&p).unwrap();
    old.as_object_mut().unwrap().remove("settings");
    let migrated = Project::decode(&serde_json::to_vec(&old).unwrap()).unwrap();
    assert_eq!(migrated.settings.max_per_day, 4);
    let mut p = migrated;
    p.settings.max_per_day = 4;
    p.settings.auto_last = 4;
    p.settings.teacher_room_priority = false;
    let decoded = Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert_eq!(p.settings, decoded.settings);
}
#[test]
fn daily_limit_and_week_length_block_invalid_lessons() {
    let mut p = Project::demo();
    p.settings.max_per_day = 2;
    let lesson = Editor::empty(1, 2, 3, 1).lesson(&p);
    assert!(p.apply(lesson, false).is_err());
    p.settings.weekdays = 5;
    let lesson = Editor::empty(1, 6, 1, 1).lesson(&p);
    assert!(p.apply(lesson, false).is_err());
    assert_eq!(p.lessons.len(), 8);
}

#[test]
fn four_distinct_slots_exclude_special_hours_and_legacy_files_remain_readable() {
    use schedule_domain::{schedule::*, validation::Code};
    let mut p = Project::demo();
    p.lessons.clear();
    for day in [1, 4] {
        for slot in 1..=4 {
            p.apply(Editor::empty(1, day, slot, 1).lesson(&p), false)
                .unwrap();
        }
    }
    p.special.monday.insert(
        1,
        SpecialHour {
            teacher: Some(1),
            room: Some(1),
        },
    );
    p.special.thursday = p.special.monday.clone();
    p.lessons[0].attendees[0].subgroup = Subgroup::One;
    let mut parallel = Editor::empty(1, 1, 1, 1);
    parallel.subgroup = Subgroup::Two;
    parallel.place = Place::Room(2);
    parallel.teacher = 2;
    p.apply(parallel.lesson(&p), false).unwrap();
    assert!(p.issues().is_empty());
    let extra = Editor::empty(1, 4, 5, 1).lesson(&p);
    assert!(p
        .apply(extra.clone(), true)
        .unwrap_err()
        .iter()
        .any(|e| e.code == Code::DailyLimit));
    p.lessons.push(extra);
    p.settings.max_per_day = 6;
    let restored = Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert_eq!(restored.settings.max_per_day, 4);
    assert_eq!(restored.lessons, p.lessons);
    assert!(restored.issues().iter().any(|e| e.code == Code::DailyLimit));
}
