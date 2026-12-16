//! Первый этап хранения: целостный версионированный снимок проекта.
//! Ревизия защищает от потери изменений при одновременной работе двух диспетчеров.
use crate::connection::{connect, Config};
use mysql::{params, prelude::Queryable};
#[derive(Debug)]
pub struct Snapshot {
    pub revision: u64,
    pub document: String,
}
pub fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}
fn check_key(key: &str) -> Result<(), String> {
    if valid_key(key) {
        Ok(())
    } else {
        Err("Код проекта: 1–64 латинских букв, цифр, знаков _ или -".into())
    }
}
fn ready(config: &Config) -> Result<mysql::Conn, String> {
    let mut conn = connect(config)?;
    crate::migrations::initialize(&mut conn).map_err(|e| config.redact(e))?;
    Ok(conn)
}
pub fn ping(config: &Config) -> Result<String, String> {
    let mut conn = ready(config)?;
    let version: Option<String> = conn
        .query_first("SELECT VERSION()")
        .map_err(|e| config.redact(e))?;
    Ok(version.unwrap_or_default())
}
pub fn initialize(config: &Config) -> Result<(), String> {
    ready(config).map(drop)
}
pub fn load(config: &Config, key: &str) -> Result<Option<Snapshot>, String> {
    check_key(key)?;
    let mut conn = ready(config)?;
    let row: Option<(u64, String)> = conn
        .exec_first(
            "SELECT revision,document FROM schedule_projects WHERE project_key=:key",
            params! {"key"=>key},
        )
        .map_err(|e| config.redact(e))?;
    Ok(row.map(|(revision, document)| Snapshot { revision, document }))
}
pub fn save(
    config: &Config,
    key: &str,
    document: &str,
    expected: Option<u64>,
) -> Result<u64, String> {
    check_key(key)?;
    if document.len() > 16 * 1024 * 1024 {
        return Err("Проект превышает 16 МБ".into());
    }
    serde_json::from_str::<serde_json::Value>(document).map_err(|_| "Некорректный JSON проекта")?;
    let mut conn = ready(config)?;
    match expected {
        None => {
            conn.exec_drop("INSERT INTO schedule_projects (project_key,revision,document) VALUES (:key,1,:document)",params!{"key"=>key,"document"=>document}).map_err(|e|match &e{mysql::Error::MySqlError(err) if err.code==1062=>"Проект уже существует. Сначала загрузите его или выберите другой код проекта.".into(),_=>config.redact(e)})?;
            Ok(1)
        }
        Some(revision) => {
            let next = revision.checked_add(1).ok_or("Счётчик ревизий исчерпан")?;
            conn.exec_drop("UPDATE schedule_projects SET document=:document,revision=:next WHERE project_key=:key AND revision=:revision",params!{"key"=>key,"document"=>document,"next"=>next,"revision"=>revision}).map_err(|e|config.redact(e))?;
            if conn.affected_rows() != 1 {
                return Err("Версия в базе изменилась. Сохраните локальную копию и загрузите актуальный проект; чужие изменения не перезаписаны.".into());
            }
            Ok(next)
        }
    }
}
