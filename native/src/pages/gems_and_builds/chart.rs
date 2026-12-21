//! The Star Chart as star_chart.js builds it: nodes, links, build codes, selection rules and
//! the summary, then the scene the pan and zoom surface draws.

use std::collections::{HashMap, HashSet};

use iced::widget::canvas::{path, Frame, Path, Stroke};
use iced::{Color, Point, Rectangle, Theme};
use serde_json::{Map, Value};

use crate::ui::canvas::Scene;
use crate::ui::theme::*;

pub const CONSTELLATIONS: [&str; 3] = ["Combat", "Gathering", "Pve"];
/// `(minor, major)` hues per constellation: chart data colours, as on the web.
const HUES: [(u32, u32); 3] = [(0xFF8F00, 0xD84315), (0x00695C, 0x558B2F), (0x6A1B9A, 0x283593)];
const REPLACEMENT_GOLD: u32 = 0xd8ab45;
const CHART_Y_OFFSET: f64 = -130.0;
const CHART_SPACING_SCALE: f64 = 0.92;
const PREFIX: &str = "SC:";
pub const ANCHOR_R: f32 = 18.0;
const ROOT_SIZE: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Root,
    Minor,
    Major,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stat {
    pub name: String,
    pub value: f64,
    pub percentage: bool,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub path: String,
    pub kind: Kind,
    pub type_name: String,
    pub name: String,
    pub constellation: String,
    pub description: String,
    pub stats: Vec<Stat>,
    pub abilities: Vec<String>,
    pub obtainables: Vec<String>,
    pub overwrites: Vec<String>,
    pub constell: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub pos: Option<(f32, f32)>,
}

impl Node {
    pub fn title(&self) -> &str {
        if self.name.is_empty() {
            &self.constellation
        } else {
            &self.name
        }
    }

    fn radius(&self) -> f32 {
        if self.kind == Kind::Major {
            13.0
        } else {
            8.0
        }
    }
}

#[derive(Debug, Clone)]
pub struct Line {
    pub from: (f32, f32),
    pub to: (f32, f32),
    /// The child the link leads to; `None` for the origin-to-root links.
    pub node: Option<usize>,
}

#[derive(Debug, Default)]
pub struct Chart {
    pub nodes: Vec<Node>,
    index: HashMap<String, usize>,
    /// Non-root nodes sorted by path: a node's build code id is its place here.
    selectable: Vec<usize>,
    code_id: HashMap<usize, usize>,
    pub lines: Vec<Line>,
    pub origin: (f32, f32),
    pub roots: Vec<usize>,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().map(|s| s.as_str().map(str::to_string).unwrap_or_else(|| s.to_string())).collect()).unwrap_or_default()
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

impl Chart {
    pub fn build(data: &Map<String, Value>, origin: (f64, f64)) -> Result<Chart, String> {
        let offset = |c: (f64, f64)| -> (f32, f32) {
            let (dx, dy) = (c.0 - origin.0, c.1 - origin.1);
            ((origin.0 + dx * CHART_SPACING_SCALE) as f32, (origin.1 + dy * CHART_SPACING_SCALE + CHART_Y_OFFSET) as f32)
        };
        let mut chart = Chart { origin: offset(origin), ..Default::default() };
        for (ci, name) in CONSTELLATIONS.iter().enumerate() {
            let Some(root) = data.get(*name) else { continue };
            let r = chart.register(root, ci, None, &offset)?;
            chart.roots.push(r);
            if let Some(p) = chart.nodes[r].pos {
                chart.lines.push(Line { from: chart.origin, to: p, node: None });
            }
        }
        let mut selectable: Vec<usize> = (0..chart.nodes.len()).filter(|i| chart.nodes[*i].kind != Kind::Root).collect();
        selectable.sort_by(|a, b| chart.nodes[*a].path.cmp(&chart.nodes[*b].path));
        chart.code_id = selectable.iter().enumerate().map(|(id, n)| (*n, id)).collect();
        chart.selectable = selectable;
        if chart.nodes.is_empty() {
            return Err("get_calculated_star_chart returned no constellations".into());
        }
        Ok(chart)
    }

    fn register(&mut self, star: &Value, constell: usize, parent: Option<usize>, offset: &dyn Fn((f64, f64)) -> (f32, f32)) -> Result<usize, String> {
        let path = star.get("Path").and_then(Value::as_str).ok_or("a star chart node has no Path")?.to_string();
        let type_name = text(star, "Type");
        let kind = match type_name.as_str() {
            "Root" => Kind::Root,
            "Major" => Kind::Major,
            _ => Kind::Minor,
        };
        let stats = star
            .get("Stats")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|s| Stat { name: text(s, "name"), value: s.get("value").and_then(Value::as_f64).unwrap_or(0.0), percentage: s.get("percentage").and_then(Value::as_bool).unwrap_or(false) }).collect())
            .unwrap_or_default();
        let pos = star.get("Coords").and_then(Value::as_array).and_then(|c| Some((c.first()?.as_f64()?, c.get(1)?.as_f64()?))).map(offset);
        let idx = self.nodes.len();
        self.nodes.push(Node {
            path: path.clone(),
            kind,
            type_name,
            name: text(star, "Name"),
            constellation: text(star, "Constellation"),
            description: text(star, "Description"),
            stats,
            abilities: strings(star.get("Abilities")),
            obtainables: strings(star.get("Obtainables")),
            overwrites: strings(star.get("Overwrites")),
            constell,
            parent,
            children: Vec::new(),
            pos,
        });
        self.index.insert(path, idx);
        if let Some(kids) = star.get("Stars").and_then(Value::as_array) {
            for child in kids {
                let c = self.register(child, constell, Some(idx), offset)?;
                self.nodes[idx].children.push(c);
                if let (Some(a), Some(b)) = (self.nodes[idx].pos, self.nodes[c].pos) {
                    self.lines.push(Line { from: a, to: b, node: Some(c) });
                }
            }
        }
        Ok(idx)
    }

    pub fn find(&self, path: &str) -> Option<usize> {
        self.index.get(path).copied()
    }

    fn selectable_path(&self, path: &str) -> Option<usize> {
        self.find(path).filter(|i| self.nodes[*i].kind != Kind::Root)
    }

    fn parent_selectable(&self, i: usize) -> Option<usize> {
        self.nodes[i].parent.filter(|p| self.nodes[*p].kind != Kind::Root)
    }

    /// Every distinct stat name, sorted by its translation as the highlight list is.
    pub fn stat_names(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut names: Vec<String> = self.nodes.iter().flat_map(|n| n.stats.iter().map(|s| s.name.trim().to_string())).filter(|n| !n.is_empty() && seen.insert(n.clone())).collect();
        names.sort_by_key(|n| crate::i18n::t(n));
        names
    }

    // --- Build codes ---------------------------------------------------------------------

    pub fn encode(&self, sel: &Selection) -> String {
        let chosen: Vec<usize> = sel.order.iter().copied().filter(|i| self.nodes[*i].kind != Kind::Root).collect();
        let mut ids: Vec<usize> = chosen
            .iter()
            .filter(|p| {
                let path = &self.nodes[**p].path;
                !chosen.iter().any(|o| o != *p && self.nodes[*o].path.starts_with(&format!("{path}.")))
            })
            .filter_map(|p| self.code_id.get(p).copied())
            .collect();
        ids.sort_unstable();
        if ids.is_empty() {
            return String::new();
        }
        let bytes: Vec<u8> = ids.iter().map(|i| *i as u8).collect();
        format!("{PREFIX}{}", b64_encode(&bytes).replace('+', "-").replace('/', "_").trim_end_matches('=').to_string())
    }

    fn expand(&self, start: usize, into: &mut Ordered) {
        let mut cur = Some(start);
        while let Some(i) = cur.filter(|i| self.nodes[*i].kind != Kind::Root) {
            if !into.insert(i) {
                break;
            }
            cur = self.parent_selectable(i);
        }
    }

    fn compact(&self, token: &str) -> Option<usize> {
        let t = token.trim().to_lowercase();
        let mut chars = t.chars();
        let root = match chars.next()? {
            'c' => "combat",
            'g' => "gathering",
            'p' => "pve",
            _ => return None,
        };
        let mut path = root.to_string();
        let rest: Vec<char> = chars.collect();
        let mut i = 0;
        while i < rest.len() {
            let c = rest[i];
            let class = |c: char| if c.is_ascii_lowercase() { 1 } else if c.is_ascii_digit() { 2 } else { 0 };
            if class(c) == 0 {
                i += 1;
                continue;
            }
            let start = i;
            while i < rest.len() && class(rest[i]) == class(c) {
                i += 1;
            }
            path.push('.');
            path.extend(&rest[start..i]);
        }
        self.selectable_path(&path)
    }

    /// The node set a code names, in the order star_chart.js collects it.
    pub fn decode(&self, code: &str) -> Vec<usize> {
        let trimmed = code.trim();
        let mut out = Ordered::default();
        if trimmed.is_empty() {
            return out.list;
        }
        if trimmed.starts_with(PREFIX) || trimmed.starts_with("v2:") {
            let payload = &trimmed[trimmed.find(':').map_or(0, |i| i + 1)..];
            if payload.contains('|') {
                for token in payload.split('|') {
                    if let Some(p) = self.compact(token) {
                        self.expand(p, &mut out);
                    }
                }
                return out.list;
            }
            let mut normal = payload.replace('-', "+").replace('_', "/");
            normal.push_str(&"=".repeat((4 - normal.len() % 4) % 4));
            let Some(bytes) = atob(&normal) else { return Vec::new() };
            for b in bytes {
                if let Some(p) = self.selectable.get(b as usize) {
                    self.expand(*p, &mut out);
                }
            }
            return out.list;
        }
        let Some(bytes) = atob(trimmed) else { return Vec::new() };
        let decoded: String = bytes.iter().map(|b| *b as char).collect();
        for part in decoded.split('$') {
            if let Some(p) = self.selectable_path(part.trim()) {
                out.insert(p);
            }
        }
        out.list
    }

    /// A code's paths sorted and joined, for matching saved templates.
    pub fn normalize(&self, code: &str) -> String {
        let mut paths: Vec<&str> = self.decode(code).iter().map(|i| self.nodes[*i].path.as_str()).collect();
        paths.sort_unstable();
        paths.join("$")
    }

    /// `loadCode`: `None` when the code names no node, else `(loaded, skipped)`.
    pub fn load(&self, code: &str, sel: &mut Selection, limit: usize) -> Option<(usize, usize)> {
        let mut paths = self.decode(code);
        if paths.is_empty() {
            return None;
        }
        sel.clear();
        paths.sort_by_key(|i| self.nodes[*i].path.split('.').count());
        let (mut loaded, mut skipped) = (0, 0);
        for p in paths {
            if sel.len() < limit && !sel.has(p) {
                sel.add(p);
                loaded += 1;
            } else {
                skipped += 1;
            }
        }
        Some((loaded, skipped))
    }

    // --- Selection -----------------------------------------------------------------------

    pub fn click(&self, i: usize, sel: &mut Selection, limit: usize) -> Click {
        if sel.has(i) {
            self.deselect(i, sel);
            return Click::Off;
        }
        let mut add = Vec::new();
        let mut cur = Some(i);
        while let Some(p) = cur.filter(|p| !sel.has(*p)) {
            add.push(p);
            cur = self.parent_selectable(p);
        }
        if sel.len() + add.len() > limit {
            return Click::Limit;
        }
        add.into_iter().for_each(|p| sel.add(p));
        Click::On
    }

    pub fn deselect(&self, i: usize, sel: &mut Selection) {
        sel.remove(i);
        for c in self.nodes[i].children.clone() {
            self.deselect(c, sel);
        }
    }

    /// Adds every node of a constellation (or of all of them); true when the limit stopped it.
    pub fn select_all(&self, constell: Option<usize>, sel: &mut Selection, limit: usize) -> bool {
        let mut hit = false;
        for (i, n) in self.nodes.iter().enumerate() {
            if n.kind != Kind::Root && constell.is_none_or(|c| c == n.constell) && !sel.has(i) {
                if sel.len() >= limit {
                    hit = true;
                    continue;
                }
                sel.add(i);
            }
        }
        hit
    }

    // --- Summary -------------------------------------------------------------------------

    pub fn overwritten(&self, sel: &Selection) -> HashSet<usize> {
        sel.order.iter().flat_map(|i| self.nodes[*i].overwrites.iter()).filter_map(|p| self.find(p)).collect()
    }

    pub fn summary(&self, sel: &Selection) -> Summary {
        let ow = self.overwritten(sel);
        let active: Vec<usize> = sel.order.iter().copied().filter(|i| !ow.contains(i)).collect();
        let mut s = Summary::default();
        for i in &active {
            for stat in &self.nodes[*i].stats {
                match s.stats.iter_mut().find(|(n, pct, _)| *n == stat.name && *pct == stat.percentage) {
                    Some(e) => e.2 += stat.value,
                    None => s.stats.push((stat.name.clone(), stat.percentage, stat.value)),
                }
            }
        }
        for i in &active {
            s.abilities.extend(self.nodes[*i].abilities.iter().cloned());
        }
        for i in &active {
            for o in &self.nodes[*i].obtainables {
                match s.obtainables.iter_mut().find(|(n, _)| n == o) {
                    Some(e) => e.1 += 1,
                    None => s.obtainables.push((o.clone(), 1)),
                }
            }
        }
        s
    }

    /// Selected nodes that replace another selected node: the replacement edges and their tips.
    fn replacements(&self, sel: &Selection) -> (Vec<(usize, usize)>, HashSet<usize>) {
        let mut over_sel = HashSet::new();
        let mut edges = Vec::new();
        for &p in &sel.order {
            let direct: Vec<usize> = self.nodes[p].overwrites.iter().filter_map(|o| self.find(o)).filter(|o| sel.has(*o)).collect();
            if direct.is_empty() {
                continue;
            }
            over_sel.extend(direct.iter().copied());
            for &cand in &direct {
                let nested = direct.iter().any(|&other| other != cand && self.nodes[other].overwrites.iter().any(|x| *x == self.nodes[cand].path));
                if !nested {
                    edges.push((cand, p));
                }
            }
        }
        let tips = sel.order.iter().copied().filter(|p| self.nodes[*p].overwrites.iter().filter_map(|o| self.find(o)).any(|o| sel.has(o)) && !over_sel.contains(p)).collect();
        (edges, tips)
    }

    /// The quadratic control point a replacement curve bends through, away from other nodes.
    fn curve_control(&self, from: usize, to: usize) -> Option<((f32, f32), (f32, f32), (f32, f32))> {
        let (a, b) = (self.nodes[from].pos?, self.nodes[to].pos?);
        let (dx, dy) = ((b.0 - a.0) as f64, (b.1 - a.1) as f64);
        let dist = dx.hypot(dy);
        let dist = if dist == 0.0 { 1.0 } else { dist };
        let (nx, ny) = (-dy / dist, dx / dist);
        let bend = (dist * 0.2).clamp(30.0, 72.0);
        let mid = ((a.0 as f64 + b.0 as f64) / 2.0, (a.1 as f64 + b.1 as f64) / 2.0);
        let (from_path, to_path) = (&self.nodes[from].path, &self.nodes[to].path);
        let mut best: Option<(f64, (f64, f64))> = None;
        for sign in [-1.0, 1.0] {
            let c = (mid.0 + nx * bend * sign, mid.1 + ny * bend * sign);
            let mut score = 0.0;
            for step in 1..12 {
                let t = step as f64 / 12.0;
                let mt = 1.0 - t;
                let p = (mt * mt * a.0 as f64 + 2.0 * mt * t * c.0 + t * t * b.0 as f64, mt * mt * a.1 as f64 + 2.0 * mt * t * c.1 + t * t * b.1 as f64);
                for n in &self.nodes {
                    if n.kind == Kind::Root || n.path == *from_path || n.path == *to_path {
                        continue;
                    }
                    let Some(q) = n.pos else { continue };
                    let radius = n.radius() as f64 + 8.0;
                    let d = (p.0 - q.0 as f64).hypot(p.1 - q.1 as f64);
                    if d < radius {
                        score += (radius - d) * 10.0;
                    }
                }
                for l in &self.lines {
                    if l.node.is_some_and(|c| self.nodes[c].path == *from_path || self.nodes[c].path == *to_path) {
                        continue;
                    }
                    let d = segment_distance(p, l.from, l.to);
                    if d < 10.0 {
                        score += (10.0 - d) * 4.0;
                    }
                }
            }
            score -= (c.0 - self.origin.0 as f64).hypot(c.1 - self.origin.1 as f64) * 0.02;
            if best.is_none_or(|(s, _)| score < s) {
                best = Some((score, c));
            }
        }
        best.map(|(_, c)| (a, (c.0 as f32, c.1 as f32), b))
    }

    /// What is under a world point: nodes first, then the centre anchor.
    pub fn hit(&self, p: Point) -> Option<Hit> {
        for (i, n) in self.nodes.iter().enumerate().rev() {
            let Some((x, y)) = n.pos else { continue };
            let (dx, dy) = (p.x - x, p.y - y);
            let inside = if n.kind == Kind::Root { dx.abs() + dy.abs() <= ROOT_SIZE + 2.0 } else { dx.hypot(dy) <= n.radius() + 2.0 };
            if inside {
                return Some(Hit::Node(i));
            }
        }
        ((p.x - self.origin.0).hypot(p.y - self.origin.1) <= ANCHOR_R + 2.0).then_some(Hit::Anchor)
    }
}

fn segment_distance(p: (f64, f64), a: (f32, f32), b: (f32, f32)) -> f64 {
    let (x1, y1, x2, y2) = (a.0 as f64, a.1 as f64, b.0 as f64, b.1 as f64);
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len = dx * dx + dy * dy;
    if len == 0.0 {
        return (p.0 - x1).hypot(p.1 - y1);
    }
    let t = (((p.0 - x1) * dx + (p.1 - y1) * dy) / len).clamp(0.0, 1.0);
    (p.0 - (x1 + t * dx)).hypot(p.1 - (y1 + t * dy))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Node(usize),
    Anchor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    On,
    Off,
    Limit,
}

#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    /// `(name, percentage, total)` in first-seen order.
    pub stats: Vec<(String, bool, f64)>,
    pub abilities: Vec<String>,
    pub obtainables: Vec<(String, usize)>,
}

/// An insertion-ordered set, as a JS `Set` keeps it.
#[derive(Debug, Default, Clone)]
struct Ordered {
    list: Vec<usize>,
    seen: HashSet<usize>,
}

impl Ordered {
    fn insert(&mut self, i: usize) -> bool {
        if self.seen.insert(i) {
            self.list.push(i);
            true
        } else {
            false
        }
    }
}

/// The selected nodes in the order they were added.
#[derive(Debug, Default, Clone)]
pub struct Selection {
    pub order: Vec<usize>,
    on: HashSet<usize>,
}

impl Selection {
    pub fn has(&self, i: usize) -> bool {
        self.on.contains(&i)
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    fn add(&mut self, i: usize) {
        if self.on.insert(i) {
            self.order.push(i);
        }
    }

    fn remove(&mut self, i: usize) {
        if self.on.remove(&i) {
            self.order.retain(|x| *x != i);
        }
    }

    pub fn clear(&mut self) {
        self.order.clear();
        self.on.clear();
    }
}

// --- Base64 --------------------------------------------------------------------------------

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The browser's `atob`: whitespace dropped, padding optional, anything else an error.
fn atob(s: &str) -> Option<Vec<u8>> {
    let mut s: Vec<u8> = s.bytes().filter(|b| !matches!(b, b' ' | b'\t' | b'\n' | b'\x0c' | b'\r')).collect();
    if s.len() % 4 == 0 {
        if s.ends_with(b"==") {
            s.truncate(s.len() - 2);
        } else if s.ends_with(b"=") {
            s.truncate(s.len() - 1);
        }
    }
    if s.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0);
    for c in s {
        let v = B64.iter().position(|b| *b == c)? as u32;
        buf = buf << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits & 0xff) as u8);
        }
    }
    Some(out)
}

// --- Drawing --------------------------------------------------------------------------------

fn hex(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// `mixColors`: each channel blended and rounded as the web does.
fn mix(a: Color, b: Color, w: f32) -> Color {
    let ch = |x: f32, y: f32| ((x * 255.0 * (1.0 - w) + y * 255.0 * w).round() / 255.0).clamp(0.0, 1.0);
    Color::from_rgb(ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b))
}

/// What the scene highlights besides the selection.
pub struct Marks<'a> {
    pub stat: &'a HashSet<usize>,
    pub search: &'a HashSet<usize>,
    pub filter_active: bool,
}

pub struct ChartScene<'a, M> {
    pub chart: &'a Chart,
    pub sel: &'a Selection,
    pub marks: Marks<'a>,
    pub revision: u64,
    pub on_click: fn(Hit) -> M,
    pub on_menu: fn(Hit) -> M,
    pub on_double: fn(Hit) -> M,
    pub on_hover: fn(Option<usize>, Point) -> M,
}

impl<M> Scene<M> for ChartScene<'_, M> {
    fn draw(&self, frame: &mut Frame, theme: &Theme) {
        let chart = self.chart;
        let a = accent(theme);
        let pt = |p: (f32, f32)| Point::new(p.0, p.1);
        for l in &chart.lines {
            let on = l.node.is_some_and(|n| self.sel.has(n));
            let color = if on { alpha(a, 0.55) } else { alpha(MUTED, 0.32) };
            frame.stroke(&Path::line(pt(l.from), pt(l.to)), Stroke::default().with_color(color).with_width(2.5));
        }
        let (edges, tips) = chart.replacements(self.sel);
        for (from, to) in &edges {
            if let Some((p0, c, p1)) = chart.curve_control(*from, *to) {
                let curve = Path::new(|b: &mut path::Builder| {
                    b.move_to(pt(p0));
                    b.quadratic_curve_to(pt(c), pt(p1));
                });
                let tone = if tips.contains(to) { 0.92 } else { 0.5 };
                frame.stroke(&curve, Stroke::default().with_color(alpha(WARNING, tone)).with_width(2.5).with_line_cap(iced::widget::canvas::LineCap::Round));
            }
        }
        let any = !self.sel.order.is_empty();
        let anchor = Path::circle(pt(chart.origin), ANCHOR_R);
        frame.fill(&anchor, if any { alpha(a, 0.16) } else { PANEL });
        frame.stroke(&anchor, Stroke::default().with_color(if any { a } else { HAIRLINE }).with_width(4.0));
        let ow = chart.overwritten(self.sel);
        let gold = hex(REPLACEMENT_GOLD);
        for (i, n) in chart.nodes.iter().enumerate() {
            let Some(p) = n.pos else { continue };
            let (minor, major) = HUES[n.constell];
            if n.kind == Kind::Root {
                let active = self.sel.order.iter().any(|s| chart.nodes[*s].constell == n.constell);
                let tip = tips.contains(&i);
                let diamond = Path::new(|b: &mut path::Builder| {
                    b.move_to(Point::new(p.0, p.1 - ROOT_SIZE));
                    b.line_to(Point::new(p.0 + ROOT_SIZE, p.1));
                    b.line_to(Point::new(p.0, p.1 + ROOT_SIZE));
                    b.line_to(Point::new(p.0 - ROOT_SIZE, p.1));
                    b.close();
                });
                frame.fill(&diamond, if active { RAISED } else { PAGE });
                let stroke = if tip { gold } else { mix(hex(major), WHITE, if active { 0.24 } else { 0.0 }) };
                frame.stroke(&diamond, Stroke::default().with_color(stroke).with_width(4.0));
                continue;
            }
            let base = hex(if n.kind == Kind::Major { major } else { minor });
            let selected = self.sel.has(i);
            let over = ow.contains(&i);
            let tip = tips.contains(&i);
            let lit = self.marks.stat.contains(&i) || self.marks.search.contains(&i);
            let fill = if tip {
                mix(base, gold, 0.34)
            } else if selected || lit {
                mix(base, WHITE, if lit { 0.32 } else { 0.22 })
            } else {
                base
            };
            let opacity = if over {
                0.24
            } else if selected || tip || lit {
                1.0
            } else if self.marks.filter_active {
                0.2
            } else {
                0.62
            };
            let (stroke, width) = if lit && selected {
                (alpha(SUCCESS, 0.95), if tip { 2.0 } else { 1.25 })
            } else if lit {
                (alpha(DANGER, 0.92), if tip { 2.0 } else { 2.0 })
            } else if tip {
                (alpha(WARNING, 0.8), 2.0)
            } else if selected {
                (INK, 1.25)
            } else {
                (PAGE, 2.0)
            };
            let circle = Path::circle(pt(p), n.radius());
            frame.fill(&circle, alpha(fill, opacity));
            frame.stroke(&circle, Stroke::default().with_color(alpha(stroke, stroke.a * opacity)).with_width(width));
        }
    }

    fn revision(&self) -> u64 {
        self.revision
    }

    fn bounds(&self) -> Rectangle {
        Rectangle::new(Point::ORIGIN, iced::Size::new(1000.0, 800.0))
    }

    fn click(&self, world: Point) -> Option<M> {
        self.chart.hit(world).map(self.on_click)
    }

    fn right_click(&self, world: Point) -> Option<M> {
        self.chart.hit(world).map(self.on_menu)
    }

    fn double_click(&self, world: Point) -> Option<M> {
        self.chart.hit(world).map(self.on_double)
    }

    fn target(&self, world: Point) -> Option<usize> {
        match self.chart.hit(world) {
            Some(Hit::Node(i)) => Some(i),
            _ => None,
        }
    }

    fn hover(&self, target: Option<usize>, at: Point) -> Option<M> {
        Some((self.on_hover)(target, at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::gems_and_builds::fmt;

    fn chart() -> Chart {
        let v = crate::pages::gems_and_builds::tests::call("get_calculated_star_chart", vec![]);
        Chart::build(v["data"].as_object().unwrap(), (500.0, 500.0)).unwrap()
    }

    fn paths(c: &Chart, list: &[usize]) -> Vec<String> {
        list.iter().map(|i| c.nodes[*i].path.clone()).collect()
    }

    fn strs(v: &Value) -> Vec<String> {
        v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect()
    }

    fn summary_lines(c: &Chart, sel: &Selection) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
        let s = c.summary(sel);
        let mut ow = paths(c, &c.overwritten(sel).into_iter().collect::<Vec<_>>());
        ow.sort();
        (s.stats.iter().map(|(n, p, v)| format!("{n}|{p}|{}", fmt::js(*v))).collect(), s.abilities, s.obtainables.iter().map(|(n, k)| format!("{k}|{n}")).collect(), ow)
    }

    #[test]
    fn gems_star_chart_matches_web() {
        let g: Value = serde_json::from_str(include_str!("testdata/star_chart.json")).unwrap();
        let c = chart();
        assert_eq!(c.selectable.len() as u64, g["selectable"].as_u64().unwrap());
        assert_eq!(paths(&c, &c.selectable[..5]), strs(&g["first"]));
        let mut sel = Selection::default();
        let mut limit = 40;
        let check = |c: &Chart, sel: &Selection, want: &Value| {
            assert_eq!(paths(c, &sel.order), strs(&want["order"]));
            assert_eq!(c.encode(sel), want["code"].as_str().unwrap());
            let (stats, abilities, obtainables, ow) = summary_lines(c, sel);
            let s = &want["summary"];
            assert_eq!(stats, strs(&s["stats"]));
            assert_eq!(abilities, strs(&s["abilities"]));
            assert_eq!(obtainables, strs(&s["obtainables"]));
            assert_eq!(ow, strs(&s["overwritten"]));
        };
        for (n, a) in g["actions"].as_array().unwrap().iter().enumerate() {
            if n == 6 {
                check(&c, &sel, &g["afterClicks"]);
                limit = 120;
            }
            let i = c.find(a["path"].as_str().unwrap()).unwrap();
            let result = if a["kind"] == "click" {
                match c.click(i, &mut sel, limit) {
                    Click::On => "on",
                    Click::Off => "off",
                    Click::Limit => "limit",
                }
                .to_string()
            } else {
                let root = c.nodes[i].constell;
                c.select_all(Some(root), &mut sel, limit).to_string()
            };
            assert_eq!(result, a["result"].as_str().unwrap(), "action {n}");
            assert_eq!(paths(&c, &sel.order), strs(&a["order"]), "action {n}");
        }
        check(&c, &sel, &g["cheat"]);
        for (key, code_from) in [("reloaded", &g["afterClicks"]["code"]), ("cheatReloaded", &g["cheat"]["code"])] {
            let (loaded, skipped) = c.load(code_from.as_str().unwrap(), &mut sel, 40).unwrap();
            assert_eq!((loaded as u64, skipped as u64), (g[key]["loaded"].as_u64().unwrap(), g[key]["skipped"].as_u64().unwrap()), "{key}");
            assert_eq!(paths(&c, &sel.order), strs(&g[key]["order"]), "{key}");
        }
        for key in ["pipe", "legacy"] {
            let (loaded, _) = c.load(g[key]["code"].as_str().unwrap(), &mut sel, 40).unwrap();
            assert_eq!(loaded as u64, g[key]["loaded"].as_u64().unwrap());
            assert_eq!(paths(&c, &sel.order), strs(&g[key]["order"]), "{key}");
        }
        assert!(c.decode(g["junk"]["code"].as_str().unwrap()).is_empty());
        assert_eq!(c.normalize("SC:Bh9LVlpcXl9hYg"), c.normalize(&c.encode(&{
            let mut s = Selection::default();
            c.load("SC:Bh9LVlpcXl9hYg", &mut s, 40);
            s
        })));
    }

    #[test]
    fn gems_base64_round_trips() {
        let data: Vec<u8> = (0..120).collect();
        assert_eq!(atob(&b64_encode(&data)).unwrap(), data);
        assert_eq!(atob("YQ").unwrap(), b"a");
        assert!(atob("Y").is_none() && atob("Y!==").is_none());
    }
}
