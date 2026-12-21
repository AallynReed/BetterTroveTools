//! The client-side rules of web/js/mod_manager, kept free of UI so they can be tested.

use super::api::InstalledMod;

/// main.js `fuzzyMatchScore`: an in-order character match with streak bonuses.
pub fn fuzzy_score(haystack: &str, needle: &str) -> usize {
    let h: Vec<char> = haystack.to_lowercase().chars().collect();
    let n: Vec<char> = needle.to_lowercase().trim().chars().collect();
    if n.is_empty() {
        return 1;
    }
    let (hs, ns): (String, String) = (h.iter().collect(), n.iter().collect());
    if hs.contains(&ns) {
        return 100 + n.len();
    }
    let (mut hi, mut score, mut streak) = (0, 0, 0);
    for ch in n {
        let mut found = false;
        while hi < h.len() {
            if h[hi] == ch {
                found = true;
                streak += 1;
                score += 1 + streak;
                hi += 1;
                break;
            }
            streak = 0;
            hi += 1;
        }
        if !found {
            return 0;
        }
    }
    score
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    All,
    Enabled,
    Disabled,
    TroveDisabled,
    Conflicts,
    HasUpdates,
    Locked,
    Trovesaurus,
}

impl Status {
    pub const ALL: [Status; 8] = [Status::All, Status::Enabled, Status::Disabled, Status::TroveDisabled, Status::Conflicts, Status::HasUpdates, Status::Locked, Status::Trovesaurus];

    pub fn key(self) -> &'static str {
        match self {
            Status::All => "all",
            Status::Enabled => "enabled",
            Status::Disabled => "disabled",
            Status::TroveDisabled => "trove_disabled",
            Status::Conflicts => "conflicts",
            Status::HasUpdates => "has_updates",
            Status::Locked => "locked",
            Status::Trovesaurus => "trovesaurus_only",
        }
    }

    pub fn label_id(self) -> &'static str {
        match self {
            Status::All => "mod_manager.all_mods",
            Status::Enabled => "mod_manager.enabled_only",
            Status::Disabled => "mod_manager.disabled_only",
            Status::TroveDisabled => "mod_manager.disabled_by_trove",
            Status::Conflicts => "mod_manager.has_conflicts",
            Status::HasUpdates => "mod_manager.has_updates",
            Status::Locked => "mod_manager.locked_only",
            Status::Trovesaurus => "mod_manager.from_trovesaurus_only",
        }
    }

    pub fn from_key(key: &str) -> Status {
        Status::ALL.iter().copied().find(|s| s.key() == key).unwrap_or_default()
    }
}

/// A locked mod keeps its update flag but is never offered; Steam updates Workshop mods.
pub fn can_update(m: &InstalledMod) -> bool {
    m.has_update && !m.locked && !m.workshop
}

pub fn can_manage(m: &InstalledMod) -> bool {
    !m.workshop
}

pub fn active_conflict(m: &InstalledMod) -> bool {
    m.enabled && m.conflicts_with.iter().any(|c| c.enabled)
}

pub fn matches(m: &InstalledMod, query: &str, status: Status) -> bool {
    let term = query.trim().to_lowercase();
    if !term.is_empty() {
        let hay = format!("{} {}", m.name, m.author);
        let hit = m.name.to_lowercase().contains(&term) || m.author.to_lowercase().contains(&term) || fuzzy_score(&hay, &term) >= 4;
        if !hit {
            return false;
        }
    }
    match status {
        Status::All => true,
        Status::Enabled => m.enabled,
        Status::Disabled => !m.enabled,
        Status::TroveDisabled => m.disabled_by_trove,
        Status::Conflicts => active_conflict(m),
        Status::HasUpdates => can_update(m),
        Status::Locked => m.locked,
        Status::Trovesaurus => m.ts_url.is_some(),
    }
}

pub fn filtered(mods: &[InstalledMod], query: &str, status: Status) -> Vec<usize> {
    mods.iter().enumerate().filter(|(_, m)| matches(m, query, status)).map(|(i, _)| i).collect()
}

/// What each bulk action would touch among the selected mods (indices into `mods`).
#[derive(Debug, Default, PartialEq)]
pub struct Targets {
    pub enable: Vec<usize>,
    pub disable: Vec<usize>,
    pub update: Vec<usize>,
    pub lock: Vec<usize>,
    pub unlock: Vec<usize>,
    pub remove: Vec<usize>,
}

pub fn targets(mods: &[InstalledMod], selected: &std::collections::HashSet<String>) -> Targets {
    let mut t = Targets::default();
    for (i, m) in mods.iter().enumerate().filter(|(_, m)| selected.contains(&m.path)) {
        if m.enabled { t.disable.push(i) } else { t.enable.push(i) }
        if can_update(m) {
            t.update.push(i);
        }
        if can_manage(m) {
            if m.locked { t.unlock.push(i) } else { t.lock.push(i) }
            t.remove.push(i);
        }
    }
    t
}

/// After `name` was switched, every other mod's record of that conflict follows.
pub fn propagate_conflict(mods: &mut [InstalledMod], changed: usize) {
    let (name, on) = (mods[changed].name.clone(), mods[changed].enabled);
    for (i, m) in mods.iter_mut().enumerate() {
        if i == changed {
            continue;
        }
        if let Some(c) = m.conflicts_with.iter_mut().find(|c| c.name == name) {
            c.enabled = on;
        }
    }
}

/// Drops a mod and its name from everyone's conflicts.
pub fn remove_mod(mods: &mut Vec<InstalledMod>, path: &str) {
    let Some(i) = mods.iter().position(|m| m.path == path) else { return };
    let gone = mods.remove(i);
    for m in mods.iter_mut() {
        m.conflicts_with.retain(|c| c.name != gone.name);
    }
}

/// `v1.2` for `1.2`; an empty version stays empty.
pub fn mod_version(raw: &str) -> String {
    let v = raw.trim();
    if v.is_empty() {
        return String::new();
    }
    if v.starts_with(['v', 'V']) {
        v.to_string()
    } else {
        format!("v{v}")
    }
}

pub fn format_bytes(n: f64) -> String {
    if !n.is_finite() || n <= 0.0 {
        return String::new();
    }
    let units = ["B", "KB", "MB", "GB"];
    let (mut i, mut v) = (0, n);
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if v >= 10.0 || i == 0 {
        format!("{v:.0} {}", units[i])
    } else {
        format!("{v:.1} {}", units[i])
    }
}

/// `Math.trunc(n).toLocaleString()` for English: comma groups.
pub fn format_count(n: f64) -> String {
    if !n.is_finite() {
        return "0".into();
    }
    let v = n.trunc() as i64;
    let digits = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if v < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// The release date of an update note as `Mon D, YYYY`, empty when it does not parse.
pub fn short_date(iso: &str) -> String {
    let date = iso.get(..10).unwrap_or("");
    match chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d") {
        Ok(d) => d.format("%b %-d, %Y").to_string(),
        Err(_) => String::new(),
    }
}

/// The Steam tab's client-side sort and search over the whole Workshop list.
pub fn workshop_order(items: &[super::api::WorkshopItem], query: &str, sort: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let mut out: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, i)| q.is_empty() || [&i.title, &i.creator_name, &i.id].iter().any(|v| v.to_lowercase().contains(&q)))
        .map(|(n, _)| n)
        .collect();
    let cmp = |a: f64, b: f64| b.partial_cmp(&a).unwrap_or(std::cmp::Ordering::Equal);
    match sort {
        "popular" => out.sort_by(|a, b| cmp(items[*a].subscriptions, items[*b].subscriptions)),
        "new" => out.sort_by(|a, b| cmp(items[*a].created, items[*b].created)),
        "updated" => out.sort_by(|a, b| cmp(items[*a].updated, items[*b].updated)),
        "name" => out.sort_by(|a, b| items[*a].title.to_lowercase().cmp(&items[*b].title.to_lowercase())),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::api::{Conflict, WorkshopItem};
    use super::*;

    fn m(name: &str, enabled: bool) -> InstalledMod {
        InstalledMod {
            name: name.into(),
            author: "Someone".into(),
            author_id: String::new(),
            version: String::new(),
            enabled,
            disabled_by_trove: false,
            path: format!("C:/mods/{name}.tmod"),
            workshop: false,
            locked: false,
            has_conflicts: false,
            conflicts_with: Vec::new(),
            thumb: None,
            image: None,
            has_update: false,
            notes: None,
            ts_url: None,
            hub: None,
            beta: false,
        }
    }

    #[test]
    fn fuzzy_matches_like_the_web() {
        assert_eq!(fuzzy_score("Shadow Hunter", ""), 1);
        assert_eq!(fuzzy_score("Shadow Hunter", "hunt"), 104);
        assert_eq!(fuzzy_score("abc", "ac"), 2 + 2);
        assert_eq!(fuzzy_score("abc", "ab"), 104 - 2);
        assert_eq!(fuzzy_score("abc", "xyz"), 0);
        assert!(fuzzy_score("Shadow Hunter", "shdw") >= 4);
    }

    #[test]
    fn status_filters() {
        let mut a = m("A", true);
        a.conflicts_with = vec![Conflict { name: "B".into(), enabled: true }];
        let mut b = m("B", false);
        b.has_update = true;
        let mut c = m("C", true);
        c.has_update = true;
        c.locked = true;
        c.ts_url = Some("https://trovesaurus.com/mod=1".into());
        let mods = vec![a, b, c];
        assert_eq!(filtered(&mods, "", Status::All), vec![0, 1, 2]);
        assert_eq!(filtered(&mods, "", Status::Enabled), vec![0, 2]);
        assert_eq!(filtered(&mods, "", Status::Disabled), vec![1]);
        assert_eq!(filtered(&mods, "", Status::Conflicts), vec![0]);
        assert_eq!(filtered(&mods, "", Status::HasUpdates), vec![1]);
        assert_eq!(filtered(&mods, "", Status::Locked), vec![2]);
        assert_eq!(filtered(&mods, "", Status::Trovesaurus), vec![2]);
        assert_eq!(filtered(&mods, " b ", Status::All), vec![1]);
        assert_eq!(Status::from_key("trove_disabled"), Status::TroveDisabled);
        assert_eq!(Status::from_key("nonsense"), Status::All);
    }

    #[test]
    fn bulk_targets_and_workshop_rules() {
        let mut w = m("W", true);
        w.workshop = true;
        w.has_update = true;
        let mut l = m("L", false);
        l.locked = true;
        let mods = vec![w, l, m("X", true)];
        let sel = mods.iter().take(2).map(|m| m.path.clone()).collect();
        let t = targets(&mods, &sel);
        assert_eq!(t, Targets { enable: vec![1], disable: vec![0], update: vec![], lock: vec![], unlock: vec![1], remove: vec![1] });
    }

    #[test]
    fn conflicts_follow_toggles_and_deletes() {
        let mut a = m("A", true);
        a.conflicts_with = vec![Conflict { name: "B".into(), enabled: true }];
        let mut mods = vec![a, m("B", true)];
        mods[1].enabled = false;
        propagate_conflict(&mut mods, 1);
        assert!(!mods[0].conflicts_with[0].enabled);
        let path = mods[1].path.clone();
        remove_mod(&mut mods, &path);
        assert!(mods[0].conflicts_with.is_empty());
    }

    #[test]
    fn formatting() {
        assert_eq!(mod_version("1.2"), "v1.2");
        assert_eq!(mod_version("V3"), "V3");
        assert_eq!(mod_version("  "), "");
        assert_eq!(format_bytes(0.0), "");
        assert_eq!(format_bytes(512.0), "512 B");
        assert_eq!(format_bytes(1536.0), "1.5 KB");
        assert_eq!(format_bytes(20.0 * 1024.0 * 1024.0), "20 MB");
        assert_eq!(format_count(1234567.9), "1,234,567");
        assert_eq!(format_count(999.0), "999");
        assert_eq!(format_count(f64::NAN), "0");
        assert_eq!(short_date("2025-03-04T10:00:00Z"), "Mar 4, 2025");
        assert_eq!(short_date("soon"), "");
    }

    #[test]
    fn workshop_sorting() {
        let item = |id: &str, title: &str, subs: f64| WorkshopItem {
            id: id.into(),
            title: title.into(),
            creator: String::new(),
            creator_name: String::new(),
            preview_url: String::new(),
            subscriptions: subs,
            favorites: 0.0,
            created: 0.0,
            updated: 0.0,
            installed: false,
            subscribing: false,
        };
        let items = vec![item("1", "b", 5.0), item("2", "a", 9.0), item("33", "c", 1.0)];
        assert_eq!(workshop_order(&items, "", "popular"), vec![1, 0, 2]);
        assert_eq!(workshop_order(&items, "", "name"), vec![1, 0, 2]);
        assert_eq!(workshop_order(&items, "33", "popular"), vec![2]);
    }
}
