//! Существующая таблица не требует права CREATE на каждом запуске.
use mysql::prelude::Queryable;
pub fn initialize(conn: &mut mysql::Conn) -> mysql::Result<()> {
    match conn.query_drop("SELECT project_key, revision, document FROM schedule_projects LIMIT 0") {
        Err(mysql::Error::MySqlError(e)) if e.code == 1146 => (),
        result => return result,
    }
    conn.query_drop(include_str!(
        "../../../migrations/0001_project_snapshots.sql"
    ))
}
