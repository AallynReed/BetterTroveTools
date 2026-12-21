//! The tray icon (shown while collapsed into it or while reminders are on) and desktop
//! notifications, which on Windows are balloons on that icon.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::host::{push, Event, TrayAction};
use crate::i18n::t;

thread_local! {
    static TRAY: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
}

static VISIBLE: AtomicBool = AtomicBool::new(false);

const ICON_32: &[u8] = include_bytes!("../../src-tauri/icons/32x32.png");
const ICON_128: &[u8] = include_bytes!("../../src-tauri/icons/128x128.png");

/// RGBA pixels of an embedded 8-bit RGBA PNG.
fn rgba(png_bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png_bytes)).read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    (info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight).then_some((buf, info.width, info.height))
}

pub fn window_icon() -> Option<iced::window::Icon> {
    let (pixels, w, h) = rgba(ICON_128)?;
    iced::window::icon::from_rgba(pixels, w, h).ok()
}

fn icon() -> Option<tray_icon::Icon> {
    #[cfg(windows)]
    if let Ok(icon) = tray_icon::Icon::from_resource(1, None) {
        return Some(icon);
    }
    let (pixels, w, h) = rgba(ICON_32)?;
    tray_icon::Icon::from_rgba(pixels, w, h).ok()
}

fn menu() -> Menu {
    let menu = Menu::new();
    let _ = menu.append_items(&[&MenuItem::with_id("open", t("native.tray_open"), true, None), &MenuItem::with_id("quit", t("native.tray_quit"), true, None)]);
    menu
}

/// Builds the icon hidden. Call on the UI thread.
pub fn create(tooltip: &str) {
    let build = |guid: Option<u128>| {
        let mut b = TrayIconBuilder::new().with_id("main").with_tooltip(tooltip).with_menu(Box::new(menu())).with_menu_on_left_click(false);
        if let Some(icon) = icon() {
            b = b.with_icon(icon);
        }
        if let Some(g) = guid {
            b = b.with_guid(g);
        }
        b.build()
    };
    #[cfg(windows)]
    win::forget_icon();
    #[cfg(windows)]
    let built = build(Some(win::guid())).or_else(|_| build(None));
    #[cfg(not(windows))]
    let built = build(None);
    match built {
        Ok(tray) => {
            let _ = tray.set_visible(false);
            TRAY.with_borrow_mut(|t| *t = Some(tray));
        }
        Err(e) => crate::log::warn("tray", format!("the tray icon could not be created: {e}")),
    }
    TrayIconEvent::set_event_handler(Some(|event: TrayIconEvent| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
            push(Event::Tray(TrayAction::Open));
        }
    }));
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(|event: MenuEvent| match event.id().as_ref() {
        "open" => push(Event::Tray(TrayAction::Open)),
        "quit" => push(Event::Tray(TrayAction::Quit)),
        _ => {}
    })));
}

pub fn exists() -> bool {
    TRAY.with_borrow(|t| t.is_some())
}

pub fn set_visible(visible: bool) {
    TRAY.with_borrow(|t| {
        if let Some(tray) = t {
            let _ = tray.set_visible(visible);
            VISIBLE.store(visible, Ordering::SeqCst);
        }
    });
}

/// Rebuilds the menu in the current language.
pub fn refresh_language() {
    TRAY.with_borrow(|t| {
        if let Some(tray) = t {
            tray.set_menu(Some(Box::new(menu())));
        }
    });
}

pub fn remove() {
    TRAY.with_borrow_mut(|t| {
        if let Some(tray) = t.take() {
            let _ = tray.set_visible(false);
        }
    });
    VISIBLE.store(false, Ordering::SeqCst);
}

pub fn notifications_available() -> bool {
    #[cfg(windows)]
    return VISIBLE.load(Ordering::SeqCst);
    #[cfg(not(windows))]
    return which_notify_send();
}

/// Shows a notification. False when it could not be shown.
pub fn notify(title: &str, body: &str) -> bool {
    #[cfg(windows)]
    {
        if !VISIBLE.load(Ordering::SeqCst) {
            crate::log::info("notify", format!("not shown, the tray icon is hidden: {title}"));
            return false;
        }
        win::balloon(title, body)
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("notify-send").arg("--app-name=Better Trove Tools").arg(title).arg(body).status().map(|s| s.success()).unwrap_or(false)
    }
}

#[cfg(not(windows))]
fn which_notify_send() -> bool {
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|p| p.join("notify-send").is_file()))
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_GUID, NIF_INFO, NIIF_INFO, NIIF_RESPECT_QUIET_TIME, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW};

    /// A fixed identity for the icon, so a balloon can be shown on it. Tied to the exe path as Windows ties it.
    pub fn guid() -> u128 {
        let exe = std::env::current_exe().unwrap_or_default();
        let mut h: u128 = 0x6c1f2a9e0b7d4c35a8e4f1d27b93c650;
        for b in exe.to_string_lossy().to_lowercase().bytes() {
            h = (h ^ b as u128).wrapping_mul(0x0000000001000000000000000000013b);
        }
        h
    }

    fn data() -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.uFlags = NIF_GUID;
        nid.guidItem = windows_sys::core::GUID::from_u128(guid());
        nid
    }

    /// Removes an icon a force-closed copy left behind under the same identity.
    pub fn forget_icon() {
        unsafe { Shell_NotifyIconW(NIM_DELETE, &data()) };
    }

    fn copy_wide(into: &mut [u16], text: &str) {
        let n = into.len() - 1;
        for (slot, c) in into.iter_mut().zip(text.encode_utf16().take(n).chain(std::iter::repeat(0))) {
            *slot = c;
        }
    }

    pub fn balloon(title: &str, body: &str) -> bool {
        let mut nid = data();
        nid.uFlags |= NIF_INFO;
        nid.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
        copy_wide(&mut nid.szInfoTitle, title);
        copy_wide(&mut nid.szInfo, body);
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) != 0 }
    }
}
