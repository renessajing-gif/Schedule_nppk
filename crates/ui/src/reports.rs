//! Просмотр плановой нагрузки и проверок двух типовых недель.
use crate::{
    shell::{section_tabs, App},
    theme::*,
};
use eframe::egui::{self, Color32, RichText};
use schedule_application::reporting::{self, Breakdown};
use schedule_domain::{validation::Severity, workload::Assignment};
use std::collections::BTreeSet;

#[derive(Default)]
pub struct ReportState {
    pub tab: usize,
    pub term: Option<(i32, u8)>,
    selected: Option<usize>,
}
fn period((year, semester): (i32, u8)) -> String {
    format!("{year}–{} · {semester} семестр", year.saturating_add(1))
}
impl ReportState {
    pub fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        assignments: &[Assignment],
        can_export: bool,
    ) -> bool {
        let previous = (self.tab, self.term);
        let mut export = false;
        ui.horizontal(|ui| {
            ui.allocate_ui(egui::vec2(ui.available_width() - 115., 34.), |ui| {
                ui.horizontal_wrapped(|ui| {
                    section_tabs(
                        ui,
                        &mut self.tab,
                        &["Преподаватели", "Группы", "Аудитории", "Проверки"],
                    );
                    if self.tab == 3 {
                        return;
                    }
                    let terms: BTreeSet<_> =
                        assignments.iter().map(|a| (a.year, a.semester)).collect();
                    if self.term.is_some_and(|t| !terms.contains(&t)) {
                        self.term = None;
                    }
                    egui::ComboBox::from_id_salt("report_period")
                        .width(195.)
                        .selected_text(
                            self.term
                                .map(period)
                                .unwrap_or_else(|| "Все семестры".into()),
                        )
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.term, None, "Все семестры");
                            for term in terms {
                                ui.selectable_value(&mut self.term, Some(term), period(term));
                            }
                        });
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                export = ui
                    .add_enabled(
                        self.tab == 0 && can_export,
                        egui::Button::new("Экспорт").min_size(egui::vec2(100., 34.)),
                    )
                    .on_hover_text("Расписание преподавателя на неделю из вкладки «Расписание»")
                    .clicked();
            });
        });
        if previous != (self.tab, self.term) {
            self.selected = None;
        }
        export
    }
}
fn decimal(n: f64) -> String {
    format!("{n:.1}").replace('.', ",")
}
impl App {
    pub fn report_page(&mut self, ui: &mut egui::Ui) {
        if self.reports.tab == 3 {
            egui::ScrollArea::both()
                .id_salt("checks")
                .show(ui, |ui| self.report_checks(ui));
            return;
        }
        let kind = match self.reports.tab {
            0 => Breakdown::Teachers,
            1 => Breakdown::Groups,
            _ => Breakdown::Rooms,
        };
        let (name, count) = match kind {
            Breakdown::Teachers => ("Преподаватель", "Кол-во групп"),
            Breakdown::Groups => ("Группа", "Кол-во дисциплин"),
            Breakdown::Rooms => ("Аудитория", "Кол-во групп"),
        };
        let mut rows = reporting::workload(
            &self.project.catalogs,
            &self.project.assignments,
            kind,
            self.reports.term,
            self.project.settings.weekdays,
        );
        if kind == Breakdown::Groups
            && (self.reports.term.is_some() || self.project.terms().len() <= 1)
        {
            let lessons = self
                .reports
                .term
                .map_or(self.project.lessons.as_slice(), |term| {
                    self.project.lessons_for(term)
                });
            for row in &mut rows {
                if let Some((group, subgroup)) = row.entity {
                    if let Some(weekly) =
                        reporting::scheduled_group_weekly(lessons, group, subgroup)
                    {
                        row.weekly = weekly;
                        row.daily = weekly / f64::from(self.project.settings.weekdays.max(1));
                    }
                }
            }
        }
        let headings = [
            name,
            count,
            "Кол-во часов",
            "Средненедельная нагрузка, час.",
            "Среднедневная нагрузка, час.",
        ];
        let width = ui.available_width().max(920.);
        let unit = width / 6.;
        let average = unit.max(215.);
        let count_width = unit.min((width - 2. * average - 220.) / 2.);
        let widths = [
            width - 2. * (average + count_width),
            count_width,
            count_width,
            average,
            average,
        ];
        egui::ScrollArea::horizontal()
            .id_salt(("report_x", kind))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                table_row(ui, &widths, &headings, true, false);
                if rows.is_empty() {
                    return;
                }
                egui::ScrollArea::vertical()
                    .id_salt(("report_body", kind, self.reports.term))
                    .max_height((ui.available_height() - 14.).max(75.))
                    .show_rows(ui, 24., rows.len(), |ui, range| {
                        for i in range {
                            let row = &rows[i];
                            let values = [
                                row.name.as_str(),
                                &row.count.to_string(),
                                &row.hours.to_string(),
                                &decimal(row.weekly),
                                &decimal(row.daily),
                            ];
                            if table_row(
                                ui,
                                &widths,
                                &values,
                                false,
                                self.reports.selected == Some(i),
                            ) {
                                self.reports.selected = Some(i);
                                if kind == Breakdown::Teachers {
                                    self.print_teacher = row.entity.map(|(id, _)| id);
                                }
                            }
                        }
                    });
            });
        if rows.is_empty() {
            ui.label(
                RichText::new(
                    "Нет данных для выбранного отчёта. Проверьте учебную нагрузку в справочниках.",
                )
                .color(MUTED),
            );
        } else if kind == Breakdown::Groups {
            ui.label(
                RichText::new(
                    "Для выбранного семестра средняя нагрузка считается по расписанию. Параллельные подгруппы занимают один слот. Для нескольких семестров или без расписания используется план без вакансий.",
                )
                .small()
                .color(MUTED),
            );
        }
    }

    fn report_checks(&self, ui: &mut egui::Ui) {
        let issues = self.project.issues();
        let errors = issues.iter().any(|i| i.severity == Severity::Error);
        let bg = if errors {
            Color32::from_rgb(254, 239, 239)
        } else {
            Color32::from_rgb(235, 246, 240)
        };
        egui::Frame::NONE.fill(bg).inner_margin(20).corner_radius(8).show(ui,|ui|{
            let title=if issues.is_empty(){"✓  Конфликтов не найдено".into()}else{format!("Замечаний: {}",issues.len())};
            ui.label(RichText::new(title).size(22.).strong());
            ui.label("Проверены занятость ресурсов, подгруппы, окна преподавателей, ограничения кабинетов, формат занятий и лимиты.");
        });
        ui.add_space(24.);
        egui::Grid::new("group_report")
            .spacing([70., 16.])
            .striped(true)
            .show(ui, |ui| {
                for h in ["Группа", "Нечётная неделя", "Чётная неделя", "Лимит"]
                {
                    ui.label(RichText::new(h).color(MUTED));
                }
                ui.end_row();
                for (id, g) in &self.project.catalogs.groups {
                    ui.label(&g.code);
                    for week in [1, 2] {
                        let count = self.project.count(*id, week, None);
                        ui.label(format!("{count} пар / {} ч", count * 2));
                    }
                    ui.label(format!("{} пар", self.project.weekly_limit(*id)));
                    ui.end_row();
                }
            });
        ui.add_space(24.);
        for issue in issues {
            ui.label(format!(
                "• Неделя {}: {}",
                issue.week.unwrap_or(1),
                issue.message
            ));
        }
    }
}

fn table_row(
    ui: &mut egui::Ui,
    widths: &[f32; 5],
    values: &[&str; 5],
    header: bool,
    selected: bool,
) -> bool {
    let size = egui::vec2(widths.iter().sum(), if header { 32. } else { 24. });
    let (rect, response) = ui.allocate_exact_size(
        size,
        if header {
            egui::Sense::hover()
        } else {
            egui::Sense::click()
        },
    );
    let (bg, fg) = if header {
        (TINT, BLUE)
    } else if selected {
        (BLUE, Color32::WHITE)
    } else if response.hovered() {
        (TINT, INK)
    } else {
        (Color32::WHITE, INK)
    };
    let line = egui::Stroke::new(1.0_f32, LINE);
    ui.painter().rect_filled(rect, 0., bg);
    let mut x = rect.left();
    for (i, (&text, &width)) in values.iter().zip(widths).enumerate() {
        let cell =
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(width, rect.height()));
        let (pos, align) = if i == 0 {
            (
                cell.left_center() + egui::vec2(8., 0.),
                egui::Align2::LEFT_CENTER,
            )
        } else {
            (cell.center(), egui::Align2::CENTER_CENTER)
        };
        let bounds = ui.painter().with_clip_rect(cell.shrink(2.)).text(
            pos,
            align,
            text,
            egui::FontId::proportional(13.),
            fg,
        );
        if bounds.width() > width - 10. && ui.rect_contains_pointer(cell) {
            response.clone().on_hover_text(text);
        }
        ui.painter().vline(x, rect.y_range(), line);
        x += width;
    }
    ui.painter().vline(rect.right(), rect.y_range(), line);
    ui.painter().hline(rect.x_range(), rect.bottom(), line);
    response.clicked()
}
