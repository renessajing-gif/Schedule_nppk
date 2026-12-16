use crate::{shell::App, theme::*};
use chrono::Datelike;
use eframe::egui::{self, RichText};
impl App {
    pub fn settings(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        match self.settings_tab {
            2 => {
                self.project_data_settings(ui, ctx);
                return;
            }
            3 => {
                self.database_ui(ui, ctx);
                return;
            }
            _ => {}
        }
        let mut draft = self
            .settings_draft
            .clone()
            .unwrap_or_else(|| self.project.settings.clone());
        if self.settings_tab == 0 {
            ui.label(RichText::new("Учебный период").size(18.0).strong());
            ui.horizontal_wrapped(|ui| {
                ui.label("С");
                crate::date_picker::date_picker(
                    ui,
                    &mut draft.start,
                    "period_start",
                    draft.weekdays,
                );
                ui.label("По");
                crate::date_picker::date_picker(ui, &mut draft.end, "period_end", draft.weekdays);
            });
            ui.add_space(18.0);
            egui::Grid::new("general_parameters")
                .spacing([30.0, 14.0])
                .show(ui, |ui| {
                    ui.label("Занятие, академических часов");
                    ui.add_enabled(
                        false,
                        egui::DragValue::new(&mut draft.hours_per_lesson).range(2..=2),
                    )
                    .on_hover_text("Одна пара — два академических часа по требованиям проекта");
                    ui.end_row();
                    ui.label("Максимум пар в день без нулевых часов");
                    ui.add(
                        egui::DragValue::new(&mut draft.max_per_day)
                            .range(1..=schedule_domain::schedule::MAX_DAILY_PAIRS),
                    );
                    ui.end_row();
                });
        } else {
            egui::Grid::new("schedule_parameters")
                .spacing([30.0, 14.0])
                .show(ui, |ui| {
                    ui.label("Количество типовых недель");
                    ui.add_enabled(false, egui::DragValue::new(&mut draft.weeks).range(2..=2))
                        .on_hover_text("Расписание состоит из чётной и нечётной недели");
                    ui.end_row();
                    ui.label("Учебная неделя");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut draft.weekdays, 5, "5 дней");
                        ui.radio_value(&mut draft.weekdays, 6, "6 дней");
                    });
                    ui.end_row();
                    ui.label("Автоматически назначать на пары");
                    ui.horizontal(|ui| {
                        ui.label("С");
                        ui.add(egui::DragValue::new(&mut draft.auto_first).range(1..=6));
                        ui.label("По");
                        ui.add(egui::DragValue::new(&mut draft.auto_last).range(1..=6));
                    });
                    ui.end_row();
                    ui.label("Подгрупп");
                    ui.add_enabled(
                        false,
                        egui::DragValue::new(&mut draft.subgroups).range(2..=2),
                    );
                    ui.end_row();
                    ui.label("Приоритет аудиторий");
                    ui.vertical(|ui| {
                        ui.radio_value(&mut draft.teacher_room_priority, true, "Преподавателей");
                        ui.radio_value(&mut draft.teacher_room_priority, false, "Групп");
                    });
                    ui.end_row();
                });
        }
        ui.add_space(20.0);
        let mut save = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            if primary(ui, "Сохранить", 130.0).clicked() {
                save = true;
            }
            if ui.button("Отмена").clicked() {
                cancel = true;
            }
        });
        self.settings_draft = Some(draft.clone());
        if cancel {
            self.settings_draft = None;
        }
        if save {
            self.settings_saved = None;
            if let Err(e) = draft.validate() {
                self.modal = Some(e);
                return;
            }
            let mut candidate = self.project.clone();
            candidate.settings = draft;
            if let Err(e) = self.commit_candidate(candidate) {
                self.modal = Some(e);
                return;
            }
            self.settings_saved = Some(std::time::Instant::now());
            self.week_offset = self
                .week_offset
                .clamp(self.minimum_week(), self.maximum_week());
            self.day = self.first_allowed_date().weekday().number_from_monday() as u8;
        }
    }
}
