//! TCP-подключение к локальному, сетевому или облачному MySQL.
use mysql::{prelude::Queryable, Conn, LocalInfileHandler, OptsBuilder, SslOpts};
use std::{path::PathBuf, time::Duration};
#[derive(Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    pub password: String,
    pub tls: bool,
    pub ca: Option<PathBuf>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 3306,
            database: "college_schedule".into(),
            user: "schedule_app".into(),
            password: String::new(),
            tls: true,
            ca: None,
        }
    }
}
impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if self.host.trim().is_empty()
            || self.port == 0
            || self.database.trim().is_empty()
            || self.user.trim().is_empty()
        {
            return Err("Заполните адрес, порт, имя базы и пользователя".into());
        }
        if self.ca.as_ref().is_some_and(|p| !p.is_file()) {
            return Err("Файл сертификата CA не найден".into());
        }
        Ok(())
    }
    pub fn redact(&self, error: impl std::fmt::Display) -> String {
        let message = error.to_string();
        if self.password.is_empty() {
            message
        } else {
            message.replace(&self.password, "***")
        }
    }
}
fn open(c: &Config, database: Option<&str>) -> mysql::Result<Conn> {
    let tls = if c.tls {
        Some(SslOpts::default().with_root_cert_path(c.ca.clone()))
    } else {
        None
    };
    let options = OptsBuilder::new()
        .ip_or_hostname(Some(c.host.trim()))
        .tcp_port(c.port)
        .db_name(database)
        .user(Some(c.user.trim()))
        .pass(Some(c.password.as_str()))
        .prefer_socket(false)
        .tcp_connect_timeout(Some(Duration::from_secs(8)))
        .read_timeout(Some(Duration::from_secs(15)))
        .write_timeout(Some(Duration::from_secs(15)))
        .ssl_opts(tls)
        .local_infile_handler(Some(LocalInfileHandler::new(|_, _| {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "Импорт локальных файлов через SQL отключён",
            ))
        })));
    Conn::new(options)
}
pub fn connect(c: &Config) -> Result<Conn, String> {
    c.validate()?;
    let database = c.database.trim();
    match open(c, Some(database)) {
        Ok(conn) => Ok(conn),
        // Только ER_BAD_DB_ERROR. При ошибке TLS, пароля или прав не повторяем подключение.
        Err(mysql::Error::MySqlError(e)) if e.code == 1049 => {
            if database.chars().count() > 64
                || !database
                    .chars()
                    .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '-'))
            {
                return Err(
                    "Для автосоздания базы используйте до 64 букв, цифр, знаков _ или -".into(),
                );
            }
            let mut conn = open(c, None).map_err(|e| c.redact(e))?;
            conn.query_drop(format!(
                "CREATE DATABASE IF NOT EXISTS `{database}` CHARACTER SET utf8mb4"
            ))
            .map_err(|e| {
                format!(
                    "Не удалось создать базу MySQL. Проверьте право CREATE: {}",
                    c.redact(e)
                )
            })?;
            conn.query_drop(format!("USE `{database}`"))
                .map_err(|e| c.redact(e))?;
            Ok(conn)
        }
        Err(e) => Err(c.redact(e)),
    }
}
