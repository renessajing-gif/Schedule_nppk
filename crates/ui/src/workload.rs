use crate::{shell::App, state::Project, theme::*};
use chrono::NaiveDate;
use eframe::egui::{self, RichText};
use schedule_application::workload::{self, TeacherLink};
use schedule_domain::{
    catalogs::*,
    schedule::*,
    workload::{Assignment, LoadBook},
};
use std::collections::BTreeMap;

impl App {
    fn manual_targets(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let before = self.project.clone();
        egui::Grid::new("workload_table")
            .num_columns(4)
            .spacing([45.0, 16.0])
            .striped(true)
            .show(ui, |ui| {
                for title in [
                    "Дисциплина",
                    "Пар в неделю",
                    "В расписании группы",
                    "Осталось",
                ] {
                    ui.label(RichText::new(title).color(MUTED));
                }
                ui.end_row();
                let rows: Vec<_> = self
                    .project
                    .catalogs
                    .disciplines
                    .iter()
                    .map(|(id, d)| (*id, d.name.clone()))
                    .collect();
                for (id, name) in rows {
                    ui.label(name);
                    let count = self.project.count(self.group, self.week(), Some(id));
                    let target = self.project.targets.entry(id).or_insert(0);
                    changed |= ui.add(egui::DragValue::new(target).range(0..=18)).changed();
                    ui.label(count.to_string());
                    ui.label((usize::from(*target).saturating_sub(count)).to_string());
                    ui.end_row();
                }
            });
        if changed {
            self.undo.push(before);
            self.redo.clear();
            self.persist();
        }
    }
}

#[derive(Default)]
pub struct WorkloadUi {
    semester: u8,
    vacancies: bool,
    assigned: Option<String>,
    preview: Option<Preview>,
    edit: Option<(usize, Assignment, Assignment)>,
}
impl WorkloadUi {
    pub fn dialog_open(&self) -> bool {
        self.preview.is_some() || self.edit.is_some()
    }
}
struct Preview {
    book: LoadBook,
    links: BTreeMap<String, TeacherLink>,
    duplicates: BTreeMap<(Id, Id), bool>,
    starts: [String; 2],
    baseline: Vec<u8>,
    extend: bool,
    error: Option<String>,
}
fn full_name(c: &Catalogs, id: Id) -> &str {
    c.teacher_details
        .get(&id)
        .map(|d| d.full_name.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| &c.teachers[&id])
}
fn date(d: NaiveDate) -> String {
    d.format("%d.%m.%Y").to_string()
}
impl Preview {
    fn new(project: &Project, book: LoadBook) -> Self {
        let starts = [1, 2].map(|term| {
            project
                .assignments
                .iter()
                .find(|a| a.year == book.year && a.semester == term)
                .map(|a| date(a.start))
                .unwrap_or_else(|| {
                    if term == 1 {
                        format!("01.09.{}", book.year)
                    } else {
                        format!("11.01.{}", book.year + 1)
                    }
                })
        });
        let links = workload::teachers(&project.catalogs, &book);
        let duplicates = links
            .iter()
            .filter(|(_, l)| **l == TeacherLink::Ambiguous)
            .filter_map(|(name, _)| workload::possible_duplicate(&project.catalogs, name))
            .filter(|&(_, full)| {
                !project.teacher_in_schedule(full)
                    && !project.assignments.iter().any(|a| a.teacher == Some(full))
            })
            .map(|pair| (pair, false))
            .collect();
        Self {
            links,
            duplicates,
            book,
            starts,
            baseline: serde_json::to_vec(&project.catalogs).unwrap_or_default(),
            extend: true,
            error: None,
        }
    }
    fn confirm_duplicate(&mut self, c: &Catalogs, short: Id, full: Id, checked: bool) {
        self.duplicates.insert((short, full), checked);
        for (name, link) in &mut self.links {
            if workload::possible_duplicate(c, name) == Some((short, full)) {
                *link = if checked {
                    TeacherLink::Existing(short)
                } else {
                    TeacherLink::Ambiguous
                };
            }
        }
    }
    fn candidate(&self, project: &Project) -> Result<Project, String> {
        let [first, second] = self.starts.each_ref().map(|s| {
            NaiveDate::parse_from_str(s.trim(), "%d.%m.%Y")
                .map_err(|_| "Укажите даты в формате ДД.ММ.ГГГГ")
        });
        let mut p = project.clone();
        for (&(short, full), &confirmed) in &self.duplicates {
            if !confirmed {
                continue;
            }
            if p.teacher_in_schedule(full) || p.assignments.iter().any(|a| a.teacher == Some(full))
            {
                return Err("На полной карточке уже есть занятия или нагрузка. Проверьте совпадение вручную.".into());
            }
            // Оставляем идентификатор, на который уже записаны часы и пары.
            let c = &mut p.catalogs;
            let details = c
                .teacher_details
                .remove(&full)
                .ok_or("Карточка сотрудника изменилась")?;
            c.teacher_details.insert(short, details);
            c.teachers.remove(&full);
            for d in c.departments.values_mut().filter(|d| d.head == Some(full)) {
                d.head = Some(short);
            }
            for r in c.rooms.values_mut().filter(|r| r.manager == Some(full)) {
                r.manager = Some(short);
            }
            if let Some(room) = c.preferred_rooms.remove(&full) {
                if c.preferred_rooms
                    .insert(short, room)
                    .is_some_and(|old| old != room)
                {
                    return Err(
                        "У карточек разные приоритетные аудитории. Проверьте совпадение вручную."
                            .into(),
                    );
                }
            }
        }
        workload::merge(
            &mut p.catalogs,
            &mut p.assignments,
            &self.book,
            &self.links,
            [first?, second?],
        )?;
        if self.extend {
            for a in p.assignments.iter().filter(|a| a.year == self.book.year) {
                p.settings.start = p.settings.start.min(a.start);
                p.settings.end = p.settings.end.max(a.end);
            }
        }
        p.ensure_term(chrono::Local::now().date_naive());
        Ok(p)
    }
    fn show(&mut self, ctx: &egui::Context, project: &Project) -> (bool, bool) {
        let c = &project.catalogs;
        let mut cancel = false;
        let mut apply = false;
        let vacancies = self
            .book
            .rows
            .iter()
            .filter(|r| r.teacher.is_empty())
            .count();
        let groups = self
            .book
            .rows
            .iter()
            .map(|r| &r.group)
            .collect::<std::collections::BTreeSet<_>>();
        let subjects = self
            .book
            .rows
            .iter()
            .map(|r| &r.discipline)
            .collect::<std::collections::BTreeSet<_>>();
        let summary = format!(
            "Групп: {}  ·  Дисциплин: {}  ·  Назначений: {}  ·  Вакансий: {vacancies}",
            groups.len(),
            subjects.len(),
            self.book.rows.len() - vacancies
        );
        let hint = "Проверьте даты: их нет в Excel. Окончание рассчитано без учёта каникул.";
        let defaults = concat!(
            "Новые группы, дисциплины и кабинеты будут добавлены. Для новых групп: ",
            "1 курс, очно, база 9 классов, специальность не указана. ",
            "Повторный импорт обновит нагрузку по этим группам и дисциплинам за указанный год."
        );
        egui::Modal::new(egui::Id::new("load_import")).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 80.).min(760.));
            ui.heading(format!(
                "Импорт нагрузки · {}–{}",
                self.book.year,
                self.book.year + 1
            ));
            ui.label(summary);
            ui.horizontal_wrapped(|ui| {
                for (i, start) in self.starts.iter_mut().enumerate() {
                    ui.label(format!("Начало {} семестра", i + 1));
                    ui.add(egui::TextEdit::singleline(start).desired_width(98.));
                }
            });
            ui.label(RichText::new(hint).small().color(MUTED));
            ui.checkbox(
                &mut self.extend,
                "Расширить учебный период расписания до границ нагрузки",
            );
            egui::ScrollArea::vertical()
                .max_height((ctx.screen_rect().height() - 355.).max(96.))
                .show(ui, |ui| {
                    if !self.book.skipped.is_empty() {
                        ui.label(format!(
                            "Не распознаны листы: {}",
                            self.book.skipped.join(", ")
                        ));
                    }
                    ui.label(defaults);
                    if self.book.rows.iter().any(|r| r.subgroup != Subgroup::Whole) {
                        ui.label("Преподаватели через «/» назначены подгруппам 1 и 2 в порядке записи.");
                    }
                    if vacancies > 0 {
                        ui.label("Если колонка преподавателя пуста, строка остаётся вакансией. Пометки в графах «Бюджет» и «Внебюджет» не назначают преподавателя.");
                    }
                    ui.separator();
                    ui.strong("Преподаватель в Excel → запись в справочнике");
                    if !self.duplicates.is_empty() {
                        ui.label("Возможные дубли. Если это один человек, отметьте объединение. Часы и расписание сохранятся, а полное ФИО и кафедра дополнят краткую запись.");
                        for ((short,full),mut checked) in self.duplicates.clone() {
                            let title = format!("Объединить: {} и {}",full_name(c,short),full_name(c,full));
                            if ui.checkbox(&mut checked,title).changed() {
                                self.confirm_duplicate(c,short,full,checked);
                            }
                        }
                    }
                    let matched = self.links.values().filter(|l| matches!(l, TeacherLink::Existing(_))).count();
                    let ambiguous = self.links.values().filter(|l| matches!(l, TeacherLink::Ambiguous)).count();
                    ui.label(format!("Совпадений со справочником: {matched} · Требуют выбора: {ambiguous}"));
                    if ambiguous > 0 {
                        ui.colored_label(egui::Color32::DARK_RED, "Уточните однофамильцев в списке. Отдельную запись создавайте только для другого человека.");
                    }
                    let additions = self.links.values().filter_map(|l| match l {
                        TeacherLink::New(n) => Some(n.clone()),
                        _ => None,
                    }).collect::<std::collections::BTreeSet<_>>();
                    let removed = self.duplicates.iter().filter_map(|(&(_,id),&yes)|yes.then_some(id)).collect();
                    for (name, link) in &mut self.links {
                        teacher_selector(ui, c, name, link, &additions,&removed);
                    }
                });
            if let Some(e) = &self.error {
                ui.colored_label(egui::Color32::DARK_RED, e);
            }
            ui.horizontal(|ui| {
                cancel = ui.button("Отмена").clicked();
                let ready = !self.links.values().any(|link| *link == TeacherLink::Ambiguous);
                ui.add_enabled_ui(ready, |ui| {
                    apply = primary(ui, "Подтвердить импорт", 195.).clicked();
                });
            });
        });
        (cancel, apply)
    }
}

fn teacher_selector(
    ui: &mut egui::Ui,
    c: &Catalogs,
    name: &str,
    link: &mut TeacherLink,
    additions: &std::collections::BTreeSet<String>,
    removed: &std::collections::BTreeSet<Id>,
) {
    ui.horizontal(|ui| {
        ui.add_sized([185., 26.], egui::Label::new(name).truncate());
        let title = match &*link {
            TeacherLink::New(n) => format!("Добавить: {n}"),
            TeacherLink::Existing(id) => full_name(c, *id).into(),
            TeacherLink::Ambiguous => "Уточните фамилию и инициалы".into(),
        };
        egui::ComboBox::from_id_salt(("match", name))
            .width(350.)
            .selected_text(title)
            .show_ui(ui, |ui| {
                let matches = workload::teacher_matches(c, name);
                let mut book_match = false;
                for alias in additions
                    .iter()
                    .filter(|s| workload::name_variants(s, name))
                {
                    ui.selectable_value(
                        link,
                        TeacherLink::New(alias.clone()),
                        format!("Из этой книги: {alias}"),
                    );
                    book_match = true;
                }
                if matches.is_empty() && !book_match {
                    ui.selectable_value(
                        link,
                        TeacherLink::New(name.into()),
                        format!("Добавить: {name}"),
                    );
                }
                let mut ids: Vec<_> = c
                    .teachers
                    .keys()
                    .copied()
                    .filter(|id| !removed.contains(id))
                    .collect();
                ids.sort_by_cached_key(|id| {
                    (
                        !matches.contains(id),
                        !workload::same_surname(name, full_name(c, *id)),
                        normalized(full_name(c, *id)),
                    )
                });
                for id in ids {
                    ui.selectable_value(link, TeacherLink::Existing(id), full_name(c, id));
                }
            });
    });
}

impl App {
    pub fn workload_tools(&mut self, ui: &mut egui::Ui) {
        if primary(ui, "Импорт Excel", 135.).clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Книга нагрузки", &["xlsx", "xls", "xlsb", "xlsm"])
                .pick_file()
            {
                match schedule_documents::workload_excel::read(&path) {
                    Ok(book) => self.workload.preview = Some(Preview::new(&self.project, book)),
                    Err(e) => self.modal = Some(format!("Не удалось прочитать нагрузку: {e}")),
                }
            }
        }
        for (i, s) in ["Оба семестра", "I семестр", "II семестр"]
            .iter()
            .enumerate()
        {
            ui.selectable_value(&mut self.workload.semester, i as u8, *s);
        }
        let label = if self.workload.vacancies {
            "К общей нагрузке"
        } else {
            "Показать вакансии"
        };
        if ui.button(label).clicked() {
            self.workload.vacancies = !self.workload.vacancies;
            self.workload.assigned = None;
            self.filter.clear();
        }
    }
    pub fn workload_windows(&mut self, ctx: &egui::Context) {
        if let Some(mut w) = self.workload.preview.take() {
            if serde_json::to_vec(&self.project.catalogs).ok().as_ref() != Some(&w.baseline) {
                self.modal = Some("Справочники изменились. Откройте импорт заново.".into());
                return;
            }
            let (cancel, apply) = w.show(ctx, &self.project);
            if apply {
                match w
                    .candidate(&self.project)
                    .and_then(|p| self.commit_candidate(p))
                {
                    Ok(()) => {
                        self.filter.clear();
                        self.workload = WorkloadUi::default();
                        self.modal = Some(format!(
                            "Импорт завершён. Обработано строк: {}. Для отмены нажмите Ctrl+Z.",
                            w.book.rows.len()
                        ));
                        return;
                    }
                    Err(e) => w.error = Some(e),
                }
            }
            if !cancel {
                self.workload.preview = Some(w);
            }
        }
        if let Some((index, original, mut a)) = self.workload.edit.take() {
            let c = &self.project.catalogs;
            if self.project.assignments.get(index) != Some(&original) {
                return;
            }
            let mut close = false;
            let mut save = false;
            egui::Modal::new(egui::Id::new("load_edit")).show(ctx, |ui| {
                ui.set_width(490.);
                ui.heading(format!(
                    "{} · {} · {} семестр",
                    c.groups[&a.group].code, c.disciplines[&a.discipline].name, a.semester
                ));
                ui.label(format!(
                    "{} – {}   ·   {} ч   ·   {} нед.",
                    date(a.start),
                    date(a.end),
                    a.hours,
                    a.weeks
                ));
                if !a.ranked_rooms(c).is_empty() {
                    ui.label(format!("Приоритеты кабинетов: {}", room_list(c, &a)));
                }
                ui.horizontal(|ui| {
                    ui.label("Преподаватель");
                    egui::ComboBox::from_id_salt("load_teacher")
                        .width(330.)
                        .selected_text(a.teacher.map(|id| full_name(c, id)).unwrap_or("Вакансия"))
                        .show_ui(ui, |ui| {
                            if a.from_vacancy {
                                ui.selectable_value(&mut a.teacher, None, "Вакансия");
                            }
                            let mut ids: Vec<_> = c.teachers.keys().copied().collect();
                            ids.sort_by_cached_key(|&id| normalized(full_name(c, id)));
                            for id in ids {
                                ui.selectable_value(&mut a.teacher, Some(id), full_name(c, id));
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Подгруппа");
                    for (s, label) in [
                        (Subgroup::Whole, "Вся группа"),
                        (Subgroup::One, "1"),
                        (Subgroup::Two, "2"),
                    ] {
                        ui.selectable_value(&mut a.subgroup, s, label);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Тип занятия");
                    ui.text_edit_singleline(&mut a.lesson_type);
                });
                ui.checkbox(&mut a.combined, "С другими дисциплинами");
                ui.checkbox(&mut a.practice, "Практика");
                ui.checkbox(&mut a.current_week_only, "Только в текущую неделю");
                ui.horizontal(|ui| {
                    close = ui.button("Отмена").clicked();
                    let vacant = original.teacher.is_none();
                    ui.add_enabled_ui(!vacant || a.teacher.is_some(), |ui| {
                        save = primary(
                            ui,
                            if vacant {
                                "Назначить"
                            } else {
                                "Сохранить"
                            },
                            130.,
                        )
                        .clicked();
                    });
                });
            });
            if save {
                let mut p = self.project.clone();
                let assigned = a.teacher.filter(|_| original.teacher.is_none());
                let hours = a.hours;
                p.assignments[index] = a;
                if let Err(e) = self.commit_candidate(p) {
                    self.modal = Some(e);
                } else if let Some(teacher) = assigned {
                    self.workload.assigned = Some(format!(
                        "{}: назначено {hours} ч. Строка перенесена в общую нагрузку.",
                        self.project.catalogs.teachers[&teacher]
                    ));
                }
            } else if !close {
                self.workload.edit = Some((index, original, a));
            }
        }
    }
}

const COLS: [(&str, f32); 19] = [
    ("Преподаватель", 140.),
    ("Группа", 70.),
    ("Семестр", 74.),
    ("П/г", 44.),
    ("Дисциплина", 235.),
    ("Аудитория", 92.),
    ("Тип аудитории", 155.),
    ("Всего, час.", 90.),
    ("План в 2 нед., час.", 134.),
    ("Факт в 2 нед., час.", 134.),
    ("Начало", 98.),
    ("Окончание", 98.),
    ("С другими дисциплинами", 180.),
    ("Практика", 85.),
    ("Только в текущую неделю", 186.),
    ("Тип занятия", 110.),
    ("Недель", 72.),
    ("Часов в неделю", 120.),
    ("Приоритеты кабинетов", 260.),
];
fn hours(v: f64) -> String {
    format!("{v:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}
fn yes(v: bool) -> String {
    if v { "Да" } else { "Нет" }.into()
}
fn cells(p: &Project, a: &Assignment) -> [String; 19] {
    let c = &p.catalogs;
    let room = a.ranked_rooms(c).first().map(|(_, id)| &c.rooms[id]);
    let fact: usize = p
        .lessons_for(a.term())
        .iter()
        .filter(|l| a.matches(l))
        .map(|l| if l.weeks == Weeks::Both { 4 } else { 2 })
        .sum();
    let weekly = f64::from(a.hours) / f64::from(a.weeks);
    [
        a.teacher
            .map(|id| c.teachers[&id].clone())
            .unwrap_or_else(|| "Вакансия".into()),
        c.groups[&a.group].code.clone(),
        a.semester.to_string(),
        match a.subgroup {
            Subgroup::Whole => "0",
            Subgroup::One => "1",
            Subgroup::Two => "2",
        }
        .into(),
        c.disciplines[&a.discipline].name.clone(),
        room.map(|r| r.number.clone()).unwrap_or_default(),
        room.map(|r| r.kind.clone()).unwrap_or_default(),
        a.hours.to_string(),
        hours(2. * weekly),
        fact.to_string(),
        date(a.start),
        date(a.end),
        yes(a.combined),
        yes(a.practice),
        yes(a.current_week_only),
        a.lesson_type.clone(),
        a.weeks.to_string(),
        hours(weekly),
        room_list(c, a),
    ]
}
fn room_list(c: &Catalogs, a: &Assignment) -> String {
    a.ranked_rooms(c)
        .iter()
        .map(|(n, id)| format!("{n}: {}", c.rooms[id].number))
        .collect::<Vec<_>>()
        .join("  ·  ")
}
fn paint_row(ui: &mut egui::Ui, data: &[&str], index: Option<usize>) -> bool {
    let width: f32 = COLS.iter().map(|(_, w)| w).sum();
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width, if index.is_none() { 34. } else { 27. }),
        if index.is_some() {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let bg = match index {
        None => TINT,
        Some(_) if response.hovered() => egui::Color32::from_rgb(220, 234, 255),
        Some(i) if i % 2 == 0 => egui::Color32::WHITE,
        _ => BG,
    };
    ui.painter().rect_filled(rect, 0., bg);
    let mut x = rect.left();
    for ((_, w), text) in COLS.iter().zip(data) {
        let cell =
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(*w, rect.height()));
        if ui.is_rect_visible(cell) {
            let painter = ui.painter().with_clip_rect(cell.shrink(2.));
            let bounds = painter.text(
                cell.left_center() + egui::vec2(7., 0.),
                egui::Align2::LEFT_CENTER,
                *text,
                egui::FontId::proportional(13.),
                if index.is_none() { BLUE } else { INK },
            );
            if bounds.width() > w - 9. && ui.rect_contains_pointer(cell) {
                response.clone().on_hover_text(*text);
            }
            ui.painter().vline(
                cell.right(),
                cell.y_range(),
                egui::Stroke::new(1.0_f32, LINE),
            );
        }
        x += w;
    }
    if index.is_some() {
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    } else {
        false
    }
}
impl App {
    pub fn workload_table(&mut self, ui: &mut egui::Ui) {
        let query = normalized(&self.filter);
        let c = &self.project.catalogs;
        let mut rows: Vec<_> = self
            .project
            .assignments
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                (self.workload.semester == 0 || a.semester == self.workload.semester)
                    && self.workload.vacancies == a.teacher.is_none()
                    && (query.is_empty()
                        || normalized(&cells(&self.project, a).join(" ")).contains(&query)
                        || a.teacher
                            .is_some_and(|id| normalized(full_name(c, id)).contains(&query)))
            })
            .collect();
        rows.sort_by_key(|(_, a)| {
            (
                &c.groups[&a.group].code,
                a.year,
                a.semester,
                a.from_vacancy,
                &c.disciplines[&a.discipline].name,
            )
        });
        let summary = if self.workload.vacancies {
            let hours: u64 = rows.iter().map(|(_, a)| u64::from(a.hours)).sum();
            format!(
                "Вакансий: {} · {hours} ч · Нажмите строку, чтобы назначить преподавателя",
                rows.len()
            )
        } else {
            format!("Назначений: {} · Для изменения нажмите строку · Факт — по двум типовым неделям семестра", rows.len())
        };
        ui.label(RichText::new(summary).small().color(MUTED));
        if let Some(message) = &self.workload.assigned {
            ui.colored_label(GREEN, message);
        }
        egui::ScrollArea::horizontal()
            .id_salt(("load_x", self.workload.vacancies))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                paint_row(ui, &COLS.map(|(s, _)| s), None);
                if !rows.is_empty() {
                    egui::ScrollArea::vertical()
                        .id_salt(("load_y", self.workload.vacancies, self.workload.semester))
                        .max_height((ui.available_height() - 15.).max(80.))
                        .show_rows(ui, 27., rows.len(), |ui, range| {
                            for pos in range {
                                let (i, a) = rows[pos];
                                let values = cells(&self.project, a);
                                if paint_row(ui, &values.each_ref().map(String::as_str), Some(pos))
                                {
                                    self.workload.edit = Some((i, a.clone(), a.clone()));
                                }
                            }
                        });
                }
            });
        if self.project.assignments.is_empty() {
            ui.label("Выберите «Импорт Excel», чтобы загрузить книгу учебной нагрузки.");
            if !self.project.catalogs.disciplines.is_empty() {
                ui.collapsing(
                    "Недельные ориентиры вручную",
                    |ui| {
                        egui::ScrollArea::both().show(ui, |ui| self.manual_targets(ui));
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_requires_consent_and_preserves_schedule_and_department() {
        let mut p = Project::demo();
        p.catalogs.departments.insert(
            1,
            Department {
                name: "Кафедра".into(),
                head: Some(22),
            },
        );
        p.catalogs.teachers.insert(22, "Иванов И.И.".into());
        p.catalogs.teacher_details.insert(
            22,
            TeacherDetails {
                full_name: "Иванов Иван Иванович".into(),
                department: 1,
                position: "Преподаватель".into(),
                note: "Заметка".into(),
            },
        );
        let book = LoadBook {
            year: 2026,
            skipped: vec![],
            rows: vec![schedule_domain::workload::LoadInput {
                group: "100/1".into(),
                subgroup: Subgroup::Whole,
                discipline: "Математика".into(),
                teacher: "Иванов И.И.".into(),
                semester: 1,
                weeks: 16,
                hours: 32,
                rooms: vec![],
            }],
        };
        let mut preview = Preview::new(&p, book);
        assert_eq!(preview.duplicates.get(&(1, 22)), Some(&false));
        assert!(preview.candidate(&p).is_err());
        preview.confirm_duplicate(&p.catalogs, 1, 22, true);
        let merged = preview.candidate(&p).unwrap();
        assert_eq!(merged.catalogs.departments[&1].head, Some(1));
        assert_eq!(merged.catalogs.teacher_details[&1].note, "Заметка");
        assert!(!merged.catalogs.teachers.contains_key(&22));
        assert_eq!(merged.assignments[0].teacher, Some(1));
        assert_eq!(merged.lessons, p.lessons);
        assert!(merged.issues().is_empty());
        assert!(p.catalogs.teachers.contains_key(&22));
    }

    #[test]
    #[ignore = "Проверка предпросмотра на копии проекта из SCHEDULE_LEGACY_TEST"]
    fn preview_existing_books_twice() {
        let file = std::path::PathBuf::from(std::env::var_os("SCHEDULE_LEGACY_TEST").unwrap());
        let mut p = Project::load(&file).unwrap();
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let original = p.lessons.clone();
        let original_issues = p
            .issues()
            .into_iter()
            .map(|i| (i.code, i.lessons))
            .collect::<Vec<_>>();
        let before = p.catalogs.teachers.len();
        let mut confirmed = 0;
        for pass in 0..2 {
            for name in [
                "нагрузка_общеобразовательный цикл 2026-2027.xlsx",
                "нагрузка 2026-2027_для Морозова.xlsx",
            ] {
                let book = schedule_documents::workload_excel::read(&directory.join(name)).unwrap();
                let mut preview = Preview::new(&p, book);
                if pass > 0 {
                    assert!(preview.duplicates.is_empty());
                }
                for (short, full) in preview.duplicates.clone().into_keys() {
                    preview.confirm_duplicate(&p.catalogs, short, full, true);
                    confirmed += 1;
                }
                p = preview.candidate(&p).unwrap();
                assert_eq!(
                    p.issues()
                        .into_iter()
                        .map(|i| (i.code, i.lessons))
                        .collect::<Vec<_>>(),
                    original_issues
                );
            }
            assert_eq!(p.catalogs.teachers.len(), before - confirmed);
            assert_eq!(p.lessons, original);
            assert_eq!(p.catalogs.rooms.len(), 32);
            assert_eq!(p.assignments.len(), 519);
            assert_eq!(p.active_term, Some((2026, 2)));
            p = Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap();
        }
        println!(
            "Объединено: {confirmed}; преподавателей: {}",
            p.catalogs.teachers.len()
        );
    }
}
