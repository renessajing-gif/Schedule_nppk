//! Состояние демонстрационного проекта, проверяемые изменения и сохранение.
use schedule_domain::{
    catalogs::*,
    schedule::*,
    validation::{self, Code, Issue, Mode, Severity},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
#[derive(Clone, Serialize, Deserialize)]
pub struct Project {
    pub version: u32,
    #[serde(default)]
    pub settings: crate::preferences::ProjectSettings,
    pub institution: String,
    pub catalogs: Catalogs,
    #[serde(default)]
    pub active_term: Option<crate::terms::Term>,
    #[serde(default)]
    pub term_options: crate::terms::TermOptions,
    #[serde(default)]
    pub(crate) other_terms: Vec<crate::terms::TermGrid>,
    pub lessons: Vec<Lesson>,
    #[serde(default)]
    pub special: SpecialHours,
    #[serde(default)]
    pub assignments: Vec<schedule_domain::workload::Assignment>,
    /// Демонстрационные недельные ориентиры, не импортированный учебный план.
    pub targets: BTreeMap<Id, u16>,
    pub logo_png: Option<Vec<u8>>,
}
impl Project {
    pub fn empty() -> Self {
        let mut catalogs = Catalogs::default();
        add_institution_rooms(&mut catalogs);
        Self {
            version: 3,
            active_term: None,
            term_options: Default::default(),
            other_terms: vec![],
            settings: Default::default(),
            institution: "НППК".into(),
            catalogs,
            lessons: vec![],
            targets: BTreeMap::new(),
            special: Default::default(),
            assignments: vec![],
            logo_png: None,
        }
    }
    /// Данные только для тестов и примеров; при запуске приложения не используются.
    pub fn demo() -> Self {
        let mut catalogs = Catalogs::default();
        catalogs.specialties.insert(
            1,
            Specialty {
                name: "Информационные системы и программирование".into(),
                admissions: std::collections::BTreeSet::from([(Base::Nine, StudyForm::FullTime)]),
            },
        );
        for (id, code) in [(1, "100/1"), (2, "100/2"), (3, "100/3")] {
            catalogs.groups.insert(
                id,
                Group {
                    code: code.into(),
                    track: Track {
                        specialty: 1,
                        base: Base::Nine,
                        form: StudyForm::FullTime,
                        course: 1,
                    },
                    weekly_limit: 18,
                    saturday_limit: 3,
                },
            );
        }
        catalogs.teachers.extend([
            (1, "Иванов И.И.".into()),
            (2, "Петрова А.С.".into()),
            (3, "Смирнов Д.В.".into()),
        ]);
        for (id, name, remote) in [
            (1, "Математика", true),
            (2, "Иностранный язык", true),
            (3, "Литература", true),
            (4, "Информатика", true),
            (5, "Обществознание", true),
            (6, "Физкультура", false),
        ] {
            catalogs.disciplines.insert(
                id,
                Discipline {
                    name: name.into(),
                    category: Category::General,
                    remote_allowed: remote,
                },
            );
        }
        for (id, number, building, kind) in [
            (1, "302", "Основной корпус", "обычная"),
            (2, "207", "Основной корпус", "обычная"),
            (3, "301", "Основной корпус", "обычная"),
            (4, "107", "Основной корпус", "компьютерный"),
            (5, "14м", "Мастерские", "обычная"),
            (6, "С/З", "Основной корпус", "спортзал"),
        ] {
            catalogs.rooms.insert(
                id,
                Room {
                    number: number.into(),
                    building: building.into(),
                    kind: kind.into(),
                    manager: None,
                    mode: RoomMode::Common,
                },
            );
        }
        add_institution_rooms(&mut catalogs);
        let lessons = [
            (1, 1, 2, 2),
            (1, 2, 3, 3),
            (2, 1, 1, 1),
            (2, 2, 4, 4),
            (3, 2, 5, 5),
            (4, 1, 6, 6),
            (4, 2, 2, 2),
            (5, 2, 3, 3),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (day, slot, discipline, room))| Lesson {
            id: i as Id + 1,
            discipline,
            attendees: vec![Attendance {
                group: 1,
                subgroup: Subgroup::Whole,
            }],
            teachers: vec![1],
            day,
            slot,
            weeks: Weeks::Both,
            place: Place::Room(room),
            required_room_kind: match discipline {
                4 => Some("компьютерный".into()),
                6 => Some("спортзал".into()),
                _ => None,
            },
            locked: false,
            saturday_room_override: false,
        })
        .collect();
        Self {
            version: 3,
            active_term: None,
            term_options: Default::default(),
            other_terms: vec![],
            settings: Default::default(),
            institution: "НППК".into(),
            catalogs,
            lessons,
            targets: BTreeMap::from([(1, 3), (2, 2), (3, 2), (4, 2), (5, 2), (6, 2)]),
            special: Default::default(),
            assignments: vec![],
            logo_png: None,
        }
    }
    pub fn issues(&self) -> Vec<Issue> {
        let mut issues =
            validation::validate(&self.schedule_catalogs(), &self.lessons, &[], Mode::Manual);
        issues.extend(
            self.lessons
                .iter()
                .filter_map(|l| self.slot_issue(l))
                .map(|mut i| {
                    i.severity = Severity::Warning;
                    i
                }),
        );
        issues.extend(self.settings.issues(&self.lessons));
        if self.special.uses_gym(&self.catalogs) {
            issues.push(Issue {
                code: Code::GymDiscipline,
                severity: Severity::Error,
                week: None,
                lessons: vec![],
                message: "С/З назначен на нулевой час. Выберите другую аудиторию.".into(),
            });
        }
        issues
    }
    pub fn count(&self, group: Id, week: u8, discipline: Option<Id>) -> usize {
        [1, 2]
            .into_iter()
            .map(|half| {
                self.lessons
                    .iter()
                    .filter(|l| {
                        l.weeks.includes(week)
                            && discipline.is_none_or(|d| d == l.discipline)
                            && l.attendees
                                .iter()
                                .any(|a| a.group == group && a.subgroup.contains(half))
                    })
                    .count()
            })
            .max()
            .unwrap_or(0)
    }
    pub fn candidate(&self, lesson: Lesson) -> Vec<Lesson> {
        let mut rows = self.lessons.clone();
        rows.retain(|l| l.id != lesson.id);
        rows.push(lesson);
        rows
    }
    fn slot_issue(&self, lesson: &Lesson) -> Option<Issue> {
        (lesson.slot > last_slot(lesson.day)).then(|| Issue {
            code: Code::InvalidValue,
            severity: Severity::Error,
            week: None,
            lessons: vec![lesson.id],
            message: "В четверг доступны пары 1–5. Измените номер в дополнительных параметрах."
                .into(),
        })
    }
    pub fn check_candidate(&self, lesson: Lesson) -> Vec<Issue> {
        if let Some(issue) = self.slot_issue(&lesson) {
            return vec![issue];
        }
        let rows = self.candidate(lesson);
        let mut issues = validation::validate(
            &self.schedule_catalogs(),
            &rows,
            &self.lessons,
            Mode::Manual,
        );
        issues.extend(self.settings.issues(&rows));
        issues
    }
    pub fn apply(&mut self, lesson: Lesson, confirm: bool) -> Result<(), Vec<Issue>> {
        if let Some(issue) = self.slot_issue(&lesson) {
            return Err(vec![issue]);
        }
        let settings_issues = self.settings.issues(&self.candidate(lesson.clone()));
        if !settings_issues.is_empty() {
            return Err(settings_issues);
        }
        use schedule_application::validation::{check_edit, EditResult};
        match check_edit(
            &self.schedule_catalogs(),
            &self.lessons,
            self.candidate(lesson),
            Mode::Manual,
            confirm,
        ) {
            EditResult::Accepted { lessons, .. } => {
                self.lessons = lessons;
                Ok(())
            }
            EditResult::Rejected(issues) | EditResult::ConfirmationRequired(issues) => Err(issues),
        }
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        if bytes.len() > 16 * 1024 * 1024 {
            return Err("Размер проекта превысит 16 МБ".into());
        }
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&temp, path).map_err(|e| e.to_string())
    }
    /// При первом запуске сразу создаём локальное хранилище. Существующий
    /// файл, в том числе повреждённый, никогда не заменяем пустым проектом.
    pub fn open_or_create(path: &Path) -> Result<Self, String> {
        use std::io::{ErrorKind, Write};
        if path.try_exists().map_err(|e| e.to_string())? {
            let bytes = Self::read_bytes(path)?;
            let project = Self::decode(&bytes)?;
            // v24 не понимает несколько сеток. Сохраняем исходный JSON
            // до первой правки, не перезаписывая ранее созданную копию.
            #[derive(Deserialize)]
            struct Header {
                version: u32,
            }
            let header: Header = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            if header.version < project.version {
                let backup = path.with_extension("before-v25.json");
                match std::fs::File::create_new(&backup) {
                    Ok(mut file) => {
                        if let Err(e) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
                            drop(file);
                            let _ = std::fs::remove_file(&backup);
                            return Err(format!("Не удалось записать резервную копию: {e}"));
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
                    Err(e) => return Err(format!("Не удалось создать резервную копию: {e}")),
                }
            }
            return Ok(project);
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let project = Self::empty();
        let bytes = serde_json::to_vec_pretty(&project).map_err(|e| e.to_string())?;
        match std::fs::File::create_new(path) {
            Ok(mut file) => {
                file.write_all(&bytes)
                    .and_then(|_| file.sync_all())
                    .map_err(|e| e.to_string())?;
                Ok(project)
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => Self::load(path),
            Err(e) => Err(e.to_string()),
        }
    }
    fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
        if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 16 * 1024 * 1024 {
            return Err("Слишком большой файл проекта".into());
        }
        std::fs::read(path).map_err(|e| e.to_string())
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        Self::decode(&Self::read_bytes(path)?)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 16 * 1024 * 1024 {
            return Err("Слишком большой файл проекта".into());
        }
        let mut project: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if !matches!(project.version, 1..=3) {
            return Err("Формат проекта не поддерживается".into());
        }
        if matches!(project.settings.max_per_day, 5 | 6) {
            project.settings.max_per_day = MAX_DAILY_PAIRS;
        }
        project.special.validate(&project.catalogs)?;
        schedule_application::workload::validate(&project.catalogs, &project.assignments)?;
        if project.version < 3 || !project.lessons.is_empty() {
            project.ensure_term(chrono::Local::now().date_naive());
        }
        project.version = 3;
        project.validate_other_terms()?;
        if project.issues().iter().any(|i| {
            i.severity == Severity::Error
                && !matches!(i.code, Code::DailyLimit | Code::GymDiscipline)
        }) {
            return Err("Сохранённый проект содержит некорректные данные".into());
        }
        if let Some(bytes) = &project.logo_png {
            let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                .with_guessed_format()
                .map_err(|e| e.to_string())?;
            let (width, height) = reader.into_dimensions().map_err(|e| e.to_string())?;
            if width > 4096 || height > 4096 {
                return Err("Слишком большое изображение логотипа".into());
            }
        }
        add_institution_rooms(&mut project.catalogs);
        Ok(project)
    }
}
pub fn data_path() -> PathBuf {
    let args: Vec<_> = std::env::args_os().collect();
    if let Some(i) = args.iter().position(|a| a == "--data-dir") {
        if let Some(dir) = args.get(i + 1) {
            return PathBuf::from(dir).join("project.json");
        }
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("ScheduleConstructor")
        .join("demo-project.json")
}
#[derive(Clone)]
pub struct Editor {
    pub id: Option<Id>,
    pub group: Id,
    pub day: u8,
    pub slot: u8,
    pub discipline: Id,
    pub teacher: Id,
    pub second: Option<Id>,
    pub place: Place,
    pub subgroup: Subgroup,
    pub weeks: Weeks,
    pub locked: bool,
    pub confirm: bool,
    pub approved_move: Option<(Lesson, Lesson)>,
}
impl Editor {
    pub fn empty(group: Id, day: u8, slot: u8, discipline: Id) -> Self {
        Self {
            id: None,
            group,
            day,
            slot,
            discipline,
            teacher: 1,
            second: None,
            place: if day == 6 {
                Place::Remote(Platform::MaxAndMoodle)
            } else {
                Place::Room(1)
            },
            subgroup: Subgroup::Whole,
            weeks: Weeks::Both,
            locked: false,
            confirm: false,
            approved_move: None,
        }
    }
    pub fn from_lesson(l: &Lesson, group: Id) -> Self {
        Self {
            id: Some(l.id),
            group,
            day: l.day,
            slot: l.slot,
            discipline: l.discipline,
            teacher: l.teachers[0],
            second: l.teachers.get(1).copied(),
            place: l.place,
            subgroup: l
                .attendees
                .iter()
                .find(|a| a.group == group)
                .map(|a| a.subgroup)
                .unwrap_or(Subgroup::Whole),
            weeks: l.weeks,
            locked: l.locked,
            confirm: false,
            approved_move: None,
        }
    }
    pub fn lesson(&self, p: &Project) -> Lesson {
        Lesson {
            id: self.id.unwrap_or_else(|| {
                (1..=u32::MAX)
                    .find(|id| !p.lessons.iter().any(|l| l.id == *id))
                    .unwrap_or(0)
            }),
            discipline: self.discipline,
            attendees: vec![Attendance {
                group: self.group,
                subgroup: self.subgroup,
            }],
            teachers: std::iter::once(self.teacher).chain(self.second).collect(),
            day: self.day,
            slot: self.slot,
            weeks: self.weeks,
            place: self.place,
            required_room_kind: self
                .id
                .and_then(|id| {
                    p.lessons
                        .iter()
                        .find(|l| l.id == id && l.discipline == self.discipline)
                })
                .and_then(|l| l.required_room_kind.clone()),
            locked: self.locked,
            saturday_room_override: false,
        }
    }
}

pub use schedule_application::workload::add_institution_rooms;
