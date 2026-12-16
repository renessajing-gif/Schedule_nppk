use schedule_storage::{connection::Config, repositories::*};
#[test]
fn rejects_empty_connection_and_invalid_keys() {
    let c = Config {
        host: String::new(),
        ..Default::default()
    };
    assert!(c.validate().is_err());
    assert!(!valid_key("a; DROP TABLE x"));
    assert!(!valid_key(""));
    assert!(valid_key("college_2026-1"));
}
#[test]
fn password_is_redacted_from_errors() {
    let c = Config {
        password: "do-not-log".into(),
        ..Default::default()
    };
    assert_eq!(c.redact("bad do-not-log login"), "bad *** login");
}
#[test]
#[ignore = "Requires dedicated MySQL database and SCHEDULE_TEST_DB_* environment variables"]
fn live_mysql_roundtrip_and_revision_conflict() {
    let c = Config {
        host: std::env::var("SCHEDULE_TEST_DB_HOST").unwrap(),
        port: std::env::var("SCHEDULE_TEST_DB_PORT")
            .unwrap_or("3306".into())
            .parse()
            .unwrap(),
        database: std::env::var("SCHEDULE_TEST_DB_NAME").unwrap(),
        user: std::env::var("SCHEDULE_TEST_DB_USER").unwrap(),
        password: std::env::var("SCHEDULE_TEST_DB_PASSWORD").unwrap_or_default(),
        tls: std::env::var("SCHEDULE_TEST_DB_TLS").as_deref() != Ok("false"),
        ca: None,
    };
    let key = format!(
        "test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    assert!(load(&c, &key).unwrap().is_none());
    initialize(&c).unwrap();
    assert_eq!(save(&c, &key, r#"{"value":"Привет"}"#, None).unwrap(), 1);
    assert!(save(&c, &key, "{}", None).is_err());
    let snapshot = load(&c, &key).unwrap().unwrap();
    assert_eq!(snapshot.revision, 1);
    assert!(snapshot.document.contains("Привет"));
    assert_eq!(save(&c, &key, "{}", Some(1)).unwrap(), 2);
    assert!(save(&c, &key, "{}", Some(1)).is_err());
    assert!(save(&c, &key, "invalid", Some(2)).is_err());
    assert_eq!(load(&c, &key).unwrap().unwrap().revision, 2);
    use mysql::prelude::Queryable;
    let mut conn = schedule_storage::connection::connect(&c).unwrap();
    conn.exec_drop("DELETE FROM schedule_projects WHERE project_key=?", (key,))
        .unwrap();
}
