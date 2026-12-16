//! Общие события представлены одним занятием с несколькими участниками.
use crate::catalogs::Id;
pub const MAX_DAILY_PAIRS: u8 = 4;
#[derive(
    serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord,
)]
pub enum Subgroup {
    Whole,
    One,
    Two,
}
impl Subgroup {
    pub fn overlaps(self, other: Self) -> bool {
        self == Self::Whole || other == Self::Whole || self == other
    }
    pub fn contains(self, half: u8) -> bool {
        self == Self::Whole || (half == 1 && self == Self::One) || (half == 2 && self == Self::Two)
    }
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weeks {
    Both,
    First,
    Second,
}
impl Weeks {
    pub fn includes(self, week: u8) -> bool {
        matches!(
            (self, week),
            (Self::Both, 1 | 2) | (Self::First, 1) | (Self::Second, 2)
        )
    }
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Max,
    Moodle,
    MaxAndMoodle,
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Room(Id),
    Remote(Platform),
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Attendance {
    pub group: Id,
    pub subgroup: Subgroup,
}
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Lesson {
    pub id: Id,
    pub discipline: Id,
    pub attendees: Vec<Attendance>,
    pub teachers: Vec<Id>,
    /// Понедельник = 1, суббота = 6; номера пар 1..=6.
    pub day: u8,
    pub slot: u8,
    pub weeks: Weeks,
    pub place: Place,
    pub required_room_kind: Option<String>,
    pub locked: bool,
    /// Сохранено для совместимости с проектами, где требовалось ручное разрешение.
    pub saturday_room_override: bool,
}

/// Нулевые часы не являются парами учебной нагрузки. По четвергам час
/// куратора действует и при отсутствии персонального назначения.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SpecialHours {
    pub monday: std::collections::BTreeMap<Id, SpecialHour>,
    pub thursday: std::collections::BTreeMap<Id, SpecialHour>,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SpecialHour {
    pub teacher: Option<Id>,
    pub room: Option<Id>,
}
pub fn last_slot(day: u8) -> u8 {
    if day == 4 {
        5
    } else {
        6
    }
}
pub fn first_slot(day: u8) -> u8 {
    if matches!(day, 1 | 4) {
        0
    } else {
        1
    }
}
pub fn special_name(day: u8) -> &'static str {
    match day {
        1 => "Разговоры о важном",
        4 => "Час куратора",
        _ => "",
    }
}
impl SpecialHours {
    pub fn uses_gym(&self, c: &crate::catalogs::Catalogs) -> bool {
        self.monday.values().chain(self.thursday.values()).any(|h| {
            h.room
                .and_then(|r| c.rooms.get(&r))
                .is_some_and(|r| r.is_gym())
        })
    }
    pub fn get(&self, day: u8, group: Id) -> Option<SpecialHour> {
        match day {
            1 => self.monday.get(&group).copied(),
            4 => Some(self.thursday.get(&group).copied().unwrap_or_default()),
            _ => None,
        }
    }
    pub fn validate(&self, c: &crate::catalogs::Catalogs) -> Result<(), String> {
        for entries in [&self.monday, &self.thursday] {
            let mut teachers = std::collections::BTreeSet::new();
            let mut rooms = std::collections::BTreeSet::new();
            for (group, hour) in entries {
                if !c.groups.contains_key(group)
                    || hour.teacher.is_some_and(|id| !c.teachers.contains_key(&id))
                    || hour.room.is_some_and(|id| !c.rooms.contains_key(&id))
                {
                    return Err("Нулевая пара ссылается на отсутствующую запись".into());
                }
                if hour.teacher.is_some_and(|id| !teachers.insert(id)) {
                    return Err("Преподаватель уже назначен другой группе на нулевую пару".into());
                }
                if hour.room.is_some_and(|id| !rooms.insert(id)) {
                    return Err("Аудитория уже занята на нулевой паре".into());
                }
            }
        }
        Ok(())
    }
}
