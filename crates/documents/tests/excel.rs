use schedule_application::import::{self, Dataset, Kind};
use schedule_documents::excel_import;
fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}
#[test]
fn actual_xlsx_can_be_read_and_linked() {
    let path = fixture("import-example.xlsx");
    assert_eq!(excel_import::sheets(&path).unwrap().len(), 7);
    let mut d = Dataset::default();
    for (sheet, kind) in [
        ("Teachers", Kind::Teachers),
        ("Specialties", Kind::Specialties),
        ("Disciplines", Kind::Disciplines),
        ("Rooms", Kind::Rooms),
        ("Groups", Kind::Groups),
        ("Curriculum", Kind::Curriculum),
        ("Workload", Kind::Workload),
    ] {
        let t = excel_import::read(&path, sheet, 1).unwrap();
        let mapping = import::suggest_mapping(kind, &t.headers);
        d = import::preview(&d, kind, &t.headers, &t.rows, &mapping)
            .confirm()
            .unwrap();
    }
    assert_eq!(d.catalogs.groups.len(), 3);
    assert_eq!(d.workload.len(), 6);
    assert!(import::audit(&d, 1).is_empty());
}
#[test]
fn formulas_and_excel_errors_are_not_silently_accepted() {
    let t = excel_import::read(fixture("import-errors.xlsx"), "Teachers", 3).unwrap();
    assert_eq!(t.rows[0].0, 4);
    assert!(t.rows[0].1[0].starts_with("#EXCEL_ERROR:"));
    assert!(t.rows[1].1[0].starts_with("#EXCEL_ERROR:"));
}
#[test]
fn invalid_sheet_header_and_file_are_errors() {
    let p = fixture("import-example.xlsx");
    assert!(excel_import::read(&p, "Missing", 1).is_err());
    assert!(excel_import::read(&p, "Teachers", 0).is_err());
    assert!(excel_import::read(&p, "Teachers", 999).is_err());
    assert!(excel_import::sheets(fixture("missing.xlsx")).is_err());
}
