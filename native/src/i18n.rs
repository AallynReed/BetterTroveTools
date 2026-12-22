//! web/js/i18n.js on the embedded locale files: a token is a symbolic id or English source
//! text, resolved through `_ui_ids.json`, the locale's `strings`, then its `content`.
//! Strings only the native shell uses live in native/locale and are checked by id first.

use std::collections::HashMap;
use std::sync::OnceLock;

use parking_lot::RwLock;
use serde_json::{Map, Value};

macro_rules! locales {
    ($($code:literal),*) => {
        pub const CODES: &[&str] = &[$($code),*];
        fn web_file(code: &str) -> Option<&'static str> {
            match code {
                $($code => Some(include_str!(concat!("../../web/assets/locale/", $code, ".json"))),)*
                _ => None,
            }
        }
        fn native_file(code: &str) -> Option<&'static str> {
            match code {
                $($code => Some(include_str!(concat!("../locale/", $code, ".json"))),)*
                _ => None,
            }
        }
    };
}

locales!("en_US", "de_DE", "es_ES", "fr_FR", "ja_JP", "ko_KR", "pt_PT", "ru_RU", "zh_CN");

const UI_IDS: &str = include_str!("../../web/assets/locale/_ui_ids.json");

struct Ids {
    by_norm: HashMap<String, String>,
    english: HashMap<String, String>,
}

fn ids() -> &'static Ids {
    static IDS: OnceLock<Ids> = OnceLock::new();
    IDS.get_or_init(|| {
        let v: Value = serde_json::from_str(UI_IDS).unwrap_or_default();
        let map = |key: &str| -> HashMap<String, String> {
            v.get(key).and_then(Value::as_object).map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()).unwrap_or_default()
        };
        Ids { by_norm: map("byNorm"), english: map("en") }
    })
}

#[derive(Default)]
struct Table {
    code: String,
    strings: Map<String, Value>,
    content: Map<String, Value>,
    native: Map<String, Value>,
}

fn strings_of(text: Option<&str>) -> (Map<String, Value>, Map<String, Value>) {
    let v: Value = text.and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    let obj = |k: &str| v.get(k).and_then(Value::as_object).cloned().unwrap_or_default();
    (obj("strings"), obj("content"))
}

fn load(code: &str) -> Table {
    let (strings, content) = strings_of(web_file(code));
    let (native, _) = strings_of(native_file(code));
    Table { code: code.to_string(), strings, content, native }
}

fn native_english() -> &'static Map<String, Value> {
    static EN: OnceLock<Map<String, Value>> = OnceLock::new();
    EN.get_or_init(|| strings_of(native_file("en_US")).0)
}

#[cfg(not(test))]
fn active() -> &'static RwLock<Option<Table>> {
    static ACTIVE: RwLock<Option<Table>> = RwLock::new(None);
    &ACTIVE
}

/// Tests run in parallel, one thread each, so each test gets its own language.
#[cfg(test)]
fn active() -> &'static RwLock<Option<Table>> {
    thread_local!(static ACTIVE: &'static RwLock<Option<Table>> = Box::leak(Box::new(RwLock::new(None))));
    ACTIVE.with(|a| *a)
}

/// Switches the language; unknown codes fall back to English.
pub fn set_language(code: &str) {
    let code = if web_file(code).is_some() { code } else { "en_US" };
    if active().read().as_ref().is_some_and(|t| t.code == code) {
        return;
    }
    *active().write() = Some(load(code));
}

pub fn language() -> String {
    active().read().as_ref().map(|t| t.code.clone()).unwrap_or_else(|| "en_US".into())
}

pub struct Language {
    pub code: &'static str,
    pub name: String,
    pub percent: i64,
}

/// The shipped languages with their own names and how complete each is, read once. Same
/// figures and order as core's `get_available_languages`: English first at 100%, then by name.
pub fn languages() -> &'static [Language] {
    static ALL: OnceLock<Vec<Language>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<Language> = CODES
            .iter()
            .map(|code| {
                let v: Value = web_file(code).and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
                let named = |p: &str| v.pointer(p).and_then(Value::as_str).filter(|s| !s.is_empty());
                let name = named("/meta/name").or_else(|| named("/language_name")).unwrap_or(code).to_string();
                let percent = if *code == "en_US" { 100 } else { btt_core::app::completion(&v) };
                Language { code, name, percent }
            })
            .collect();
        all.sort_by(|a, b| (a.code != "en_US", &a.name).cmp(&(b.code != "en_US", &b.name)));
        all
    })
}

fn present(v: &Value) -> bool {
    match v {
        Value::String(s) => !s.is_empty(),
        Value::Object(m) => !m.is_empty(),
        _ => false,
    }
}

/// The translation for `token`, still a plural object when it is one.
fn resolve(token: &str) -> Value {
    let guard = active().read();
    let empty = Table::default();
    let table = guard.as_ref().unwrap_or(&empty);
    let ids = ids();
    if let Some(v) = table.native.get(token).filter(|v| present(v)).or_else(|| native_english().get(token)) {
        return v.clone();
    }
    let id = if ids.english.contains_key(token) { Some(token.to_string()) } else { ids.by_norm.get(&norm(token)).cloned() };
    if let Some(id) = id {
        let english = ids.english.get(&id);
        if let Some(v) = table.strings.get(&id).filter(|v| present(v)) {
            return v.clone();
        }
        if let Some(v) = english.and_then(|e| table.content.get(e)).filter(|v| present(v)) {
            return v.clone();
        }
        return Value::String(english.cloned().unwrap_or(id));
    }
    table.content.get(token).filter(|v| present(v)).cloned().unwrap_or_else(|| Value::String(token.to_string()))
}

fn norm(s: &str) -> String {
    decode_entities(s).trim().to_string()
}

fn flatten(v: Value) -> String {
    match v {
        Value::String(s) => s,
        Value::Object(m) => m.get("other").or_else(|| m.get("one")).or_else(|| m.values().next()).and_then(Value::as_str).unwrap_or_default().to_string(),
        other => other.to_string(),
    }
}

/// `token` in the active language, as plain text.
pub fn t(token: &str) -> String {
    clean(&flatten(resolve(token)))
}

/// `t` with `{name}` placeholders filled.
pub fn tf(token: &str, params: &[(&str, &str)]) -> String {
    interpolate(&t(token), params)
}

/// The plural form for `count`, with `{count}` and `params` filled.
pub fn tn(token: &str, count: i64, params: &[(&str, &str)]) -> String {
    let value = match resolve(token) {
        Value::Object(m) => {
            let cat = plural_category(&language(), count);
            m.get(cat).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| flatten(Value::Object(m)))
        }
        other => flatten(other),
    };
    let count_text = count.to_string();
    let mut all = vec![("count", count_text.as_str())];
    all.extend_from_slice(params);
    interpolate(&clean(&value), &all)
}

/// CLDR cardinal categories for the shipped languages.
fn plural_category(code: &str, n: i64) -> &'static str {
    let n = n.unsigned_abs();
    match code.split('_').next().unwrap_or("") {
        "ja" | "ko" | "zh" => "other",
        "fr" | "pt" => {
            if n <= 1 {
                "one"
            } else {
                "other"
            }
        }
        "ru" => {
            let (m10, m100) = (n % 10, n % 100);
            if m10 == 1 && m100 != 11 {
                "one"
            } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                "few"
            } else {
                "many"
            }
        }
        _ => {
            if n == 1 {
                "one"
            } else {
                "other"
            }
        }
    }
}

pub fn interpolate(s: &str, params: &[(&str, &str)]) -> String {
    let mut out = s.to_string();
    for (k, v) in params {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// Locale text may carry entities and a little markup: keep the text, drop the tags.
fn clean(s: &str) -> String {
    if !s.contains('<') && !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        match rest[open..].find('>') {
            Some(close) => {
                let tag = rest[open + 1..open + close].trim().to_ascii_lowercase();
                if tag.starts_with("br") {
                    out.push('\n');
                }
                rest = &rest[open + close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    decode_entities(&out)
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp..];
        let Some(semi) = tail.find(';').filter(|i| *i <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let name = &tail[1..semi];
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ if name.starts_with("#x") || name.starts_with("#X") => u32::from_str_radix(&name[2..], 16).ok().and_then(char::from_u32),
            _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_english_resolve() {
        set_language("en_US");
        assert_eq!(t("nav.gems_and_builds"), "Gems & Builds");
        assert_eq!(t("Home"), "Home");
        assert_eq!(t("not a known string at all"), "not a known string at all");
        set_language("pt_PT");
        assert_ne!(t("nav.settings"), "Settings");
        assert_eq!(t("nav.settings"), t("Settings"));
        assert_eq!(t("native.gems.change_stat"), "Alterar estatística");
        assert_eq!(t("native.hardware_acceleration"), "Aceleração por hardware");
        set_language("en_US");
    }

    #[test]
    fn markup_and_plurals() {
        assert_eq!(clean("a<br>b &amp; <b>c</b>"), "a\nb & c");
        assert_eq!(plural_category("ru_RU", 22), "few");
        assert_eq!(plural_category("ru_RU", 11), "many");
        assert_eq!(plural_category("ja_JP", 1), "other");
        assert_eq!(interpolate("Version {version}", &[("version", "1.2")]), "Version 1.2");
    }

    #[test]
    fn languages_match_core() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/assets/locale");
        let core: Vec<(String, String, i64)> = btt_core::app::available_languages(&dir)
            .iter()
            .map(|l| (l["code"].as_str().unwrap_or_default().to_string(), l["name"].as_str().unwrap_or_default().to_string(), l["percent"].as_i64().unwrap_or(-1)))
            .collect();
        let ours: Vec<(String, String, i64)> = languages().iter().map(|l| (l.code.to_string(), l.name.clone(), l.percent)).collect();
        assert_eq!(ours, core);
        assert_eq!(ours[0].2, 100);
    }
}
