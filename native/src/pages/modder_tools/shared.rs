//! web/js/modder_tools/shared.js and the small pure helpers the tabs share.

/// The categories a mod can carry, in the web's order.
pub const TAGS: [&str; 16] = [
    "Allies", "Banners", "Boats and Sails", "Cosmetics", "Costumes", "Dragons", "Fishing", "GUI", "Helmets", "Language", "Mag Riders", "Mounts", "NPCs", "Utility",
    "Waypoint", "Wings",
];

pub const SUBTYPES: [&str; 18] = [
    "Bard", "Boomeranger", "Candy Barbarian", "Chloromancer", "Dino Tamer", "Dracolyte", "Fae Trickster", "Gunslinger", "Ice Sage", "Knight", "Lunar Lancer",
    "Neon Ninja", "Pirate Captain", "Revenant", "Shadow Hunter", "Solarion", "Tomb Raiser", "Vanguardian",
];

pub const NOTES_MAX: usize = 220;

pub fn normalize_internal_path(value: &str) -> String {
    value.replace('\\', "/").trim().to_lowercase()
}

fn clean_title(title: &str) -> String {
    title.chars().filter(|c| !r#"\/*?:"<>|"#.contains(*c)).collect::<String>().trim().to_string()
}

pub fn config_internal_path(title: &str) -> String {
    format!("ui/{}.cfg", clean_title(title))
}

pub fn config_display_name(title: &str) -> String {
    let clean = clean_title(title);
    format!("{}.cfg", if clean.is_empty() { "config" } else { &clean })
}

pub fn preview_internal_path(title: &str, source_name: &str) -> String {
    let lower = source_name.to_lowercase();
    let ext = [".png", ".jpg", ".jpeg"].into_iter().find(|e| lower.ends_with(e)).unwrap_or(".png");
    format!("ui/{}{}", clean_title(title), ext)
}

pub fn has_illegal_title_chars(value: &str) -> bool {
    value.trim().chars().any(|c| r#"<>:"/\|?*"#.contains(c))
}

/// `validateSpecialFileSelections`: an i18n id, or `None` when the selection is fine.
pub fn validate_special<'a>(internal_paths: impl IntoIterator<Item = &'a str>, preview_name: &str, has_preview: bool, has_config: bool, title: &str) -> Option<&'static str> {
    let mut seen: Vec<String> = Vec::new();
    for p in internal_paths {
        let p = normalize_internal_path(p);
        if p.is_empty() {
            continue;
        }
        if seen.contains(&p) {
            return Some("modder_tools.same_file_path_added_more_than_once");
        }
        seen.push(p);
    }
    let mod_config = normalize_internal_path(&config_internal_path(title));
    if has_config && seen.contains(&mod_config) {
        return Some("modder_tools.default_cfg_must_use_config_option");
    }
    if has_preview && seen.contains(&normalize_internal_path(&preview_internal_path(title, preview_name))) {
        return Some("modder_tools.preview_image_path_cannot_also_be_includ_01ba5d");
    }
    let mut cfgs: Vec<&String> = seen.iter().filter(|p| p.ends_with(".cfg")).collect();
    if has_config {
        cfgs.push(&mod_config);
    }
    match cfgs.as_slice() {
        [] => None,
        [one] if **one == mod_config => None,
        [_] => Some("modder_tools.default_cfg_must_use_config_option"),
        _ => Some("modder_tools.only_one_config_file_per_mod"),
    }
}

/// build.js `cleanInternalPath`: a typed path made relative and tidy, or `None` if unsafe.
pub fn clean_internal_path(value: &str) -> Option<String> {
    let parts: Vec<&str> = value.split(['/', '\\']).map(str::trim).filter(|p| !p.is_empty() && *p != ".").collect();
    if parts.is_empty() || parts.iter().any(|p| *p == ".." || p.contains(':')) {
        return None;
    }
    Some(parts.join("/"))
}

/// steam.js `formatSize`.
pub fn format_size(bytes: f64) -> String {
    let n = if bytes.is_finite() { bytes } else { 0.0 };
    if n < 1024.0 {
        format!("{} B", n as i64)
    } else if n < 1024.0 * 1024.0 {
        format!("{:.1} KB", n / 1024.0)
    } else {
        format!("{:.2} MB", n / 1024.0 / 1024.0)
    }
}

/// A comma separated list, trimmed, empties dropped.
pub fn split_list(s: &str, sep: char) -> Vec<String> {
    s.split(sep).map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect()
}

/// The last `max` entries of an ordered set where re-adding moves an entry to the end.
pub fn pin(pinned: &mut Vec<String>, path: &str, max: usize) {
    pinned.retain(|p| p != path);
    pinned.push(path.to_string());
    if pinned.len() > max {
        let cut = pinned.len() - max;
        pinned.drain(..cut);
    }
}

/// Base64 data of a `data:...;base64,` URL.
pub fn data_url_bytes(url: &str) -> Result<Vec<u8>, String> {
    use base64::Engine;
    let (_, data) = url.split_once(',').ok_or_else(|| "the image data was not a data URL".to_string())?;
    base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_paths_follow_shared_js() {
        assert_eq!(validate_special(["ui/a.swf", "UI\\A.swf"], "", false, false, "T"), Some("modder_tools.same_file_path_added_more_than_once"));
        assert_eq!(validate_special(["ui/t.png"], "pic.PNG", true, false, "T"), Some("modder_tools.preview_image_path_cannot_also_be_includ_01ba5d"));
        assert_eq!(validate_special(["ui/T.cfg"], "", false, false, "T"), None);
        assert_eq!(validate_special(["ui/other.cfg"], "", false, false, "T"), Some("modder_tools.default_cfg_must_use_config_option"));
        assert_eq!(validate_special(["ui/t.cfg"], "", false, true, "T"), Some("modder_tools.default_cfg_must_use_config_option"));
        assert_eq!(validate_special(["a.cfg", "b.cfg"], "", false, false, "T"), Some("modder_tools.only_one_config_file_per_mod"));
        assert_eq!(validate_special(["", "ui/x.swf"], "", true, true, "T"), None);
    }

    #[test]
    fn names_follow_the_backend() {
        assert_eq!(config_internal_path(" a?b "), "ui/ab.cfg");
        assert_eq!(config_display_name("?"), "config.cfg");
        assert_eq!(preview_internal_path("My Mod", "pic.PNG.JPG"), "ui/My Mod.jpg");
        assert_eq!(preview_internal_path("My Mod", "pic.gif"), "ui/My Mod.png");
        assert_eq!(preview_internal_path("M", "x.JPEG"), "ui/M.jpeg");
        assert!(has_illegal_title_chars("a:b"));
        assert!(!has_illegal_title_chars("My Mod"));
    }

    #[test]
    fn typed_paths_are_cleaned() {
        assert_eq!(clean_internal_path(" ui\\ ./hud.swf "), Some("ui/hud.swf".into()));
        assert_eq!(clean_internal_path("../x"), None);
        assert_eq!(clean_internal_path("C:/x"), None);
        assert_eq!(clean_internal_path("//"), None);
    }

    #[test]
    fn sizes_and_lists() {
        assert_eq!(format_size(512.0), "512 B");
        assert_eq!(format_size(2048.0), "2.0 KB");
        assert_eq!(format_size(3.5 * 1024.0 * 1024.0), "3.50 MB");
        assert_eq!(split_list(" a, ,b ", ','), vec!["a", "b"]);
        let mut p = vec!["a".to_string(), "b".to_string()];
        pin(&mut p, "a", 2);
        pin(&mut p, "c", 2);
        assert_eq!(p, vec!["a", "c"]);
        assert_eq!(data_url_bytes("data:text/plain;base64,aGk=").unwrap(), b"hi");
    }
}
