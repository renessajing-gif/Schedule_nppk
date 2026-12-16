use schedule_application::import::*;
fn load(d: &Dataset, k: Kind, headers: &[&str], rows: Vec<Vec<&str>>) -> Preview {
    let h: Vec<_> = headers.iter().map(|s| s.to_string()).collect();
    let r: Vec<_> = rows
        .into_iter()
        .enumerate()
        .map(|(i, row)| (i + 2, row.into_iter().map(str::to_string).collect()))
        .collect();
    preview(d, k, &h, &r, &suggest_mapping(k, &h))
}
#[test]
fn bad_rows_never_mutate_source_or_allow_commit() {
    let source = Dataset::default();
    let result = load(
        &source,
        Kind::Teachers,
        &["name"],
        vec![vec!["Иванов"], vec![" иванов "]],
    );
    assert_eq!(result.errors[0].row, 3);
    assert!(result.confirm().is_err());
    assert!(source.catalogs.teachers.is_empty());
}
#[test]
fn explicit_mapping_supports_arbitrary_russian_headers() {
    let headers = vec!["ФИО преподавателя".into()];
    let map = Mapping::from([("name".into(), 0)]);
    let result = preview(
        &Dataset::default(),
        Kind::Teachers,
        &headers,
        &[(7, vec!["Иванов И.И.".into()])],
        &map,
    );
    assert!(result.errors.is_empty());
    assert_eq!(result.confirm().unwrap().catalogs.teachers.len(), 1);
}
#[test]
fn duplicate_and_missing_headers_do_not_guess() {
    assert!(suggest_mapping(Kind::Teachers, &["name".into(), "name".into()]).is_empty());
    assert!(!load(&Dataset::default(), Kind::Teachers, &["foo"], vec![])
        .errors
        .is_empty());
}
#[test]
fn excel_error_is_rejected() {
    assert!(!load(
        &Dataset::default(),
        Kind::Teachers,
        &["name"],
        vec![vec!["#EXCEL_ERROR:формула"]]
    )
    .errors
    .is_empty());
}
#[test]
fn plan_links_to_group_track_and_supplies_semester_hours() {
    let d = load(
        &Dataset::default(),
        Kind::Teachers,
        &["name"],
        vec![vec!["Иванов"]],
    )
    .confirm()
    .unwrap();
    let d = load(
        &d,
        Kind::Specialties,
        &["name", "bases", "forms"],
        vec![vec!["ИС", "9", "очная"]],
    )
    .confirm()
    .unwrap();
    let d = load(
        &d,
        Kind::Disciplines,
        &["name", "category", "remote_allowed"],
        vec![vec!["История", "общая", "да"]],
    )
    .confirm()
    .unwrap();
    let d = load(
        &d,
        Kind::Groups,
        &["code", "specialty", "base", "form", "course"],
        vec![vec!["100/1", "ИС", "9", "очная", "1"]],
    )
    .confirm()
    .unwrap();
    let d = load(
        &d,
        Kind::Curriculum,
        &[
            "specialty",
            "base",
            "form",
            "course",
            "semester",
            "discipline",
            "hours",
        ],
        vec![vec!["ИС", "9", "очная", "1", "1", "История", "72"]],
    )
    .confirm()
    .unwrap();
    let result = load(
        &d,
        Kind::Workload,
        &[
            "group",
            "discipline",
            "subgroup",
            "teachers",
            "weekly_hours",
            "weeks",
            "semester",
        ],
        vec![vec![
            "100/1",
            "История",
            "вся группа",
            "Иванов",
            "4",
            "каждую",
            "1",
        ]],
    );
    let d = result.confirm().unwrap();
    assert_eq!(d.workload[0].semester_hours, 72);
    assert!(audit(&d, 1).is_empty());
    let mut broken = d.clone();
    broken.workload[0].semester_hours = 70;
    assert!(audit(&broken, 1)
        .iter()
        .any(|e| e.code == schedule_domain::validation::Code::PlanMismatch));
}
#[test]
fn unknown_reference_is_not_created_implicitly() {
    let result = load(
        &Dataset::default(),
        Kind::Groups,
        &["code", "specialty", "base", "form", "course"],
        vec![vec!["241", "Нет", "9", "очная", "2"]],
    );
    assert!(!result.errors.is_empty());
}
