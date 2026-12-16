#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Точка входа настольного приложения.

mod bootstrap;

fn main() {
    bootstrap::run();
}
