//! What draws the window: the graphics card through wgpu, or the processor through tiny-skia.
//!
//! iced 0.14 picks its compositor from `ICED_BACKEND` (a comma separated list tried in order)
//! and wgpu picks its API from `WGPU_BACKEND`. Both are set here, before any thread exists.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;

/// Tells a new copy to wait for the one that started it to leave.
pub const RESTARTED: &str = "--restarted";
/// A relaunch after the graphics card failed at runtime: this run uses the processor.
const SOFTWARE_ONCE: &str = "--software";

#[cfg(windows)]
const WGPU_APIS: &str = "dx12";
#[cfg(not(windows))]
const WGPU_APIS: &str = "vulkan,gl";

#[derive(Debug, Clone, PartialEq)]
pub enum Renderer {
    Gpu { adapter: String, backend: String },
    Software,
}

/// The setting this copy started with.
static SETTING: AtomicBool = AtomicBool::new(true);
/// The card was tried this run.
static TRIED: AtomicBool = AtomicBool::new(false);
/// The setting is on but the processor draws, and why.
static BLOCKED: Mutex<Option<String>> = Mutex::new(None);
/// What iced actually picked, once the first window reported it.
static ACTIVE: Mutex<Option<Renderer>> = Mutex::new(None);

/// Exists while a card is being tried, so after a driver crash the next start uses the processor.
fn mark() -> PathBuf {
    btt_core::paths::get_cache_root().join("gpu-starting")
}

pub fn start(on: bool) {
    SETTING.store(on, Ordering::SeqCst);
    let blocked = if !on {
        None
    } else if std::env::args().any(|a| a == SOFTWARE_ONCE) {
        Some("the graphics card stopped working during the last run".to_string())
    } else if mark().exists() {
        Some("the graphics card did not finish starting last time".to_string())
    } else {
        None
    };
    if on && blocked.is_none() {
        let _ = std::fs::create_dir_all(btt_core::paths::get_cache_root());
        let _ = std::fs::write(mark(), "");
        TRIED.store(true, Ordering::SeqCst);
        std::env::set_var("ICED_BACKEND", "wgpu,tiny-skia");
        std::env::set_var("WGPU_BACKEND", WGPU_APIS);
        crate::log::info("gpu", format!("hardware acceleration on: trying wgpu ({WGPU_APIS}), tiny-skia if that fails"));
    } else {
        std::env::set_var("ICED_BACKEND", "tiny-skia");
        match &blocked {
            Some(why) => crate::log::warn("gpu", format!("hardware acceleration on but using tiny-skia: {why}")),
            None => crate::log::info("gpu", "hardware acceleration off: using tiny-skia"),
        }
    }
    *BLOCKED.lock() = blocked;
}

/// The first frame was presented: a crash from here on is not a failed start.
pub fn first_frame() {
    if TRIED.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(mark());
    }
}

/// Records what iced reports for the window's compositor.
pub fn reported(adapter: &str, backend: &str) -> Renderer {
    let renderer = if backend == "tiny-skia" {
        Renderer::Software
    } else {
        Renderer::Gpu { adapter: adapter.to_string(), backend: backend.to_string() }
    };
    match &renderer {
        Renderer::Gpu { adapter, backend } => crate::log::info("gpu", format!("renderer: GPU ({adapter}, {backend})")),
        Renderer::Software if TRIED.load(Ordering::SeqCst) => {
            *BLOCKED.lock() = Some("wgpu could not start a graphics card".to_string());
            crate::log::warn("gpu", "renderer: Software (tiny-skia), wgpu could not start");
        }
        Renderer::Software => crate::log::info("gpu", "renderer: Software (tiny-skia)"),
    }
    *ACTIVE.lock() = Some(renderer.clone());
    renderer
}

/// Why the processor draws although the setting is on.
pub fn blocked() -> Option<String> {
    BLOCKED.lock().clone()
}

/// Whether these settings differ from the ones this copy started with.
pub fn changed(on: bool) -> bool {
    on != SETTING.load(Ordering::SeqCst)
}

/// A panic now may have come from the card.
fn on_card() -> bool {
    TRIED.load(Ordering::SeqCst) && *ACTIVE.lock() != Some(Renderer::Software)
}

/// Starts a new copy that reads the setting again. The caller quits this one.
pub fn restart() -> std::io::Result<()> {
    let _ = std::fs::remove_file(mark());
    launch(&[RESTARTED])
}

/// Runs the app; when the card takes it down, starts one copy on the processor.
pub fn run(app: impl FnOnce() -> iced::Result) {
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(app));
    match ended {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            crate::log::error("app", format!("the window failed: {e}"));
            if on_card() {
                relaunch_on_processor();
            }
        }
        Err(panic) => {
            if on_card() {
                crate::log::error("gpu", "the app stopped while the graphics card was drawing");
                relaunch_on_processor();
                return;
            }
            std::panic::resume_unwind(panic);
        }
    }
}

fn relaunch_on_processor() {
    if let Err(e) = launch(&[RESTARTED, SOFTWARE_ONCE]) {
        crate::log::error("gpu", format!("Better Trove Tools could not start again: {e}"));
    }
}

fn launch(args: &[&str]) -> std::io::Result<()> {
    Command::new(std::env::current_exe()?)
        .args(args)
        .env_remove("ICED_BACKEND")
        .env_remove("WGPU_BACKEND")
        .spawn()
        .map(drop)
}
