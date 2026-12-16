//! Фоновая работа с MySQL. Пароль остаётся только в памяти сеанса.
use crate::{shell::App, state::Project, theme::*};
use eframe::egui::{self, RichText};
use schedule_storage::{connection::Config, repositories};
use std::sync::mpsc::{self, Receiver, TryRecvError};
#[derive(serde::Serialize, serde::Deserialize)]
struct ConnectionSettings {
    host: String,
    port: u16,
    database: String,
    user: String,
    key: String,
    tls: bool,
    ca_text: String,
    auto_prepare: bool,
}
#[derive(Default)]
pub struct DatabaseState {
    pub config: Config,
    pub key: String,
    pub ca_text: String,
    pub revision: Option<u64>,
    pub status: String,
    receiver: Option<Receiver<Result<Reply, String>>>,
    baseline: Option<String>,
    confirm_load: bool,
}
impl DatabaseState {
    pub fn new() -> Self {
        Self {
            key: "college".into(),
            ..Self::default()
        }
    }
    fn save_connection(&self, path: &std::path::Path) -> Result<(), String> {
        let c = &self.config;
        let settings = ConnectionSettings {
            host: c.host.clone(),
            port: c.port,
            database: c.database.clone(),
            user: c.user.clone(),
            key: self.key.clone(),
            tls: c.tls,
            ca_text: self.ca_text.clone(),
            auto_prepare: c.password.is_empty(),
        };
        let data = serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?;
        std::fs::write(path, data).map_err(|e| e.to_string())
    }
}
enum Reply {
    Checked(String),
    Initialized,
    Loaded(Option<repositories::Snapshot>),
    Saved(u64),
}
#[derive(Clone, Copy)]
enum Action {
    Check,
    Initialize,
    Load,
    Save,
}
impl App {
    pub(crate) fn database_startup(&mut self, ctx: &egui::Context) {
        let path = self.path.with_file_name("mysql-settings.json");
        let data = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => {
                self.database.status = format!("Настройки MySQL недоступны: {e}");
                return;
            }
        };
        let Ok(settings) = serde_json::from_slice::<ConnectionSettings>(&data) else {
            self.database.status = "Не удалось прочитать параметры MySQL".into();
            return;
        };
        self.database.config = Config {
            host: settings.host,
            port: settings.port,
            database: settings.database,
            user: settings.user,
            tls: settings.tls,
            ..Config::default()
        };
        self.database.key = settings.key;
        self.database.ca_text = settings.ca_text;
        if settings.auto_prepare {
            self.database_start(Action::Initialize, ctx);
        }
    }
    pub fn database_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.heading("Локальный проект");
        ui.label(self.path.display().to_string());
        ui.label(if self.save_blocked {
            "Сохранение заблокировано. Проверьте доступ к файлу проекта."
        } else {
            "Создаётся и открывается автоматически. Для работы на этом компьютере сервер не нужен."
        });
        ui.separator();
        ui.heading("Общая база MySQL (необязательно)");
        let busy = self.database.receiver.is_some();
        let mut action = None;
        ui.add_enabled_ui(!busy,|ui|{
   let mut changed=false;
   egui::Grid::new("db_connection").num_columns(2).spacing([18.0,10.0]).show(ui,|ui|{
    for (label,value) in [("Сервер",&mut self.database.config.host),("База данных",&mut self.database.config.database),("Пользователь",&mut self.database.config.user),("Код проекта",&mut self.database.key)] {
     ui.label(label);changed|=ui.add(egui::TextEdit::singleline(value).desired_width(260.0)).changed();ui.end_row();
    }
    ui.label("Порт");changed|=ui.add(egui::DragValue::new(&mut self.database.config.port).range(1..=65535)).changed();ui.end_row();
    ui.label("Пароль");changed|=ui.add(egui::TextEdit::singleline(&mut self.database.config.password).password(true).desired_width(260.0)).changed();ui.end_row();
    ui.label("Соединение");changed|=ui.checkbox(&mut self.database.config.tls,"TLS с проверкой сертификата").changed();ui.end_row();
    ui.label("Сертификат CA");changed|=ui.add(egui::TextEdit::singleline(&mut self.database.ca_text).hint_text("Необязательно: путь к PEM-файлу").desired_width(260.0)).changed();ui.end_row();
   });
   if changed {self.database.revision=None;self.database.status.clear();}
   ui.label(RichText::new("База и таблицы создаются при подключении. Параметры запоминаются без пароля. Без пароля подключение повторяется при запуске. Проект на сервер автоматически не отправляется.").small().color(MUTED));
   ui.horizontal_wrapped(|ui|{
    if ui.button("Проверить подключение").clicked(){action=Some(Action::Check);}
    if ui.button("Сохранить в БД").clicked(){action=Some(Action::Save);}
    if ui.add_enabled(self.database.confirm_load,egui::Button::new("Загрузить из БД")).clicked(){action=Some(Action::Load);}
   });
   ui.checkbox(&mut self.database.confirm_load,"Разрешаю заменить открытый проект при загрузке из БД");
  });
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Выполняется запрос…");
            });
        }
        if !self.database.status.is_empty() {
            ui.label(&self.database.status);
        }
        if let Some(revision) = self.database.revision {
            ui.label(
                RichText::new(format!("Ревизия на сервере: {revision}"))
                    .small()
                    .color(MUTED),
            );
        }
        if let Some(action) = action {
            self.database_start(action, ctx);
        }
    }
    fn database_start(&mut self, action: Action, ctx: &egui::Context) {
        if self.database.receiver.is_some() {
            return;
        }
        let mut config = self.database.config.clone();
        config.ca = if self.database.ca_text.trim().is_empty() {
            None
        } else {
            Some(self.database.ca_text.trim().into())
        };
        if let Err(e) = config.validate() {
            self.database.status = e;
            return;
        }
        let key = self.database.key.trim().to_string();
        let revision = self.database.revision;
        let document = match serde_json::to_string(&self.project) {
            Ok(s) => s,
            Err(e) => {
                self.database.status = e.to_string();
                return;
            }
        };
        if matches!(action, Action::Save)
            && self
                .project
                .issues()
                .iter()
                .any(|i| i.severity == schedule_domain::validation::Severity::Error)
        {
            self.database.status = "Исправьте ошибки проекта перед сохранением в БД".into();
            return;
        }
        if matches!(action, Action::Load) {
            if let Err(e) = self
                .project
                .save(&self.path.with_file_name("before-database-load.json"))
            {
                self.database.status = format!("Не удалось сохранить копию перед загрузкой: {e}");
                return;
            }
            self.database.baseline = Some(document.clone());
        }
        self.database.confirm_load = false;
        let (tx, rx) = mpsc::channel();
        self.database.receiver = Some(rx);
        self.database.status.clear();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = match action {
                Action::Check => repositories::ping(&config).map(Reply::Checked),
                Action::Initialize => {
                    repositories::initialize(&config).map(|()| Reply::Initialized)
                }
                Action::Load => repositories::load(&config, &key).map(Reply::Loaded),
                Action::Save => {
                    repositories::save(&config, &key, &document, revision).map(Reply::Saved)
                }
            };
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    pub fn database_poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.database.receiver else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err("Фоновый запрос завершился без результата".into())
            }
        };
        self.database.receiver = None;
        let settings_error = if result.is_ok() {
            self.database
                .save_connection(&self.path.with_file_name("mysql-settings.json"))
                .err()
        } else {
            None
        };
        match result {
            Err(error) => self.database.status = error,
            Ok(Reply::Checked(version)) => {
                self.database.status = format!("Подключение проверено. Сервер: {version}")
            }
            Ok(Reply::Initialized) => self.database.status = "Общая база и таблицы готовы".into(),
            Ok(Reply::Saved(revision)) => {
                self.database.revision = Some(revision);
                self.database.status = "Проект сохранён в БД".into();
            }
            Ok(Reply::Loaded(None)) => {
                self.database.revision = None;
                self.database.status =
                    "Проект с таким кодом не найден. Локальные данные не изменены.".into();
            }
            Ok(Reply::Loaded(Some(snapshot))) => {
                if self.database.baseline.as_ref()
                    != serde_json::to_string(&self.project).ok().as_ref()
                {
                    self.database.status="Локальный проект изменился во время загрузки. Результат не применён; повторите загрузку.".into();
                    return;
                }
                match Project::decode(snapshot.document.as_bytes()) {
                    Err(e) => self.database.status = format!("Данные сервера отклонены: {e}"),
                    Ok(project) => {
                        self.snapshot();
                        self.project = project;
                        self.reset_week();
                        self.settings_draft = None;
                        self.group = *self.project.catalogs.groups.keys().next().unwrap_or(&1);
                        self.editor = None;
                        self.closing_editor = None;
                        self.database.revision = Some(snapshot.revision);
                        self.reload_logo(ctx);
                        self.persist();
                        self.database.status = "Проект загружен из БД".into();
                    }
                }
            }
        }
        self.database.baseline = None;
        if let Some(error) = settings_error {
            self.database
                .status
                .push_str(&format!(" Параметры подключения не сохранены: {error}"));
        }
    }
}
