//! What a voxel's `(type, w)` pair is called and which pairs the palette may write.

use std::sync::OnceLock;

use serde_json::{json, Value};

use crate::py;
use super::{kinds, qb};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Solid,
    Glass,
}

impl Class {
    fn name(self) -> &'static str {
        match self {
            Class::Solid => "solid",
            Class::Glass => "glass",
        }
    }
}

/// The five types Trove's UGC pipeline lets a modder author, in palette order.
pub const PALETTE_TYPES: [(u16, &str, Class); 5] =
    [(21, "Solid", Class::Solid), (18, "Glass", Class::Glass), (54, "Tiled Glass", Class::Glass), (55, "Glowing Solid", Class::Solid), (56, "Glowing Glass", Class::Glass)];

const SPECULAR_NAMES: [&str; 6] = ["Rough", "Metal", "Water", "Iridescent", "Waxy", "Wave"];
const NO_SPECULAR_TYPE: u16 = 55;
pub const GLASS_LEVELS: i64 = 8;
pub const PLACEHOLDER_TYPE: u16 = 39;
fn palette_entry(t: u16) -> Option<(&'static str, Class)> {
    PALETTE_TYPES.iter().find(|p| p.0 == t).map(|p| (p.1, p.2))
}

pub fn alpha_for_w(w: i64) -> i64 {
    16 + 32 * (w & 7)
}

/// The game ignores the stored colour of these.
pub fn is_procedural(t: u16) -> bool {
    !kinds::has_own_colour(t)
}

pub fn material_class(t: u16) -> Class {
    palette_entry(t).map(|e| e.1).unwrap_or(Class::Solid)
}

pub fn is_editable(t: u16) -> bool {
    palette_entry(t).is_some()
}

fn opacity_pct(w: i64) -> i64 {
    py::round_i64(alpha_for_w(w) as f64 / 255.0 * 100.0)
}

/// A human label for a `(type, w)` pair.
pub fn describe(t: u16, w: u8) -> String {
    let w = (w & 7) as i64;
    if let Some((label, class)) = palette_entry(t) {
        if class == Class::Glass {
            return format!("{label} - {}% opacity", opacity_pct(w));
        }
        if t == NO_SPECULAR_TYPE {
            return if w == 0 { label.to_string() } else { format!("{label} - unused finish {w}") };
        }
        return match SPECULAR_NAMES.get(w as usize) {
            Some(name) => format!("{label} - {name}"),
            None => format!("{label} - finish {w}"),
        };
    }
    let name = match kinds::name(t) {
        Some(name) => format!("{name} (type {t})"),
        None => format!("Type {t}"),
    };
    if kinds::is_drawn(t) {
        name
    } else {
        format!("{name} - not drawn in game")
    }
}

/// `validate_material`: clamp an incoming pair to what the palette can express.
pub fn validate_material(t: i128, w: i128) -> Result<(u16, u8), String> {
    let Some(t16) = u16::try_from(t).ok().filter(|&t| is_editable(t)) else {
        return Err(format!("Type {t} is not an editable material."));
    };
    let w = if material_class(t16) == Class::Glass {
        w.clamp(0, GLASS_LEVELS as i128 - 1)
    } else if t16 == NO_SPECULAR_TYPE {
        0
    } else {
        w.clamp(0, SPECULAR_NAMES.len() as i128 - 1)
    };
    Ok((t16, w as u8))
}

fn qb_hex(rgb: Option<(u8, u8, u8)>) -> Value {
    rgb.map(|(r, g, b)| json!(format!("#{r:02x}{g:02x}{b:02x}"))).unwrap_or(Value::Null)
}

/// `palette()`, as JSON text: it never changes.
pub fn palette_json() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    TEXT.get_or_init(|| {
        let types: Vec<Value> = PALETTE_TYPES
            .iter()
            .map(|&(t, label, class)| {
                let options: Vec<Value> = if class == Class::Glass {
                    (0..GLASS_LEVELS)
                        .map(|w| {
                            let a = alpha_for_w(w) as u8;
                            json!({"w": w, "label": format!("{}%", opacity_pct(w)), "alpha": a, "qb_map": "_a", "qb": qb_hex(Some((a, a, a)))})
                        })
                        .collect()
                } else if t == NO_SPECULAR_TYPE {
                    vec![json!({"w": 0, "label": SPECULAR_NAMES[0]})]
                } else {
                    SPECULAR_NAMES
                        .iter()
                        .enumerate()
                        .map(|(w, name)| json!({"w": w, "label": name, "qb_map": "_s", "qb": qb_hex(qb::specular_rgb(w as u8).map(|c| (c[0], c[1], c[2])))}))
                        .collect()
                };
                json!({"type": t, "label": label, "class": class.name(), "options": options, "qb_map": "_t", "qb": qb_hex(qb::type_rgb(t, 0).map(|c| (c[0], c[1], c[2])))})
            })
            .collect();
        crate::json::dumps(&json!({"types": types, "glass_levels": GLASS_LEVELS}))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(describe(18, 3), "Glass - 44% opacity");
        assert_eq!(describe(21, 9), "Solid - Metal");
        assert_eq!(describe(55, 2), "Glowing Solid - unused finish 2");
        assert_eq!(describe(21, 7), "Solid - finish 7");
        assert_eq!(describe(39, 0), "Fake air (type 39)");
        assert_eq!(describe(7, 0), "Sign (type 7) - not drawn in game");
        assert_eq!(describe(35, 0), "Type 35");
        assert_eq!(validate_material(21, 9), Ok((21, 5)));
        assert_eq!(validate_material(1, 0), Err("Type 1 is not an editable material.".into()));
    }
}
