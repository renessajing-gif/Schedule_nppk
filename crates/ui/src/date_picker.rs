//! Компактный календарь без переключателя дня и стрелок навигации.
use crate::theme::{BLUE, MUTED, TINT};
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{self, Color32, RichText};
const MONTHS: [&str; 12] = [
    "Январь",
    "Февраль",
    "Март",
    "Апрель",
    "Май",
    "Июнь",
    "Июль",
    "Август",
    "Сентябрь",
    "Октябрь",
    "Ноябрь",
    "Декабрь",
];
#[derive(Clone)]
struct Picker {
    open: bool,
    year: i32,
    month: u32,
    day: u32,
}
pub fn rest_day(date: NaiveDate, school_days: u8) -> bool {
    date.weekday().number_from_monday() > u32::from(school_days)
}
fn month_days(year: i32, month: u32) -> u32 {
    (28..=31)
        .rev()
        .find(|day| NaiveDate::from_ymd_opt(year, month, *day).is_some())
        .unwrap_or(28)
}
pub fn date_picker(
    ui: &mut egui::Ui,
    date: &mut NaiveDate,
    salt: &str,
    school_days: u8,
) -> egui::Response {
    let id = ui.make_persistent_id(salt);
    let initial = || Picker {
        open: false,
        year: date.year(),
        month: date.month(),
        day: date.day(),
    };
    let mut state = ui
        .data_mut(|d| d.get_temp::<Picker>(id))
        .unwrap_or_else(initial);
    let mut response = ui.button(format!("{}  ▾", date.format("%d.%m.%Y")));
    if response.clicked() {
        let open = !state.open;
        state = initial();
        state.open = open;
    }
    if state.open {
        let had_popup = ui.memory(|m| m.any_popup_open());
        let window = egui::Window::new(salt)
            .id(id.with("window"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_pos(response.rect.left_bottom() + egui::vec2(0.0, 4.0))
            .show(ui.ctx(), |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                ui.horizontal(|ui| {
                    egui::ComboBox::from_id_salt((salt, "year"))
                        .width(100.0)
                        .selected_text(state.year.to_string())
                        .show_ui(ui, |ui| {
                            let current_year = chrono::Local::now().year();
                            for year in current_year..=(current_year + 10).max(state.year).min(9999)
                            {
                                ui.selectable_value(&mut state.year, year, year.to_string());
                            }
                        });
                    egui::ComboBox::from_id_salt((salt, "month"))
                        .width(170.0)
                        .selected_text(MONTHS[(state.month - 1) as usize])
                        .show_ui(ui, |ui| {
                            for (i, name) in MONTHS.iter().enumerate() {
                                ui.selectable_value(&mut state.month, i as u32 + 1, *name);
                            }
                        });
                });
                state.day = state.day.min(month_days(state.year, state.month));
                let first = NaiveDate::from_ymd_opt(state.year, state.month, 1)
                    .expect("Valid calendar month");
                let offset = first.weekday().num_days_from_monday();
                egui::Grid::new((salt, "calendar"))
                    .spacing([4.0, 4.0])
                    .show(ui, |ui| {
                        for (i, label) in ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"]
                            .iter()
                            .enumerate()
                        {
                            ui.add_sized(
                                [36.0, 22.0],
                                egui::Label::new(RichText::new(*label).color(
                                    if i >= usize::from(school_days) {
                                        Color32::from_rgb(181, 54, 67)
                                    } else {
                                        MUTED
                                    },
                                )),
                            );
                        }
                        ui.end_row();
                        for index in 0..42 {
                            let cell = first + Duration::days(i64::from(index) - i64::from(offset));
                            let active = cell.month() == state.month;
                            let weekend = rest_day(cell, school_days);
                            let selected = active && cell.day() == state.day;
                            let color = if weekend {
                                Color32::from_rgb(181, 54, 67)
                            } else {
                                crate::theme::INK
                            };
                            let mut button = egui::Button::new(
                                RichText::new(cell.day().to_string()).color(if active {
                                    color
                                } else {
                                    MUTED
                                }),
                            )
                            .min_size(egui::vec2(36.0, 30.0));
                            if selected {
                                button = button.fill(TINT).stroke(egui::Stroke::new(1.0_f32, BLUE));
                            } else if weekend && active {
                                button = button.fill(Color32::from_rgb(255, 235, 237));
                            }
                            if ui.add_enabled(active, button).clicked() {
                                state.day = cell.day();
                            }
                            if index % 7 == 6 {
                                ui.end_row();
                            }
                        }
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Отмена").clicked() {
                        state.open = false;
                    }
                    if crate::theme::primary(ui, "Выбрать", 130.0).clicked() {
                        if let Some(chosen) =
                            NaiveDate::from_ymd_opt(state.year, state.month, state.day)
                        {
                            *date = chosen;
                            response.mark_changed();
                            state.open = false;
                        }
                    }
                });
            });
        if ui.input(|i| i.key_pressed(egui::Key::Escape))
            || (!response.clicked()
                && !had_popup
                && !ui.memory(|m| m.any_popup_open())
                && window.is_some_and(|w| w.response.clicked_elsewhere()))
        {
            state.open = false;
        }
    }
    ui.data_mut(|d| d.insert_temp(id, state));
    response
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weekends_follow_school_week() {
        let saturday = NaiveDate::from_ymd_opt(2026, 1, 3).unwrap();
        assert!(rest_day(saturday, 5));
        assert!(!rest_day(saturday, 6));
        let sunday = saturday + Duration::days(1);
        assert!(rest_day(sunday, 5));
        assert!(rest_day(sunday, 6));
    }
    #[test]
    fn month_length_handles_leap_years() {
        assert_eq!(month_days(2024, 2), 29);
        assert_eq!(month_days(2026, 2), 28);
        assert_eq!(month_days(2026, 4), 30);
        assert_eq!(month_days(2026, 1), 31);
    }
}
