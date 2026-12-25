#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analytics;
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
mod update;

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

/// Matches the Start Menu shortcut the installer makes, so pinned and running icons group.
#[cfg(windows)]
fn set_app_user_model_id() {
    let id: Vec<u16> = "net.aallyn.bettertrovetools".encode_utf16().chain(Some(0)).collect();
    unsafe { windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
}

/// An AppImage has no installed desktop file, so point btt:// links at it the way the Tauri
/// build did (same file name, so it replaces that one).
#[cfg(target_os = "linux")]
fn register_appimage_links() {
    let Some(appimage) = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()) else { return };
    let data = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    let Some(dir) = data.map(|d| d.join("applications")) else { return };
    let file = dir.join("BetterTroveTools-handler.desktop");
    let text = format!(
        "[Desktop Entry]\nType=Application\nName=Better Trove Tools\nExec=\"{}\" %u\nTerminal=false\nMimeType=x-scheme-handler/btt\nNoDisplay=true\n",
        appimage.to_string_lossy()
    );
    if std::fs::read_to_string(&file).ok().as_deref() == Some(text.as_str()) {
        return;
    }
    std::thread::spawn(move || {
        if std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, text)).is_err() {
            return;
        }
        let quiet = |cmd: &mut std::process::Command| {
            let _ = cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
        };
        quiet(std::process::Command::new("update-desktop-database").arg(&dir));
        quiet(std::process::Command::new("xdg-mime").args(["default", "BetterTroveTools-handler.desktop", "x-scheme-handler/btt"]));
    });
}

fn main() {
    #[cfg(windows)]
    set_app_user_model_id();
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
    #[cfg(target_os = "linux")]
    register_appimage_links();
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
