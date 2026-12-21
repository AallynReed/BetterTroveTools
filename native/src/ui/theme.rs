//! DESIGN.md's "Lit Workbench" tokens. The accent is the user's and arrives at runtime as
//! the theme palette's `primary`; every accent pixel reads it from there.

use std::sync::atomic::{AtomicU8, Ordering};

use iced::border::Radius;
use iced::theme::Palette;
use iced::{Border, Color, Font, Theme};

const fn hex(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub const PAGE: Color = hex(0x121212);
pub const PANEL: Color = hex(0x1e1e1e);
pub const RAISED: Color = hex(0x2d2d30);
pub const HAIRLINE: Color = hex(0x333333);
pub const INK: Color = hex(0xe0e0e0);
pub const MUTED: Color = hex(0xa3adc2);
pub const PLACEHOLDER: Color = hex(0x7d8798);
pub const SUCCESS: Color = hex(0x4ade80);
pub const WARNING: Color = hex(0xfbbf24);
pub const DANGER: Color = hex(0xef4444);
pub const DANGER_INK: Color = hex(0xf87171);
pub const BETA: Color = hex(0xffd58a);
pub const BETA_FIELD: Color = Color::from_rgba(1.0, 184.0 / 255.0, 77.0 / 255.0, 0.18);
pub const DONATE: Color = hex(0xff6f91);
pub const WHITE: Color = Color::WHITE;
const DARK_INK: Color = hex(0x06222f);

pub const RADIUS_CONTROL: f32 = 8.0;
pub const RADIUS_SURFACE: f32 = 10.0;
pub const RADIUS_PILL: f32 = 999.0;

pub const S1: f32 = 4.0;
pub const S2: f32 = 8.0;
pub const S3: f32 = 12.0;
pub const S4: f32 = 16.0;
pub const S5: f32 = 24.0;
pub const S6: f32 = 32.0;

pub const CONTROL_HEIGHT: f32 = 34.0;
pub const SURFACE_PADDING: f32 = 14.0;
pub const VIEW_PADDING: f32 = 14.0;
pub const SURFACE_GAP: f32 = 16.0;
pub const CONTROL_GAP: f32 = 10.0;

pub const RAIL_WIDE: f32 = 260.0;
pub const RAIL_NARROW: f32 = 75.0;

/// The six type roles, at a 16px rem.
pub const FS_DISPLAY: f32 = 33.6;
pub const FS_TITLE: f32 = 24.0;
pub const FS_HEADING: f32 = 16.0;
pub const FS_BODY: f32 = 14.0;
pub const FS_LABEL: f32 = 12.0;
pub const FS_MICRO: f32 = 10.0;

/// Parses `#rrggbb`; `None` for anything else.
pub fn parse_hex(s: &str) -> Option<Color> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(h, 16).ok().map(hex)
}

pub fn to_hex(c: Color) -> String {
    let [r, g, b, _] = c.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub fn build(accent: Color) -> Theme {
    Theme::custom("Better Trove Tools", Palette { background: PAGE, text: INK, primary: accent, success: SUCCESS, warning: WARNING, danger: DANGER })
}

pub fn accent(theme: &Theme) -> Color {
    theme.palette().primary
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

fn luminance(c: Color) -> f32 {
    let ch = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b)
}

/// The ink that sits on a solid accent fill: whichever of white and #06222f contrasts more.
pub fn accent_ink(theme: &Theme) -> Color {
    let lum = luminance(accent(theme));
    let vs_white = 1.05 / (lum + 0.05);
    let vs_dark = (lum + 0.05) / (luminance(DARK_INK) + 0.05);
    if vs_dark >= vs_white {
        DARK_INK
    } else {
        WHITE
    }
}

pub fn border(color: Color, radius: f32) -> Border {
    Border { color, width: 1.0, radius: Radius::from(radius) }
}

// --- Font -------------------------------------------------------------------------------

/// The App font setting's choices, in the order Settings lists them.
pub const FONTS: [&str; 7] = ["system", "product-sans", "noto-sans", "inter", "roboto", "segoe-ui", "arial"];

static FONT: AtomicU8 = AtomicU8::new(0);

/// Applies the App font setting.
pub fn set_font(key: &str) {
    let index = FONTS.iter().position(|f| *f == key).unwrap_or(0);
    FONT.store(index as u8, Ordering::Relaxed);
}

/// Product Sans, regular weight only as the web has it: the web's four woff2 subsets
/// (latin, latin-ext, greek, cyrillic) converted and merged into one face.
pub const PRODUCT_SANS: &[u8] = include_bytes!("../../assets/fonts/product_sans.ttf");

pub fn font() -> Font {
    let name = match FONTS[FONT.load(Ordering::Relaxed) as usize % FONTS.len()] {
        "product-sans" => "Product Sans",
        "noto-sans" => "Noto Sans",
        "inter" => "Inter",
        "roboto" => "Roboto",
        "segoe-ui" => "Segoe UI",
        "arial" => "Arial",
        _ if cfg!(windows) => "Segoe UI",
        _ => return Font::DEFAULT,
    };
    Font::with_name(name)
}

pub fn weight(w: iced::font::Weight) -> Font {
    Font { weight: w, ..font() }
}
