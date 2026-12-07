#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod gateway;
mod platform;
mod session;
mod settings;
#[cfg(target_os = "macos")]
mod tray_panel;

fn main() {
    if let Err(error) = app::run() {
        eprintln!("续流启动失败：{error}");
        std::process::exit(1);
    }
}
