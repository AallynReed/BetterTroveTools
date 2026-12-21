#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod core;
mod gpu;
mod host;
mod i18n;
mod instance;
mod log;
mod pages;
mod palette;
mod tray;
mod ui;

use std::path::PathBuf;

/// Windows: `BTT_DATA_DIR` moves %APPDATA% for this process, so a test run keeps its own
/// profile and never touches the real one. Elsewhere core already honours the variable.
fn scratch_profile() -> bool {
    if !cfg!(windows) {
        return false;
    }
    match std::env::var_os(btt_core::paths::DATA_DIR_ENV_VAR).filter(|v| !v.is_empty()) {
        Some(dir) => {
            let _ = std::fs::create_dir_all(&dir);
            std::env::set_var("APPDATA", &dir);
            true
        }
        None => false,
    }
}

fn resource_dir() -> (PathBuf, bool) {
    if cfg!(debug_assertions) {
        return (PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().expect("the crate sits in the repo").to_path_buf(), true);
    }
    let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)).unwrap_or_default();
    (exe_dir, std::env::var("BTT_DEV").as_deref() == Ok("1"))
}

fn main() {
    let scratch = scratch_profile();
    let restarted = std::env::args().any(|a| a == gpu::RESTARTED);
    if instance::hand_off(restarted) {
        return;
    }
    log::open();
    let name = btt_core::app::app_name();
    log::info("app", format!("{name} native {} starting{}", btt_core::app::app_version(), if scratch { " with a scratch profile" } else { "" }));

    let settings = core::Settings { raw: btt_core::settings::read_settings_from_disk() };
    gpu::start(settings.hardware_acceleration());

    let (resources, dev_mode) = resource_dir();
    let startup_url = std::env::args().find(|a| a.starts_with("btt://"));
    btt_core::init(Box::new(host::NativeHost), resources, dev_mode, startup_url);
    instance::listen();
    if scratch {
        log::info("app", "scratch profile: launch tasks that scan real game installs are skipped");
    } else {
        btt_core::start_background_tasks();
    }
    gpu::run(|| app::run(name, settings));
}
