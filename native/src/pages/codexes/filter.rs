//! Each codex's `filtered*` and `grouped*` computeds: search, select filters, required
//! stats, then the sort and grouping, producing indexes into the shared rows.

use super::model::{Codex, Row};
use super::search::{active, locale_cmp, parse};

#[derive(Debug, Clone, PartialEq)]
pub struct Filters {
    pub search: String,
    pub facets: [String; 2],
    pub stats: Vec<String>,
    pub ability: String,
}

impl Default for Filters {
    fn default() -> Self {
        Filters { search: String::new(), facets: ["All".into(), "All".into()], stats: Vec::new(), ability: String::new() }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Group {
    pub label: String,
    pub start: usize,
    pub len: usize,
    pub mastery: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    pub idx: Vec<u32>,
    /// Set for the grouped codexes (fish, badges, styles); ranges into `idx`.
    pub groups: Vec<Group>,
    pub mastery: i64,
}

pub fn operators(codex: Codex) -> &'static [&'static str] {
    match codex {
        Codex::Allies => &["author", "designer", "name", "ability", "desc", "category"],
        Codex::Mounts | Codex::Dragons => &["author", "designer", "name", "desc", "category"],
        Codex::Mementos => &["author", "designer", "name", "category", "source"],
        Codex::Recipes => &["name", "category", "ingredient", "output"],
        Codex::Items => &["name", "category", "unlock", "path"],
        Codex::Fish => &["name", "source", "rarity", "path"],
        Codex::Badges => &["name", "group", "tier", "category"],
        Codex::Styles => &["name", "family", "equipment"],
    }
}

pub fn grouped(codex: Codex) -> bool {
    matches!(codex, Codex::Fish | Codex::Badges | Codex::Styles)
}

fn facet_ok(codex: Codex, i: usize, want: &str, have: &str) -> bool {
    if want == "All" || want.is_empty() {
        return true;
    }
    match (codex, i, want) {
        (Codex::Badges, 0, "(none)") | (Codex::Styles, 0, "(none)") | (Codex::Badges, 1, "(uncategorized)") => have.is_empty(),
        _ => have == want,
    }
}

fn facets_used(codex: Codex) -> usize {
    match codex {
        Codex::Dragons => 0,
        Codex::Allies | Codex::Mounts | Codex::Mementos | Codex::Recipes | Codex::Items => 1,
        Codex::Fish | Codex::Badges | Codex::Styles => 2,
    }
}

pub fn shown(codex: Codex, rows: &[Row], f: &Filters) -> Shown {
    let query = active(&f.search).map(|sq| parse(&sq, operators(codex)));
    let mut idx: Vec<u32> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let base = match codex {
            Codex::Dragons => row.dragon,
            _ => !row.hidden,
        };
        if !base {
            continue;
        }
        if let Some(q) = &query {
            if !q.ops.iter().all(|(k, v)| row.op(k).contains(v.as_str())) {
                continue;
            }
            if !q.general.is_empty() && !row.general.contains(q.general.as_str()) {
                continue;
            }
        }
        if !(0..facets_used(codex)).all(|n| facet_ok(codex, n, &f.facets[n], &row.facets[n])) {
            continue;
        }
        if !f.stats.is_empty() && !f.stats.iter().all(|s| row.stats.iter().any(|(k, _, _)| k == s)) {
            continue;
        }
        idx.push(i as u32);
    }
    let r = |i: &u32| &rows[*i as usize];
    match codex {
        Codex::Allies if !f.stats.is_empty() => {
            let primary = &f.stats[0];
            let stat = |row: &Row| row.stats.iter().rev().find(|(k, _, _)| k == primary).map(|(_, v, p)| (*v, *p)).unwrap_or((0.0, false));
            idx.sort_by(|a, b| {
                let (va, pa) = stat(r(a));
                let (vb, pb) = stat(r(b));
                pb.cmp(&pa).then(vb.partial_cmp(&va).unwrap_or(std::cmp::Ordering::Equal))
            });
        }
        Codex::Badges => idx.sort_by(|a, b| {
            let (x, y) = (r(a), r(b));
            locale_cmp(&x.presort[0], &y.presort[0]).then_with(|| locale_cmp(&x.presort[1], &y.presort[1])).then(x.rank.cmp(&y.rank))
        }),
        Codex::Styles => idx.sort_by(|a, b| {
            let (x, y) = (r(a), r(b));
            locale_cmp(if x.facets[0].is_empty() { "~" } else { &x.facets[0] }, if y.facets[0].is_empty() { "~" } else { &y.facets[0] }).then_with(|| x.sort.cmp(&y.sort))
        }),
        _ => idx.sort_by(|a, b| r(a).sort.cmp(&r(b).sort)),
    }
    if codex == Codex::Allies && !f.ability.is_empty() {
        idx.retain(|i| r(i).abilities.iter().any(|a| *a == f.ability));
    }
    let mastery = idx.iter().map(|i| r(i).mastery).sum();
    if !grouped(codex) {
        return Shown { idx, groups: Vec::new(), mastery };
    }
    let mut labels: Vec<(String, Vec<u32>)> = Vec::new();
    for i in idx {
        let label = &r(&i).group;
        match labels.iter_mut().find(|(l, _)| l == label) {
            Some((_, list)) => list.push(i),
            None => labels.push((label.clone(), vec![i])),
        }
    }
    for (_, list) in labels.iter_mut() {
        if codex == Codex::Badges {
            list.sort_by(|a, b| r(a).rank.cmp(&r(b).rank).then_with(|| r(a).sort.cmp(&r(b).sort)));
        } else {
            list.sort_by(|a, b| r(a).sort.cmp(&r(b).sort));
        }
    }
    labels.sort_by(|a, b| locale_cmp(&a.0, &b.0));
    let mut out = Shown { mastery, ..Default::default() };
    for (label, list) in labels {
        let mastery = list.iter().map(|i| r(i).mastery).sum();
        out.groups.push(Group { label, start: out.idx.len(), len: list.len(), mastery });
        out.idx.extend(list);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, category: &str, stats: &[(&str, f64, bool)]) -> Row {
        Row {
            name: name.into(),
            sort: name.to_lowercase(),
            general: name.to_lowercase(),
            ops: vec![("name", name.to_lowercase()), ("category", category.to_lowercase())],
            facets: [category.into(), String::new()],
            stats: stats.iter().map(|(k, v, p)| (k.to_string(), *v, *p)).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn allies_sort_by_the_first_required_stat() {
        let rows = vec![row("b", "Store", &[("Light", 10.0, false)]), row("a", "Store", &[("Light", 5.0, true)]), row("c", "Store", &[("Light", 30.0, false)]), row("d", "Store", &[])];
        let f = Filters { stats: vec!["Light".into()], ..Default::default() };
        assert_eq!(shown(Codex::Allies, &rows, &f).idx, vec![1, 2, 0]);
        let f = Filters { search: "name:b".into(), ..Default::default() };
        assert_eq!(shown(Codex::Allies, &rows, &f).idx, vec![0]);
        let f = Filters { search: "zz".into(), facets: ["Store".into(), "All".into()], ..Default::default() };
        assert_eq!(shown(Codex::Allies, &rows, &f).idx.len(), 4);
    }

    /// `BTT_CODEX_BENCH=<codexes_cache folder> cargo test -p btt-native bench_keystroke -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_keystroke() {
        use super::super::model::ingest;
        let dir = std::path::PathBuf::from(std::env::var("BTT_CODEX_BENCH").expect("BTT_CODEX_BENCH"));
        for codex in Codex::ALL {
            let data = codex.data();
            let file = if codex == Codex::Dragons { "mounts" } else { codex.key() };
            let raw = std::fs::read(dir.join(format!("{file}_game_cache.json"))).unwrap();
            let started = std::time::Instant::now();
            let (rows, _) = ingest(data, serde_json::from_slice(&raw).unwrap()).unwrap();
            let ingest_ms = started.elapsed().as_secs_f64() * 1000.0;
            let mut worst: f64 = 0.0;
            for q in ["sw", "swo", "swor", "sword", "category:lootbox", "name:\"dragon coin\"", "a", ""] {
                let f = Filters { search: q.into(), ..Default::default() };
                let started = std::time::Instant::now();
                let s = shown(codex, &rows, &f);
                worst = worst.max(started.elapsed().as_secs_f64() * 1000.0);
                std::hint::black_box(s);
            }
            let all = shown(codex, &rows, &Filters::default());
            println!("{}: {} rows, {} shown, {} groups, ingest {ingest_ms:.1} ms, worst keystroke {worst:.2} ms", codex.key(), rows.len(), all.idx.len(), all.groups.len());
        }
    }

    #[test]
    fn grouped_codexes_sort_groups_and_members() {
        let mut rows = vec![row("Zed", "", &[]), row("Amy", "", &[]), row("Bob", "", &[])];
        rows[0].group = "Water".into();
        rows[1].group = "Lava".into();
        rows[2].group = "Water".into();
        let s = shown(Codex::Fish, &rows, &Filters::default());
        assert_eq!(s.idx, vec![1, 2, 0]);
        assert_eq!(s.groups.iter().map(|g| (g.label.as_str(), g.len)).collect::<Vec<_>>(), vec![("Lava", 1), ("Water", 2)]);
        let f = Filters { facets: ["(none)".into(), "All".into()], ..Default::default() };
        rows[0].facets[0] = "Gold".into();
        assert_eq!(shown(Codex::Badges, &rows, &f).idx.len(), 2);
    }
}
