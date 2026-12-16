use schedule_application::staff_import::*;
use schedule_domain::catalogs::*;
fn document() -> StaffDocument {
    StaffDocument {
        departments: vec!["Кафедра технологий".into()],
        staff: vec![
            StaffRecord {
                department: "Кафедра технологий".into(),
                name: "Иванов Иван Иванович".into(),
                position: "преподаватель, руководитель кафедры".into(),
                leader: true,
                warnings: vec![],
            },
            StaffRecord {
                department: "Кафедра технологий".into(),
                name: "Петрова Анна Ивановна".into(),
                position: "секретарь".into(),
                leader: false,
                warnings: vec![],
            },
        ],
    }
}
#[test]
fn two_catalogs_are_linked_and_repeat_import_is_idempotent() {
    let c = Catalogs::default();
    let d = document();
    let rows = review(&c, &d);
    assert!(rows[0].selected);
    assert!(!rows[1].selected);
    let once = apply(&c, &d.departments, &rows).unwrap();
    assert!(c.teachers.is_empty());
    assert_eq!(once.departments[&1].head, Some(1));
    assert_eq!(once.teacher_details[&1].department, 1);
    let again = apply(&once, &d.departments, &review(&once, &d)).unwrap();
    assert_eq!(again.teachers, once.teachers);
    assert_eq!(again.departments.len(), 1);
}
#[test]
fn matching_initials_requires_explicit_choice() {
    let mut c = Catalogs::default();
    c.teachers.insert(42, "Иванов И.И.".into());
    let d = document();
    let mut rows = review(&c, &d);
    assert!(!rows[0].selected);
    assert_eq!(rows[0].target, None);
    rows[0].selected = true;
    assert!(apply(&c, &d.departments, &rows).is_err());
    rows[0].target = Some(42);
    let result = apply(&c, &d.departments, &rows).unwrap();
    assert_eq!(result.teachers.len(), 1);
    assert_eq!(result.departments[&1].head, Some(42));
}
#[test]
fn invalid_batch_keeps_original_unchanged() {
    let c = Catalogs::default();
    let d = document();
    let mut rows = review(&c, &d);
    rows.push(rows[0].clone());
    assert!(apply(&c, &d.departments, &rows).is_err());
    assert!(c.teachers.is_empty());
    assert!(c.departments.is_empty());
}
#[test]
fn removed_leader_role_clears_department_head() {
    let c = Catalogs::default();
    let mut d = document();
    let once = apply(&c, &d.departments, &review(&c, &d)).unwrap();
    d.staff[0].leader = false;
    d.staff[0].position = "преподаватель".into();
    let changed = apply(&once, &d.departments, &review(&once, &d)).unwrap();
    assert_eq!(changed.departments[&1].head, None);
    assert_eq!(changed.teachers.len(), 1);
}

#[test]
fn excel_import_resolves_full_names_from_docx_without_duplicates() {
    use schedule_application::import::*;
    let d = document();
    let c = apply(
        &Catalogs::default(),
        &d.departments,
        &review(&Catalogs::default(), &d),
    )
    .unwrap();
    let data = Dataset {
        catalogs: c,
        ..Default::default()
    };
    let headers = vec!["name".to_string()];
    let r = preview(
        &data,
        Kind::Teachers,
        &headers,
        &[(2, vec!["Иванов Иван Иванович".into()])],
        &suggest_mapping(Kind::Teachers, &headers),
    );
    assert!(r.confirm().is_err());
    let headers: Vec<_> = ["number", "building", "kind", "manager"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let r = preview(
        &data,
        Kind::Rooms,
        &headers,
        &[(
            2,
            vec![
                "101".into(),
                "Основной".into(),
                "обычная".into(),
                "Иванов Иван Иванович".into(),
            ],
        )],
        &suggest_mapping(Kind::Rooms, &headers),
    );
    let result = r.confirm().unwrap();
    assert_eq!(result.catalogs.rooms[&1].manager, Some(1));
}
