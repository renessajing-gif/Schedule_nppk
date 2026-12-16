//! Транзакционный предпросмотр импорта: исходные данные не изменяются.
use schedule_domain::{
    catalogs::*,
    curriculum::PlanRow,
    schedule::{Subgroup, Weeks},
    validation,
    workload::Workload,
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Debug, Clone, Default)]
pub struct Dataset {
    pub catalogs: Catalogs,
    pub plan: Vec<PlanRow>,
    pub workload: Vec<Workload>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Teachers,
    Specialties,
    Disciplines,
    Rooms,
    Groups,
    Curriculum,
    Workload,
}
impl Kind {
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Teachers => &["name"],
            Self::Specialties => &["name", "bases", "forms"],
            Self::Disciplines => &["name", "category", "remote_allowed"],
            Self::Rooms => &["number", "building", "kind", "manager", "mode"],
            Self::Groups => &["code", "specialty", "base", "form", "course"],
            Self::Curriculum => &[
                "specialty",
                "base",
                "form",
                "course",
                "semester",
                "discipline",
                "hours",
            ],
            Self::Workload => &[
                "group",
                "discipline",
                "subgroup",
                "teachers",
                "room",
                "building",
                "weekly_hours",
                "weeks",
                "semester",
            ],
        }
    }
    pub fn optional(self) -> &'static [&'static str] {
        match self {
            Self::Rooms => &["manager", "mode"],
            Self::Workload => &["room", "building", "teachers"],
            _ => &[],
        }
    }
}
/// Ключ — внутреннее поле, значение — индекс колонки (с нуля).
pub type Mapping = BTreeMap<String, usize>;
#[derive(Debug, Clone)]
pub struct ImportError {
    pub row: usize,
    pub message: String,
}
#[derive(Debug)]
pub struct Preview {
    candidate: Option<Dataset>,
    pub errors: Vec<ImportError>,
    pub warnings: Vec<ImportError>,
    pub imported: usize,
}
impl Preview {
    /// Передать результат в репозиторий можно только после явного подтверждения.
    pub fn confirm(self) -> Result<Dataset, Vec<ImportError>> {
        self.candidate.ok_or(self.errors)
    }
}
fn next<T>(map: &BTreeMap<Id, T>) -> Result<Id, String> {
    map.keys()
        .next_back()
        .copied()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| "Закончились идентификаторы".into())
}
fn resolve<'a>(name: &str, entries: impl Iterator<Item = (Id, &'a str)>) -> Result<Id, String> {
    let found: Vec<_> = entries
        .filter(|(_, n)| normalized(n) == normalized(name))
        .collect();
    if found.len() != 1 {
        Err(format!("Неоднозначное или неизвестное значение: {name}"))
    } else {
        Ok(found[0].0)
    }
}
fn base(s: &str) -> Result<Base, String> {
    match s.trim() {
        "9" => Ok(Base::Nine),
        "11" => Ok(Base::Eleven),
        _ => Err("База должна быть 9 или 11".into()),
    }
}
fn form(s: &str) -> Result<StudyForm, String> {
    match normalized(s).as_str() {
        "очная" => Ok(StudyForm::FullTime),
        "заочная" => Ok(StudyForm::PartTime),
        _ => Err("Форма: очная или заочная".into()),
    }
}
fn number(s: &str) -> Result<u32, String> {
    s.trim()
        .parse::<u32>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| format!("Нужно положительное целое число: {s}"))
}
fn small(s: &str) -> Result<u8, String> {
    u8::try_from(number(s)?).map_err(|_| "Число слишком большое".into())
}
fn track(d: &Dataset, get: &impl Fn(&str) -> String) -> Result<Track, String> {
    let specialty = resolve(
        &get("specialty"),
        d.catalogs
            .specialties
            .iter()
            .map(|(id, s)| (*id, s.name.as_str())),
    )?;
    let base = base(&get("base"))?;
    let form = form(&get("form"))?;
    if !d.catalogs.specialties[&specialty]
        .admissions
        .contains(&(base, form))
    {
        return Err("По специальности нет выбранной базы/формы набора".into());
    }
    Ok(Track {
        specialty,
        base,
        form,
        course: small(&get("course"))?,
    })
}
fn teacher_names(d: &Dataset) -> impl Iterator<Item = (Id, &str)> {
    d.catalogs.teachers.iter().flat_map(|(id, name)| {
        std::iter::once((*id, name.as_str())).chain(
            d.catalogs
                .teacher_details
                .get(id)
                .filter(|details| normalized(&details.full_name) != normalized(name))
                .map(|details| (*id, details.full_name.as_str())),
        )
    })
}
fn insert(d: &mut Dataset, kind: Kind, get: impl Fn(&str) -> String) -> Result<(), String> {
    match kind {
        Kind::Teachers => {
            let name = get("name");
            if teacher_names(d).any(|(_, n)| normalized(n) == normalized(&name)) {
                return Err("Такой преподаватель уже существует; проверьте полное ФИО".into());
            }
            d.catalogs
                .teachers
                .insert(next(&d.catalogs.teachers)?, name);
        }
        Kind::Specialties => {
            let name = get("name");
            if d.catalogs
                .specialties
                .values()
                .any(|s| normalized(&s.name) == normalized(&name))
            {
                return Err("Повтор специальности".into());
            }
            let bases = get("bases")
                .split(';')
                .map(base)
                .collect::<Result<Vec<_>, _>>()?;
            let forms = get("forms")
                .split(';')
                .map(form)
                .collect::<Result<Vec<_>, _>>()?;
            let admissions = bases
                .iter()
                .flat_map(|b| forms.iter().map(move |f| (*b, *f)))
                .collect();
            d.catalogs.specialties.insert(
                next(&d.catalogs.specialties)?,
                Specialty { name, admissions },
            );
        }
        Kind::Disciplines => {
            let name = get("name");
            if d.catalogs
                .disciplines
                .values()
                .any(|s| normalized(&s.name) == normalized(&name))
            {
                return Err("Повтор дисциплины".into());
            }
            let category = match normalized(&get("category")).as_str() {
                "общая" => Category::General,
                "профильная" => Category::Professional,
                _ => return Err("Категория: общая или профильная".into()),
            };
            let remote_allowed = match normalized(&get("remote_allowed")).as_str() {
                "да" | "true" | "1" => true,
                "нет" | "false" | "0" => false,
                _ => return Err("Дистанционно: да или нет".into()),
            };
            d.catalogs.disciplines.insert(
                next(&d.catalogs.disciplines)?,
                Discipline {
                    name,
                    category,
                    remote_allowed,
                },
            );
        }
        Kind::Rooms => {
            let number = get("number");
            let building = get("building");
            if d.catalogs.rooms.values().any(|r| {
                normalized(&r.number) == normalized(&number)
                    && normalized(&r.building) == normalized(&building)
            }) {
                return Err("Повтор аудитории в корпусе".into());
            }
            let manager = if get("manager").is_empty() {
                None
            } else {
                Some(resolve(&get("manager"), teacher_names(d))?)
            };
            let mode = match normalized(&get("mode")).as_str() {
                "" if manager.is_some() => RoomMode::Priority,
                "" | "общий" => RoomMode::Common,
                "приоритет" => RoomMode::Priority,
                "только заведующий" => RoomMode::Exclusive,
                _ => return Err("Неизвестный режим кабинета".into()),
            };
            if manager.is_none() && mode != RoomMode::Common {
                return Err("Для режима кабинета нужен заведующий".into());
            }
            d.catalogs.rooms.insert(
                next(&d.catalogs.rooms)?,
                Room {
                    number,
                    building,
                    kind: get("kind"),
                    manager,
                    mode,
                },
            );
        }
        Kind::Groups => {
            let code = get("code");
            if d.catalogs
                .groups
                .values()
                .any(|g| normalized(&g.code) == normalized(&code))
            {
                return Err("Повтор кода группы".into());
            }
            let track = track(d, &get)?;
            d.catalogs.groups.insert(
                next(&d.catalogs.groups)?,
                Group {
                    code,
                    track,
                    weekly_limit: 18,
                    saturday_limit: 3,
                },
            );
        }
        Kind::Curriculum => {
            let track = track(d, &get)?;
            let semester = small(&get("semester"))?;
            let discipline = resolve(
                &get("discipline"),
                d.catalogs
                    .disciplines
                    .iter()
                    .map(|(id, v)| (*id, v.name.as_str())),
            )?;
            if d.plan
                .iter()
                .any(|p| p.track == track && p.semester == semester && p.discipline == discipline)
            {
                return Err("Повтор строки учебного плана".into());
            }
            d.plan.push(PlanRow {
                track,
                semester,
                discipline,
                hours: number(&get("hours"))?,
            });
        }
        Kind::Workload => {
            let group = resolve(
                &get("group"),
                d.catalogs
                    .groups
                    .iter()
                    .map(|(id, v)| (*id, v.code.as_str())),
            )?;
            let discipline = resolve(
                &get("discipline"),
                d.catalogs
                    .disciplines
                    .iter()
                    .map(|(id, v)| (*id, v.name.as_str())),
            )?;
            let subgroup = match normalized(&get("subgroup")).as_str() {
                "вся группа" => Subgroup::Whole,
                "1" => Subgroup::One,
                "2" => Subgroup::Two,
                _ => return Err("Подгруппа: вся группа, 1 или 2".into()),
            };
            if d.workload.iter().any(|w| {
                w.group == group
                    && w.discipline == discipline
                    && w.subgroup.overlaps(subgroup)
                    && get("semester").parse::<u8>().ok() == Some(w.semester)
            }) {
                return Err("Повтор или пересечение строк нагрузки".into());
            }
            let teachers = if get("teachers").is_empty() {
                vec![]
            } else {
                get("teachers")
                    .split(';')
                    .map(|n| resolve(n, teacher_names(d)))
                    .collect::<Result<Vec<_>, _>>()?
            };
            if teachers.len() > 2
                || teachers.iter().collect::<BTreeSet<_>>().len() != teachers.len()
            {
                return Err(
                    "Нужны не более двух разных преподавателей через точку с запятой".into(),
                );
            }
            let default_room = if get("room").is_empty() {
                None
            } else {
                Some(resolve(
                    &get("room"),
                    d.catalogs
                        .rooms
                        .iter()
                        .filter(|(_, r)| {
                            get("building").is_empty()
                                || normalized(&r.building) == normalized(&get("building"))
                        })
                        .map(|(id, r)| (*id, r.number.as_str())),
                )?)
            };
            let semester = small(&get("semester"))?;
            let plan: Vec<_> = d
                .plan
                .iter()
                .filter(|p| {
                    p.track == d.catalogs.groups[&group].track
                        && p.semester == semester
                        && p.discipline == discipline
                })
                .collect();
            if plan.len() != 1 {
                return Err(
                    "Нет единственной подходящей строки учебного плана; сначала импортируйте план"
                        .into(),
                );
            }
            let semester_hours = plan[0].hours;
            let weekly_hours =
                u16::try_from(number(&get("weekly_hours"))?).map_err(|_| "Слишком много часов")?;
            let weeks = match normalized(&get("weeks")).as_str() {
                "каждую" => Weeks::Both,
                "1" => Weeks::First,
                "2" => Weeks::Second,
                _ => return Err("Периодичность: каждую, 1 или 2".into()),
            };
            schedule_domain::workload::pairs(weekly_hours, weeks).map_err(str::to_string)?;
            d.workload.push(Workload {
                group,
                discipline,
                subgroup,
                teachers,
                default_room,
                semester,
                semester_hours,
                weekly_hours,
                weeks,
            });
        }
    }
    Ok(())
}
pub fn preview(
    source: &Dataset,
    kind: Kind,
    headers: &[String],
    rows: &[(usize, Vec<String>)],
    mapping: &Mapping,
) -> Preview {
    let mut errors = vec![];
    let mut warnings = vec![];
    let mut candidate = source.clone();
    let mut imported = 0;
    for field in kind
        .fields()
        .iter()
        .filter(|f| !kind.optional().contains(f))
    {
        if !mapping.get(*field).is_some_and(|i| *i < headers.len()) {
            errors.push(ImportError {
                row: 0,
                message: format!("Не сопоставлена колонка {field}"),
            });
        }
    }
    let mut indices = BTreeSet::new();
    for (field, index) in mapping {
        if !kind.fields().contains(&field.as_str())
            || *index >= headers.len()
            || !indices.insert(index)
        {
            errors.push(ImportError {
                row: 0,
                message: format!("Неверное или повторное сопоставление {field}"),
            });
        }
    }
    if errors.is_empty() {
        for (row, cells) in rows {
            if cells.iter().all(|s| s.trim().is_empty()) {
                continue;
            }
            let get = |field: &str| {
                mapping
                    .get(field)
                    .and_then(|i| cells.get(*i))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default()
            };
            let missing: Vec<_> = kind
                .fields()
                .iter()
                .filter(|f| !kind.optional().contains(f) && get(f).is_empty())
                .collect();
            let result = if !missing.is_empty() {
                Err(format!("Пустые обязательные поля: {missing:?}"))
            } else if mapping.keys().any(|f| get(f).starts_with("#EXCEL_ERROR:")) {
                Err("Ошибка Excel или формула: замените её проверенным значением".into())
            } else {
                insert(&mut candidate, kind, get)
            };
            match result {
                Ok(()) => {
                    imported += 1;
                    if kind == Kind::Workload {
                        if let Some(w) = candidate.workload.last() {
                            if w.teachers.is_empty() || w.weekly_hours % 2 != 0 {
                                warnings.push(ImportError {
                                    row: *row,
                                    message: "Проверьте отсутствие преподавателя или нечётные часы"
                                        .into(),
                                });
                            }
                        }
                    }
                }
                Err(message) => errors.push(ImportError { row: *row, message }),
            }
        }
    }
    Preview {
        candidate: if errors.is_empty() {
            Some(candidate)
        } else {
            None
        },
        errors,
        warnings,
        imported,
    }
}
/// Автоподбор только по точному нормализованному заголовку; дубликат не угадываем.
pub fn suggest_mapping(kind: Kind, headers: &[String]) -> Mapping {
    kind.fields()
        .iter()
        .filter_map(|f| {
            let found: Vec<_> = headers
                .iter()
                .enumerate()
                .filter(|(_, h)| normalized(h) == *f)
                .collect();
            if found.len() == 1 {
                Some((f.to_string(), found[0].0))
            } else {
                None
            }
        })
        .collect()
}
pub fn audit(dataset: &Dataset, semester: u8) -> Vec<validation::Issue> {
    validation::validate_workload(
        &dataset.catalogs,
        &dataset.plan,
        &dataset.workload,
        semester,
    )
}
