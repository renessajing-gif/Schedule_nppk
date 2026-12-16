use crate::{grid::place_label, shell::App, theme::*};
use eframe::egui::{self, Color32, RichText};
use schedule_domain::{schedule::*, validation::Severity};
impl App {
    pub fn editor_panel(&mut self, ctx: &egui::Context, bounds: egui::Rect, progress: f32) {
        let Some(mut e) = self.editor.clone().or_else(|| self.closing_editor.clone()) else {
            return;
        };
        if self.project.catalogs.teachers.is_empty()
            || self.project.catalogs.disciplines.is_empty()
            || !self.project.catalogs.groups.contains_key(&e.group)
        {
            self.editor = None;
            self.closing_editor = None;
            return;
        }
        if !self
            .project
            .catalogs
            .disciplines
            .contains_key(&e.discipline)
        {
            e.discipline = *self
                .project
                .catalogs
                .disciplines
                .keys()
                .next()
                .unwrap_or(&1);
        }
        if !self.project.catalogs.teachers.contains_key(&e.teacher) {
            e.teacher = *self.project.catalogs.teachers.keys().next().unwrap_or(&1);
        }
        let date = self.monday() + chrono::Duration::days(i64::from(e.day - 1));
        let mut proposed_project = None;
        let mut can_save = false;
        let mut close = false;
        let mut save = false;
        let interactive = self.editor.is_some();
        let width = 318.0_f32.min(bounds.width());
        egui::Area::new(egui::Id::new("lesson_drawer"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::pos2(bounds.right() - width * progress, bounds.top()))
            .constrain(false)
            .movable(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(bounds.intersect(ctx.screen_rect()));
                ui.set_width(width);
                egui::Frame::NONE
                    .fill(Color32::WHITE)
                    .stroke(egui::Stroke::new(1.0_f32, LINE))
                    .inner_margin(16)
                    .show(ui, |ui| {
                        ui.set_width(width - 34.0);
                        ui.set_height((bounds.height() - 34.0).max(150.0));
                        if !interactive {
                            ui.disable();
                        }
                        ui.spacing_mut().item_spacing.y = 5.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(if e.id.is_some() {
                                    "Редактировать занятие"
                                } else {
                                    "Добавить занятие"
                                })
                                .size(19.0)
                                .strong(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.add(egui::Button::new("×").frame(false)).clicked() {
                                        close = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                        let scroll_height = (ui.available_height() - 92.0).max(60.0);
                        egui::ScrollArea::vertical()
                            .max_height(scroll_height)
                            .show(ui, |ui| {
                                ui.set_min_width(270.0);
                                let original_discipline = e.discipline;
                                egui::Frame::NONE
                                    .fill(TINT)
                                    .inner_margin(12)
                                    .corner_radius(5)
                                    .show(ui, |ui| {
                                        ui.set_min_width(250.0);
                                        ui.label(
                                            RichText::new("Дисциплина").size(11.0).color(BLUE),
                                        );
                                        egui::ComboBox::from_id_salt("discipline_editor")
                                            .width(240.0)
                                            .selected_text(
                                                RichText::new(
                                                    &self.project.catalogs.disciplines
                                                        [&e.discipline]
                                                        .name,
                                                )
                                                .strong(),
                                            )
                                            .show_ui(ui, |ui| {
                                                for (id, d) in &self.project.catalogs.disciplines {
                                                    ui.selectable_value(
                                                        &mut e.discipline,
                                                        *id,
                                                        &d.name,
                                                    );
                                                }
                                            });
                                    });
                                ui.add_space(4.0);
                                if original_discipline != e.discipline {
                                    self.project.fill_assignment(&mut e, date);
                                }
                                field(ui, "Преподаватель");
                                let previous_teacher = e.teacher;
                                egui::ComboBox::from_id_salt("teacher_editor")
                                    .width(270.0)
                                    .selected_text(&self.project.catalogs.teachers[&e.teacher])
                                    .show_ui(ui, |ui| {
                                        for (id, name) in &self.project.catalogs.teachers {
                                            ui.selectable_value(&mut e.teacher, *id, name);
                                        }
                                    });
                                if previous_teacher != e.teacher
                                    && matches!(e.place, Place::Room(_))
                                {
                                    if let Some(&id) =
                                        self.project.catalogs.preferred_rooms.get(&e.teacher)
                                    {
                                        if self.project.catalogs.rooms[&id].accepts(
                                            &self.project.catalogs.disciplines[&e.discipline],
                                        ) {
                                            e.place = Place::Room(id);
                                        }
                                    }
                                }
                                ui.add_space(4.0);
                                field(ui, "Место проведения");
                                egui::ComboBox::from_id_salt("place_editor")
                                    .width(270.0)
                                    .selected_text(place_label(&e.place, &self.project.catalogs))
                                    .show_ui(ui, |ui| {
                                        for (id, r) in &self.project.catalogs.rooms {
                                            if r.accepts(
                                                &self.project.catalogs.disciplines[&e.discipline],
                                            ) {
                                                ui.selectable_value(
                                                    &mut e.place,
                                                    Place::Room(*id),
                                                    format!("{} · {}", r.number, r.building),
                                                );
                                            }
                                        }
                                        for (p, name) in [
                                            (Platform::Max, "MAX"),
                                            (Platform::Moodle, "Moodle"),
                                            (Platform::MaxAndMoodle, "MAX + Moodle"),
                                        ] {
                                            ui.selectable_value(
                                                &mut e.place,
                                                Place::Remote(p),
                                                name,
                                            );
                                        }
                                    });
                                ui.add_space(4.0);
                                field(ui, "Подгруппа");
                                let previous_subgroup = e.subgroup;
                                egui::ComboBox::from_id_salt("subgroup_editor")
                                    .width(270.0)
                                    .selected_text(match e.subgroup {
                                        Subgroup::Whole => "Вся группа",
                                        Subgroup::One => "Подгруппа 1",
                                        Subgroup::Two => "Подгруппа 2",
                                    })
                                    .show_ui(ui, |ui| {
                                        for (sg, name) in [
                                            (Subgroup::Whole, "Вся группа"),
                                            (Subgroup::One, "Подгруппа 1"),
                                            (Subgroup::Two, "Подгруппа 2"),
                                        ] {
                                            ui.selectable_value(&mut e.subgroup, sg, name);
                                        }
                                    });
                                ui.add_space(4.0);
                                if previous_subgroup != e.subgroup
                                    && self.project.assignments.iter().any(|a| {
                                        a.group == e.group
                                            && a.discipline == e.discipline
                                            && a.subgroup == e.subgroup
                                            && self.project.in_schedule(a, date)
                                            && a.teacher.is_some()
                                    })
                                {
                                    self.project.fill_assignment(&mut e, date);
                                }
                                field(ui, "Периодичность");
                                egui::ComboBox::from_id_salt("period_editor")
                                    .width(270.0)
                                    .selected_text(match e.weeks {
                                        Weeks::Both => "Каждую неделю",
                                        Weeks::First => "Нечётная неделя",
                                        Weeks::Second => "Чётная неделя",
                                    })
                                    .show_ui(ui, |ui| {
                                        for (v, name) in [
                                            (Weeks::Both, "Каждую неделю"),
                                            (Weeks::First, "Нечётная неделя"),
                                            (Weeks::Second, "Чётная неделя"),
                                        ] {
                                            ui.selectable_value(&mut e.weeks, v, name);
                                        }
                                    });
                                ui.add_space(8.0);
                                egui::CollapsingHeader::new("Дополнительные параметры").show(
                                    ui,
                                    |ui| {
                                        ui.checkbox(&mut e.locked, "Закрепить занятие");
                                        field(ui, "Второй преподаватель");
                                        egui::ComboBox::from_id_salt("second_teacher")
                                            .width(250.0)
                                            .selected_text(
                                                e.second
                                                    .and_then(|id| {
                                                        self.project.catalogs.teachers.get(&id)
                                                    })
                                                    .map(String::as_str)
                                                    .unwrap_or("Не назначен"),
                                            )
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(
                                                    &mut e.second,
                                                    None,
                                                    "Не назначен",
                                                );
                                                for (id, name) in &self.project.catalogs.teachers {
                                                    ui.selectable_value(
                                                        &mut e.second,
                                                        Some(*id),
                                                        name,
                                                    );
                                                }
                                            });
                                        ui.horizontal(|ui| {
                                            field(ui, "Пара");
                                            egui::ComboBox::from_id_salt("slot_editor")
                                                .selected_text(e.slot.to_string())
                                                .width(80.0)
                                                .show_ui(ui, |ui| {
                                                    for s in 1
                                                        ..=schedule_domain::schedule::last_slot(
                                                            e.day,
                                                        )
                                                    {
                                                        ui.selectable_value(
                                                            &mut e.slot,
                                                            s,
                                                            s.to_string(),
                                                        );
                                                    }
                                                });
                                        });
                                    },
                                );
                                let lesson = e.lesson(&self.project);
                                if let Some(moved) = self.project.priority_move(&lesson, date) {
                                    let label = format!(
                                        "Приоритет выше. Перенести {} из {} в {}",
                                        self.project.catalogs.teachers[&moved.teachers[0]],
                                        place_label(&lesson.place, &self.project.catalogs),
                                        place_label(&moved.place, &self.project.catalogs)
                                    );
                                    let mut consent = e
                                        .approved_move
                                        .as_ref()
                                        .is_some_and(|(a, b)| a == &lesson && b == &moved);
                                    ui.checkbox(&mut consent, label);
                                    if consent {
                                        e.approved_move = Some((lesson.clone(), moved.clone()));
                                        let mut draft = self.project.clone();
                                        draft.lessons = draft.candidate(moved);
                                        proposed_project = Some(draft);
                                    } else {
                                        e.approved_move = None;
                                    }
                                } else {
                                    e.approved_move = None;
                                }
                                let issues = proposed_project
                                    .as_ref()
                                    .unwrap_or(&self.project)
                                    .check_candidate(lesson);
                                let errors = issues.iter().any(|i| i.severity == Severity::Error);
                                let confirmation =
                                    issues.iter().any(|i| i.severity == Severity::Confirmation);
                                ui.add_space(8.0);
                                egui::Frame::NONE
                                    .fill(if errors {
                                        Color32::from_rgb(254, 239, 239)
                                    } else if confirmation {
                                        Color32::from_rgb(255, 248, 230)
                                    } else {
                                        Color32::from_rgb(235, 246, 240)
                                    })
                                    .corner_radius(5)
                                    .inner_margin(12)
                                    .show(ui, |ui| {
                                        ui.set_max_width(246.0);
                                        ui.label(
                                            RichText::new(if errors {
                                                "Есть конфликт"
                                            } else if confirmation {
                                                "Нужно подтверждение"
                                            } else {
                                                "✓  Конфликтов нет"
                                            })
                                            .strong()
                                            .color(if errors { Color32::DARK_RED } else { GREEN }),
                                        );
                                        if issues.is_empty() {
                                            let mut project = self.project.clone();
                                            project.lessons = project.candidate(e.lesson(&project));
                                            ui.label(
                                                RichText::new(format!(
                                                    "После сохранения: {} из {} пар у группы",
                                                    project.count(e.group, self.week(), None),
                                                    project.weekly_limit(e.group)
                                                ))
                                                .size(12.0)
                                                .color(GREEN),
                                            );
                                        } else {
                                            for issue in issues.iter().take(5) {
                                                ui.label(RichText::new(&issue.message).size(12.0));
                                            }
                                        }
                                    });
                                if confirmation {
                                    ui.checkbox(&mut e.confirm, "Подтверждаю превышение лимита");
                                }
                                can_save = !errors && (!confirmation || e.confirm);
                            });
                        ui.add_space((ui.available_height() - 60.0).max(8.0));
                        ui.separator();
                        if e.id.is_some()
                            && ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Удалить занятие")
                                            .color(Color32::from_rgb(175, 55, 65)),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                        {
                            self.delete = true;
                        }
                        ui.horizontal(|ui| {
                            if ui.button("Отмена").clicked() {
                                close = true;
                            }
                            ui.add_enabled_ui(can_save, |ui| {
                                if primary(
                                    ui,
                                    if e.id.is_some() {
                                        "Сохранить изменения"
                                    } else {
                                        "Добавить в расписание"
                                    },
                                    185.0,
                                )
                                .clicked()
                                {
                                    save = true;
                                }
                            });
                        });
                    });
            });
        if save {
            let lesson = e.lesson(&self.project);
            let mut project = proposed_project.unwrap_or_else(|| self.project.clone());
            match project.apply(lesson, e.confirm) {
                Ok(()) => {
                    self.snapshot();
                    self.project = project;
                    self.persist();
                    close = true;
                }
                Err(issues) => {
                    self.status = issues
                        .iter()
                        .map(|i| i.message.clone())
                        .collect::<Vec<_>>()
                        .join("; ");
                }
            }
        }
        if interactive {
            self.closing_editor = Some(e.clone());
            self.editor = if close { None } else { Some(e) };
        }
    }
}
fn field(ui: &mut egui::Ui, name: &str) {
    ui.label(RichText::new(name).size(12.0).color(MUTED));
}
