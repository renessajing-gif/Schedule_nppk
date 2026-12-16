use crate::{
    shell::{App, Tab},
    state::Project,
    theme::*,
};
use eframe::egui::{self, Color32, RichText};
use schedule_domain::catalogs::Category;
impl App {
    pub fn other_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        match self.tab {
            Tab::Settings => self.settings(ui, ctx),
            Tab::Reports => self.report_page(ui),
            Tab::Catalogs => {
                if self.catalog_kind == 5 {
                    self.workload_table(ui);
                    return;
                }
                egui::ScrollArea::both()
                    .id_salt(("catalog", self.catalog_kind))
                    .show(ui, |ui| {
                        let query = self.filter.to_lowercase();
                        if self.catalog_kind == 4 {
                            let groups: Vec<_> = self
                                .project
                                .catalogs
                                .groups
                                .iter()
                                .filter(|(_, g)| g.code.to_lowercase().contains(&query))
                                .map(|(id, g)| (*id, g.clone()))
                                .collect();
                            for (id, g) in groups {
                                egui::Frame::NONE
                                    .fill(Color32::WHITE)
                                    .stroke(egui::Stroke::new(1.0_f32, LINE))
                                    .corner_radius(8)
                                    .inner_margin(20)
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    RichText::new(format!("Группа {}", g.code))
                                                        .size(20.0)
                                                        .strong(),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                            "{} курс · очная форма · {} из {} пар на неделе {}",
                                            g.track.course,
                                            self.project.count(id, self.week(), None),
                                            self.project.weekly_limit(id),
                                            self.week()
                                        ))
                                                    .color(MUTED),
                                                );
                                            });
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if primary(ui, "Открыть расписание", 180.0)
                                                        .clicked()
                                                    {
                                                        self.group = id;
                                                        self.editor = None;
                                                        self.tab = Tab::Schedule;
                                                    }
                                                },
                                            );
                                        });
                                    });
                                ui.add_space(12.0);
                            }
                            return;
                        }
                        let rows: Vec<Vec<String>> = match self.catalog_kind {
                            0 => self
                                .project
                                .catalogs
                                .teachers
                                .iter()
                                .map(|(id, name)| {
                                    let details = self.project.catalogs.teacher_details.get(id);
                                    vec![
                                        details
                                            .map(|d| d.full_name.clone())
                                            .unwrap_or_else(|| name.clone()),
                                        details
                                            .and_then(|d| {
                                                self.project.catalogs.departments.get(&d.department)
                                            })
                                            .map(|d| d.name.clone())
                                            .unwrap_or_default(),
                                        details.map(|d| d.position.clone()).unwrap_or_default(),
                                    ]
                                })
                                .collect(),
                            3 => self
                                .project
                                .catalogs
                                .departments
                                .values()
                                .map(|d| {
                                    vec![
                                        d.name.clone(),
                                        d.head
                                            .and_then(|id| {
                                                self.project
                                                    .catalogs
                                                    .teacher_details
                                                    .get(&id)
                                                    .map(|t| t.full_name.clone())
                                                    .or_else(|| {
                                                        self.project
                                                            .catalogs
                                                            .teachers
                                                            .get(&id)
                                                            .cloned()
                                                    })
                                            })
                                            .unwrap_or_default(),
                                    ]
                                })
                                .collect(),
                            1 => self
                                .project
                                .catalogs
                                .disciplines
                                .values()
                                .map(|d| {
                                    vec![
                                        d.name.clone(),
                                        if d.category == Category::General {
                                            "Общая"
                                        } else {
                                            "Профильная"
                                        }
                                        .into(),
                                        if d.remote_allowed {
                                            "Дистанционно разрешено"
                                        } else {
                                            "Только очно"
                                        }
                                        .into(),
                                    ]
                                })
                                .collect(),
                            _ => self
                                .project
                                .catalogs
                                .rooms
                                .iter()
                                .map(|(id, r)| {
                                    vec![
                                        r.number.clone(),
                                        r.building.clone(),
                                        r.kind.clone(),
                                        self.project.room_claims(*id),
                                    ]
                                })
                                .collect(),
                        };
                        egui::Grid::new("catalog_rows")
                            .spacing([50.0, 18.0])
                            .striped(true)
                            .show(ui, |ui| {
                                let headers: &[&str] = match self.catalog_kind {
                                    0 => &["ФИО", "Кафедра", "Должность"],
                                    1 => &["Дисциплина", "Категория", "Формат"],
                                    3 => &["Кафедра", "Руководитель"],
                                    _ => {
                                        &["Аудитория", "Корпус", "Тип", "Приоритеты преподавателей"]
                                    }
                                };
                                for header in headers {
                                    ui.label(RichText::new(*header).strong());
                                }
                                ui.end_row();
                                for row in rows
                                    .iter()
                                    .filter(|row| row.join(" ").to_lowercase().contains(&query))
                                {
                                    for value in row {
                                        ui.label(value);
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            }
            Tab::Schedule => {}
        }
    }
    pub fn project_data_settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::Frame::NONE.fill(Color32::WHITE).corner_radius(8).inner_margin(24).show(ui,|ui|{
   ui.set_min_width(ui.available_width().min(600.0));ui.label(RichText::new("Данные проекта").size(18.0).strong());ui.label("Занятия сохраняются автоматически после каждой правки. Можно перенести проект на другой компьютер.");
   ui.horizontal(|ui|{
    if ui.button("Сохранить копию…").clicked(){if let Some(path)=rfd::FileDialog::new().add_filter("Проект расписания",&["json"]).set_file_name("Расписание-демонстрация.json").save_file(){match self.project.save(&path){Ok(())=>self.modal=Some("Копия проекта сохранена".into()),Err(e)=>self.modal=Some(format!("Не удалось сохранить копию: {e}"))}}}
    if ui.button("Открыть проект…").clicked(){if self.dirty{self.modal=Some("Сначала сохраните текущие изменения (Ctrl+S) или сохраните отдельную копию проекта.".into());}else if let Some(path)=rfd::FileDialog::new().add_filter("Проект расписания",&["json"]).pick_file(){match Project::load(&path){Ok(project)=>{self.snapshot();self.project=project;self.reset_week();self.settings_draft=None;self.group= *self.project.catalogs.groups.keys().next().unwrap_or(&1);self.editor=None;self.save_blocked=false;self.reload_logo(ctx);self.persist();},Err(e)=>self.modal=Some(format!("Не удалось открыть проект: {e}"))}}}
   });
   ui.label(RichText::new("Данные хранятся локально.").small().color(MUTED));
  });
    }
    pub fn print(&mut self) {
        self.print_open = true;
    }
    pub fn print_options(&mut self, ctx: &egui::Context) {
        if !self.project.catalogs.groups.contains_key(&self.group) {
            self.print_open = false;
            return;
        }
        if !self.print_open {
            return;
        }
        egui::Modal::new(egui::Id::new("pdf_export")).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 60.0).min(460.0));
            ui.heading("Экспорт расписания в PDF");
            let (start,end) = self.project.schedule_dates();
            if let Some(term) = self.project.active_term {ui.label(crate::terms::label(term));}
            let overloaded = !schedule_domain::validation::daily_limits(
                &self.project.lessons, &[], self.project.settings.max_per_day
            ).is_empty();
            if overloaded {
                ui.colored_label(Color32::DARK_RED, "В сетке есть дни с превышением лимита. Перед печатью перенесите пары или выберите «Автосоставление → Пересоставить».");
            }
            let special_gym = self.project.special.uses_gym(&self.project.catalogs);
            let gym_conflict = self.project.has_gym_conflict(&self.project.lessons) || special_gym;
            if special_gym {
                ui.colored_label(Color32::DARK_RED, "Уберите С/З из нулевых часов перед печатью.");
            } else if gym_conflict {
                ui.colored_label(Color32::DARK_RED, "Физкультура и учебный модуль ФК должны быть только в С/З, остальные дисциплины — в других кабинетах. Смените кабинет или пересоставьте расписание.");
            }
            let teachers = &self.project.catalogs.teachers;
            if teachers.is_empty() {
                self.print_week = false;
            }
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.print_week, false, "Группы · день");
                ui.add_enabled_ui(!teachers.is_empty(), |ui| {
                    ui.selectable_value(&mut self.print_week, true, "Преподаватель · неделя");
                });
            });
            ui.separator();
            if self.print_week {
                if !self
                    .print_teacher
                    .is_some_and(|id| teachers.contains_key(&id))
                {
                    self.print_teacher = teachers.keys().next().copied();
                }
                let mut sorted: Vec<_> = teachers.iter().collect();
                sorted.sort_by_key(|(_, name)| name.to_lowercase());
                egui::ComboBox::from_id_salt("print_teacher")
                    .width(320.)
                    .selected_text(
                        self.print_teacher
                            .and_then(|id| teachers.get(&id))
                            .map_or("Выберите преподавателя", String::as_str),
                    )
                    .show_ui(ui, |ui| {
                        for (&id, name) in sorted {
                            ui.selectable_value(&mut self.print_teacher, Some(id), name);
                        }
                    });
                let end = self.monday()
                    + chrono::Duration::days(i64::from(self.project.settings.weekdays - 1));
                ui.label(format!(
                    "{} — {} · Неделя {}",
                    self.monday().format("%d.%m.%Y"),
                    end.format("%d.%m.%Y"),
                    self.week()
                ));
                ui.label("По дням · группы и подгруппы · аудитории · нулевые часы");
            } else {
                ui.label("Альбомный A4 · 7 групп на странице · аудитория справа от занятия");
                ui.add_space(10.0);
                egui::ComboBox::from_id_salt("print_day")
                    .selected_text(crate::grid::DAYS[usize::from(self.day - 1)])
                    .show_ui(ui, |ui| {
                        for (i, name) in crate::grid::DAYS
                            .iter()
                            .take(self.project.settings.weekdays as usize)
                            .enumerate()
                        {
                            ui.selectable_value(&mut self.day, i as u8 + 1, *name);
                        }
                    });
                let date = self.monday() + chrono::Duration::days(i64::from(self.day - 1));
                ui.label(format!(
                    "{} · Неделя {}",
                    date.format("%d.%m.%Y"),
                    self.week()
                ));
                ui.radio_value(&mut self.print_all, true, "Все группы");
                ui.radio_value(
                    &mut self.print_all,
                    false,
                    format!(
                        "Только группа {}",
                        self.project.catalogs.groups[&self.group].code
                    ),
                );
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui.button("Отмена").clicked() {
                    self.print_open = false;
                }
                if ui.add_enabled_ui(!overloaded && !gym_conflict, |ui| primary(ui, "Сохранить PDF…", 180.0).clicked()).inner {
                    let date = self.monday() + chrono::Duration::days(i64::from(self.day - 1));
                    if !self.print_week
                        && (date < start || date > end)
                    {
                        self.modal = Some("Дата вне учебного периода".into());
                        self.print_open = false;
                        return;
                    }
                    let filename = if self.print_week {
                        let Some(name) = self
                            .print_teacher
                            .and_then(|id| self.project.catalogs.teachers.get(&id))
                        else {
                            return;
                        };
                        format!(
                            "{} — неделя {}.pdf",
                            name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_"),
                            self.monday().format("%d_%m_%Y")
                        )
                    } else {
                        format!("{}.pdf", date.format("%d_%m_%Y"))
                    };
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("PDF", &["pdf"])
                        .set_file_name(filename)
                        .save_file()
                    {
                        let result = if self.print_week {
                            let request = schedule_documents::pdf::TeacherWeek {
                                teacher: self.print_teacher.unwrap(),
                                monday: self.monday(),
                                week: self.week(),
                                weekdays: self.project.settings.weekdays,
                                start, end,
                            };
                            schedule_documents::pdf::save_teacher_week(
                                &self.project.special,
                                &self.project.catalogs,
                                &self.project.lessons,
                                &request,
                                &path,
                            )
                        } else {
                            let request = schedule_documents::pdf::DailyRequest {
                                day: self.day,
                                week: self.week(),
                                date_label: date.format("%d.%m.%Y").to_string(),
                                groups: if self.print_all {
                                    self.project.catalogs.groups.keys().copied().collect()
                                } else {
                                    vec![self.group]
                                },
                            };
                            schedule_documents::pdf::save_daily_with_hours(
                                &self.project.special,
                                &self.project.catalogs,
                                &self.project.lessons,
                                &request,
                                &path,
                            )
                        };
                        match result {
                            Ok(()) => {
                                self.modal = Some(format!("PDF сохранён: {}", path.display()));
                                self.print_open = false;
                            }
                            Err(e) => {
                                self.modal = Some(format!("Не удалось сохранить PDF: {e}"));
                                self.print_open = false;
                            }
                        }
                    }
                }
            });
        });
    }
}
