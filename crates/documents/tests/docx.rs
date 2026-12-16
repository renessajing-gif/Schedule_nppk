use schedule_documents::department_docx::parse_xml;
fn document(head: &str, rows: &str) -> String {
    format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{head}<w:tbl><w:tr><w:tc><w:p><w:r><w:t>№</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Ф.И.О.</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Должность</w:t></w:r></w:p></w:tc></w:tr>{rows}</w:tbl></w:body></w:document>"#
    )
}
fn row(n: u32, name: &str, position: &str) -> String {
    format!("<w:tr><w:tc><w:p><w:r><w:t>{n}.</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>{name}</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>{position}</w:t></w:r></w:p></w:tc></w:tr>")
}
const HEAD: &str = "<w:p><w:r><w:t>2.1. Кафедра </w:t></w:r><w:r><w:t>технологий</w:t></w:r></w:p>";
#[test]
fn reads_split_heading_leader_and_numbering_warning() {
    let rows = row(
        1,
        "Иванов Иван Иванович",
        "преподаватель, руководитель кафедры",
    ) + &row(
        3,
        "Петрова Анна Ивановны",
        "преподаватель (по согласованию)",
    );
    let parsed = parse_xml(&document(HEAD, &rows)).unwrap();
    assert_eq!(parsed.departments, ["Кафедра технологий"]);
    assert_eq!(parsed.staff.len(), 2);
    assert!(parsed.staff[0].leader);
    assert_eq!(parsed.staff[1].warnings.len(), 2);
    assert!(parsed.staff[1].position.contains("по согласованию"));
}
#[test]
fn missing_head_or_required_value_is_error() {
    assert!(parse_xml(&document(
        "",
        &row(1, "Иванов Иван Иванович", "преподаватель")
    ))
    .is_err());
    assert!(parse_xml(&document(HEAD, &row(1, "", "преподаватель"))).is_err());
    assert!(parse_xml("not xml").is_err());
}
