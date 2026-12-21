//! The codex search box, as the web views read it: `key:value` and `key:"two words"`
//! operators pulled out of the lowercased query, the rest matched as one general phrase.

use std::ops::Range;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Query {
    pub general: String,
    /// Operator values by key; a later operator of the same key replaces an earlier one.
    pub ops: Vec<(&'static str, String)>,
}

#[cfg(test)]
impl Query {
    pub fn op(&self, key: &str) -> Option<&str> {
        self.ops.iter().find(|(k, _)| *k == key).map(|(_, v)| v.as_str())
    }
}

/// The lowercased, trimmed query the web filters on, or `None` under three characters.
pub fn active(search: &str) -> Option<String> {
    let sq = search.to_lowercase().trim().to_string();
    (sq.chars().count() >= 3).then_some(sq)
}

/// `/(names):("([^"]+)"|([^\s]+))/g` over `sq`, each whole match removed once from the general
/// phrase. `designer` is read as `author`.
pub fn parse(sq: &str, names: &[&'static str]) -> Query {
    let mut general = sq.to_string();
    let mut ops: Vec<(&'static str, String)> = Vec::new();
    let mut i = 0;
    while i < sq.len() {
        match match_at(sq, i, names) {
            Some((name, end, value)) => {
                let whole = &sq[i..end];
                if let Some(p) = general.find(whole) {
                    general.replace_range(p..p + whole.len(), "");
                }
                let key = if name == "designer" { "author" } else { name };
                match ops.iter_mut().find(|(k, _)| *k == key) {
                    Some(slot) => slot.1 = value,
                    None => ops.push((key, value)),
                }
                i = end;
            }
            None => i += sq[i..].chars().next().map_or(1, char::len_utf8),
        }
    }
    Query { general: general.trim().to_string(), ops }
}

fn match_at(sq: &str, i: usize, names: &[&'static str]) -> Option<(&'static str, usize, String)> {
    let rest = &sq[i..];
    for name in names {
        let Some(after) = rest.strip_prefix(name).and_then(|r| r.strip_prefix(':')) else { continue };
        let at = i + rest.len() - after.len();
        if let Some(q) = after.strip_prefix('"') {
            if let Some(close) = q.find('"').filter(|c| *c > 0) {
                return Some((name, at + 1 + close + 1, q[..close].to_string()));
            }
        }
        let len = after.find(char::is_whitespace).unwrap_or(after.len());
        if len > 0 {
            return Some((name, at + len, after[..len].to_string()));
        }
    }
    None
}

/// Splits `text` into runs, `true` where it matches the trimmed `query` case-insensitively,
/// as the web's `<mark>` highlight does. Matching is per character so byte offsets stay valid.
pub fn runs(text: &str, query: &str) -> Vec<(Range<usize>, bool)> {
    let q: String = query.trim().to_lowercase();
    if q.is_empty() || text.is_empty() {
        return vec![(0..text.len(), false)];
    }
    let mut lower = String::with_capacity(text.len());
    let mut origin: Vec<(usize, usize)> = Vec::with_capacity(text.len());
    for (idx, c) in text.char_indices() {
        let end = idx + c.len_utf8();
        for l in c.to_lowercase() {
            for _ in 0..l.len_utf8() {
                origin.push((idx, end));
            }
            lower.push(l);
        }
    }
    let mut out = Vec::new();
    let mut plain_from = 0;
    let mut from = 0;
    while let Some(p) = lower[from..].find(&q) {
        let s = from + p;
        let e = s + q.len();
        let (start, _) = origin[s];
        let (_, end) = origin[e - 1];
        if start > plain_from {
            out.push((plain_from..start, false));
        }
        if end > start.max(plain_from) {
            out.push((start.max(plain_from)..end, true));
        }
        plain_from = end.max(plain_from);
        from = e;
    }
    if plain_from < text.len() {
        out.push((plain_from..text.len(), false));
    }
    if out.is_empty() {
        out.push((0..text.len(), false));
    }
    out
}

/// `String.prototype.localeCompare` close enough for game names: case-folded first.
pub fn locale_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALLY_OPS: &[&str] = &["author", "designer", "name", "ability", "desc", "category"];

    #[test]
    fn operators_come_out_of_the_query() {
        let q = parse("name:\"blue muzzy\" designer:joe fluffy", ALLY_OPS);
        assert_eq!(q.op("name"), Some("blue muzzy"));
        assert_eq!(q.op("author"), Some("joe"));
        assert_eq!(q.general, "fluffy");
        let q = parse("category:store category:chaotic", ALLY_OPS);
        assert_eq!(q.op("category"), Some("chaotic"));
        assert_eq!(q.general, "");
        let q = parse("name: x", ALLY_OPS);
        assert!(q.ops.is_empty());
        assert_eq!(q.general, "name: x");
        let q = parse("name:\"open", ALLY_OPS);
        assert_eq!(q.op("name"), Some("\"open"));
        let q = parse("xname:abc", ALLY_OPS);
        assert_eq!(q.op("name"), Some("abc"));
        assert_eq!(q.general, "x");
    }

    #[test]
    fn short_queries_do_not_filter() {
        assert_eq!(active("  ab "), None);
        assert_eq!(active(" ABC ").as_deref(), Some("abc"));
    }

    #[test]
    fn highlight_runs() {
        let r = runs("The Blue Muzzy blue", " BLUE");
        let parts: Vec<_> = r.iter().map(|(rg, on)| (&"The Blue Muzzy blue"[rg.clone()], *on)).collect();
        assert_eq!(parts, vec![("The ", false), ("Blue", true), (" Muzzy ", false), ("blue", true)]);
        assert_eq!(runs("abc", ""), vec![(0..3, false)]);
        let text = "İstanbul café";
        for (rg, _) in runs(text, "café") {
            let _ = &text[rg];
        }
        assert!(runs(text, "CAFÉ").iter().any(|(rg, on)| *on && &text[rg.clone()] == "café"));
    }
}
