//! Which blueprint parts a creature prefab binds to which sockets of which skeleton.

use std::sync::OnceLock;

use regex::bytes::Regex;
use serde_json::Value;

use crate::codexes::prefab;

const SKELETON: &str = ".skeleton.gr2";
const POLYMORPH_RIG: &str = "1.2";
const POLYMORPH_PARTS: &str = "1.18";

pub struct RigRefs {
    pub skeleton: String,
    /// `(blueprint basename, socket)` in the order the prefab lists them.
    pub parts: Vec<(String, String)>,
    pub scales: Vec<(String, f64)>,
    pub head_scale: f64,
}

/// The cheap check run before decoding a prefab.
pub fn mentions_skeleton(data: &[u8]) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\.skeleton\.gr2").unwrap()).is_match(data)
}

fn scale(v: &Value) -> f64 {
    v.as_f64().filter(|v| *v > 0.0 && *v <= 16.0).unwrap_or(1.0)
}

fn items(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        Value::Object(m) => m.values().collect(),
        _ => Vec::new(),
    }
}

/// The rig and parts of the `parts` component, a polymorph's form, or a skin's first skin data.
fn binding(p: &Value) -> Option<(&str, Vec<&Value>, f64)> {
    if p["kind"] == "object" {
        let skin = prefab::list(&p["fields"]["skinData"]).first()?;
        return Some((prefab::text(&skin["rig"]), items(&skin["parts"]), scale(&skin["headScale"])));
    }
    for c in prefab::list(&p["components"]) {
        let f = &c["fields"];
        if c["name"] == "parts" {
            return Some((prefab::text(&f["rig"]), items(&f["parts"]), 1.0));
        }
        if c["name"] == "polymorpheffect" && prefab::text(&f[POLYMORPH_RIG]).to_lowercase().ends_with(SKELETON) {
            return Some((prefab::text(&f[POLYMORPH_RIG]), items(&f[POLYMORPH_PARTS]), 1.0));
        }
    }
    None
}

/// A part's model, socket and scale. The name table names these fields only on skins.
fn part(p: &Value) -> (&str, &str, &Value) {
    let at = |name: &str, pos: &str| if p.get(name).is_some() { &p[name] } else { &p[pos] };
    (prefab::text(at("model", "0.0")), prefab::text(at("attachment", "0.1")), &p["0.3"])
}

fn upsert<T>(list: &mut Vec<(String, T)>, key: &str, value: T) {
    match list.iter_mut().find(|(k, _)| k == key) {
        Some(slot) => slot.1 = value,
        None => list.push((key.to_string(), value)),
    }
}

/// `None` for anything that isn't a creature.
pub fn rig_refs(p: &Value) -> Option<RigRefs> {
    let (rig, parts, head_scale) = binding(p)?;
    let skeleton = rig.rsplit('/').next().unwrap_or("").to_lowercase().strip_suffix(SKELETON)?.to_string();
    let mut out = RigRefs { skeleton, parts: Vec::new(), scales: Vec::new(), head_scale };
    for p in parts {
        let (model, socket, s) = part(p);
        let Some(ap) = socket.strip_prefix("AP_") else { continue };
        let model = model.replace('\\', "/").to_lowercase();
        let base = model.rsplit('/').next().unwrap_or("");
        let base = base.strip_suffix(".blueprint").unwrap_or(base);
        if base.is_empty() {
            continue;
        }
        upsert(&mut out.parts, base, ap.to_lowercase());
        upsert(&mut out.scales, base, scale(s));
    }
    if out.parts.is_empty() {
        return None;
    }
    out.scales.retain(|(_, v)| *v != 1.0);
    Some(out)
}
