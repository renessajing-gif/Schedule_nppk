//! Справочники. Код группы не заменяет явные атрибуты.
use std::collections::{BTreeMap, BTreeSet};
pub type Id = u32;
#[derive(
    serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord,
)]
pub enum Base {
    Nine,
    Eleven,
}
#[derive(
    serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord,
)]
pub enum StudyForm {
    FullTime,
    PartTime,
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Track {
    pub specialty: Id,
    pub base: Base,
    pub form: StudyForm,
    pub course: u8,
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct Specialty {
    pub name: String,
    pub admissions: BTreeSet<(Base, StudyForm)>,
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct Group {
    pub code: String,
    pub track: Track,
    pub weekly_limit: u16,
    pub saturday_limit: u16,
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    General,
    Professional,
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct Discipline {
    pub name: String,
    pub category: Category,
    pub remote_allowed: bool,
}
impl Discipline {
    pub fn is_physical_education(&self) -> bool {
        matches!(
            normalized(&self.name).replace('.', "").trim(),
            "физическая культура"
                | "физкультура"
                | "фк"
                | "физическая культура и спорт"
                | "фк учебный модуль"
                | "фк учебная"
                | "фк учебной"
        )
    }
    pub fn is_mdk(&self) -> bool {
        let name = normalized(&self.name);
        name.starts_with("мдк") || name.starts_with("междисциплинарный курс")
    }
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomMode {
    Common,
    Priority,
    Exclusive,
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct Room {
    pub number: String,
    pub building: String,
    pub kind: String,
    pub manager: Option<Id>,
    pub mode: RoomMode,
}
impl Room {
    pub fn is_gym(&self) -> bool {
        let gym = |s: &str| {
            matches!(
                normalized(s)
                    .replace([' ', '.', '/', '\\', '-'], "")
                    .as_str(),
                "сз" | "спортзал" | "спортивныйзал"
            )
        };
        gym(&self.number) || gym(&self.kind)
    }

    pub fn accepts(&self, discipline: &Discipline) -> bool {
        self.is_gym() == discipline.is_physical_education()
    }
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Default)]
pub struct Catalogs {
    #[serde(default)]
    pub departments: BTreeMap<Id, Department>,
    #[serde(default)]
    pub teacher_details: BTreeMap<Id, TeacherDetails>,
    pub teachers: BTreeMap<Id, String>,
    pub groups: BTreeMap<Id, Group>,
    pub disciplines: BTreeMap<Id, Discipline>,
    pub rooms: BTreeMap<Id, Room>,
    /// Первый выбор преподавателя, не исключительное право заведующего.
    #[serde(default)]
    pub preferred_rooms: BTreeMap<Id, Id>,
    pub specialties: BTreeMap<Id, Specialty>,
}
/// Нормализация для сопоставления Excel; однофамильцев не объединяем автоматически.
pub fn normalized(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct Department {
    pub name: String,
    pub head: Option<Id>,
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone)]
pub struct TeacherDetails {
    pub full_name: String,
    pub department: Id,
    pub position: String,
    pub note: String,
}
#[derive(Debug, Clone)]
pub struct StaffRecord {
    pub department: String,
    pub name: String,
    pub position: String,
    pub leader: bool,
    pub warnings: Vec<String>,
}
#[derive(Debug, Clone, Default)]
pub struct StaffDocument {
    pub departments: Vec<String>,
    pub staff: Vec<StaffRecord>,
}
