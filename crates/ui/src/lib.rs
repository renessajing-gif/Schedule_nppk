//! Нативный демонстрационный интерфейс на egui/eframe.
//! Проверяемое редактирование расписания, локальные проекты и настройки оформления.

pub mod calendar;
pub mod dialogs;
pub mod grid;
pub mod import_wizard;
pub mod reports;
pub mod settings;
pub mod shell;
pub mod state;
pub mod theme;
pub mod workload;
mod workload_schedule;

pub mod branding;

pub mod database;

pub mod preferences;
pub mod settings_tabs;

pub mod date_picker;

mod automatic;
mod special;
pub mod terms;
