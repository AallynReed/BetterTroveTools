//! anim_clips.js: baked TANIM1 clips, the moves the rig's state machine strings them into,
//! and sampling a pose from a looping timeline.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub fps: u32,
    pub frames: u32,
    pub aps: u32,
    pub index: HashMap<String, u32>,
    /// `frames * aps * 7`: position xyz then quaternion xyzw.
    pub data: Vec<f32>,
}

pub fn decode(buf: &[u8]) -> Result<Clip, String> {
    let u32_at = |o: usize| buf.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or("the animation clip is cut short");
    if buf.len() < 24 || &buf[..6] != b"TANIM1" {
        return Err("bad animation clip".into());
    }
    let (aps, frames, fps, nb) = (u32_at(8)?, u32_at(12)?, u32_at(16)?, u32_at(20)? as usize);
    let names = buf.get(24..24 + nb).ok_or("the animation clip is cut short")?;
    let index = names.split(|&b| b == 0).filter(|s| !s.is_empty()).enumerate().map(|(i, s)| (String::from_utf8_lossy(s).into_owned(), i as u32)).collect();
    let count = frames as usize * aps as usize * 7;
    let start = 24 + nb;
    let raw = buf.get(start..start + count * 4).ok_or("the animation clip is cut short")?;
    let data = raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    Ok(Clip { fps: fps.max(1), frames, aps, index, data })
}

// --- names and buckets -------------------------------------------------------------

const STANCES: [&str; 4] = ["unarmed_", "ranged_", "1h_", "2h_"];

/// Bucket keys, in display order; the label ids are `native.blueprint.anim_<key>`.
pub const GROUPS: [(&str, &[&str]); 6] = [
    ("idle", &["idle", "sleep", "pose", "sit", "afk", "bob", "stand", "breathe", "wait"]),
    ("move", &["walk", "run", "jump", "roll", "swim", "glide", "fly", "climb", "dash", "sprint", "land", "fall", "turn", "strafe", "charge", "move", "hover", "crawl", "slide", "recall", "leap", "flip"]),
    ("mount", &["mount"]),
    (
        "combat",
        &["ability", "melee", "shoot", "throw", "attack", "block", "cast", "mine", "shockwave", "damage", "death", "die", "hit", "fling", "instant", "swing", "stab", "punch", "kick", "slam", "rampage", "multispit", "breath"],
    ),
    ("emote", &["emote", "dance", "wave", "laugh", "cry", "shrug", "taunt", "bow", "excite", "point", "clap", "salute", "prance"]),
    ("fishing", &["fishing"]),
];
pub const OTHER: &str = "other";
/// Up to this many programs list flat; past it they bucket.
pub const FLAT_MAX: usize = 12;

fn strip_stance(name: &str) -> &str {
    STANCES.iter().find_map(|s| name.strip_prefix(s)).unwrap_or(name)
}

/// The bucket and the action word it matched on.
pub fn clip_info(name: &str) -> (&'static str, Option<&'static str>) {
    let b = strip_stance(name);
    for (group, toks) in GROUPS {
        for &t in toks {
            if b == t || b.strip_prefix(t).is_some_and(|r| r.starts_with('_')) {
                return (group, Some(t));
            }
        }
    }
    (OTHER, None)
}

pub fn group_rank(g: &str) -> usize {
    GROUPS.iter().position(|(k, _)| *k == g).unwrap_or(GROUPS.len())
}

pub fn clip_label(name: &str, token: Option<&str>) -> String {
    let b = strip_stance(name).replace('_', " ");
    if let Some(t) = token.filter(|t| ["mount", "ability", "emote", "fishing"].contains(t)) {
        if let Some(rest) = b.strip_prefix(&format!("{t} ")) {
            return rest.to_string();
        }
    }
    b
}

const STEP_WORDS: [&str; 9] = ["begin", "cycle", "end", "start", "stop", "loop", "enter", "exit", "idle"];

pub fn move_label(clips: &[String]) -> String {
    let toks: Vec<Vec<&str>> = clips.iter().map(|c| strip_stance(c).split('_').collect()).collect();
    let mut stem = Vec::new();
    for i in 0.. {
        let Some(&t) = toks[0].get(i) else { break };
        if STEP_WORDS.contains(&t) || !toks.iter().all(|x| x.get(i) == Some(&t)) {
            break;
        }
        stem.push(t);
    }
    if stem.is_empty() {
        stem = toks[0].iter().take(1).copied().collect();
    }
    let last = toks.last().unwrap();
    let tail: Vec<&str> = last.iter().skip(stem.len()).copied().filter(|t| !STEP_WORDS.contains(t)).collect();
    let mut out = stem.join(" ");
    if !tail.is_empty() {
        out.push_str(" & ");
        out.push_str(&tail.join(" "));
    }
    out
}

// --- moves from the state machine -------------------------------------------------

#[derive(Debug, Clone)]
struct Edge {
    from: String,
    to: String,
    when: String,
    blend: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    pub clips: Vec<String>,
    pub blends: Vec<f32>,
    pub enter: f32,
    pub label: String,
}

fn id_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Object.keys order: integer keys ascending, then the rest.
fn js_key_order(keys: impl Iterator<Item = String>) -> Vec<String> {
    let (mut ints, mut rest): (Vec<String>, Vec<String>) = keys.partition(|k| k.parse::<u32>().is_ok_and(|n| n.to_string() == *k));
    ints.sort_by_key(|k| k.parse::<u32>().unwrap_or(0));
    ints.append(&mut rest);
    ints
}

pub fn build_moves(graph: &Value, have: &HashSet<String>) -> Vec<Move> {
    let (Some(nodes), Some(edges)) = (graph.get("nodes").and_then(Value::as_object), graph.get("edges").and_then(Value::as_array)) else { return Vec::new() };
    let clip_of = |id: &str| -> Option<String> {
        let n = nodes.get(id)?;
        let c = n.get("clip").and_then(Value::as_str).filter(|c| !c.is_empty()).map(String::from).or_else(|| {
            let list = n.get("clips")?.as_array()?;
            (list.len() == 1).then(|| list[0].as_str().map(String::from)).flatten()
        })?;
        have.contains(&c).then_some(c)
    };
    let key = |id: &str| clip_of(id).unwrap_or_else(|| format!("#{id}"));
    let edges: Vec<Edge> = edges
        .iter()
        .filter_map(|e| {
            let (from, to) = (id_of(e.get("from")?)?, id_of(e.get("to")?)?);
            let raw_same = e.get("from") == e.get("to");
            (!raw_same).then(|| Edge { from, to, when: e.get("when").and_then(Value::as_str).unwrap_or("").to_string(), blend: e.get("blend").and_then(Value::as_f64).unwrap_or(0.0) as f32 })
        })
        .collect();
    let mut auto: HashMap<String, Edge> = HashMap::new();
    let mut auto_in: HashMap<String, usize> = HashMap::new();
    let mut req: HashMap<String, Vec<Edge>> = HashMap::new();
    let mut req_from: HashMap<String, Vec<String>> = HashMap::new();
    for e in &edges {
        if e.when == "onloop" {
            auto.entry(e.from.clone()).or_insert_with(|| e.clone());
            *auto_in.entry(key(&e.to)).or_default() += 1;
        } else if e.when == "onrequest" {
            req.entry(e.from.clone()).or_default().push(e.clone());
            let (t, f) = (key(&e.to), key(&e.from));
            let list = req_from.entry(t).or_default();
            if !list.contains(&f) {
                list.push(f);
            }
        }
    }
    let is_hub = |id: &str| !auto.contains_key(id) && auto_in.get(&key(id)).copied().unwrap_or(0) >= 2;

    struct Chain {
        park: String,
        path: Vec<(String, f32)>,
        keys: HashSet<String>,
    }
    let mut chains = Vec::new();
    for id in js_key_order(nodes.keys().cloned()) {
        if !auto.contains_key(&id) || auto_in.get(&key(&id)).copied().unwrap_or(0) > 0 {
            continue;
        }
        let mut seen = HashSet::new();
        let mut path = Vec::new();
        let mut cur = Some(id.clone());
        while let Some(c) = cur.clone() {
            let k = key(&c);
            if seen.contains(&k) {
                cur = None;
                break;
            }
            seen.insert(k);
            let e = auto.get(&c);
            path.push((c.clone(), e.map(|e| e.blend).unwrap_or(0.0)));
            let Some(e) = e else { break };
            if is_hub(&e.to) || seen.contains(&key(&e.to)) {
                cur = None;
                break;
            }
            cur = Some(e.to.clone());
        }
        if let Some(park) = cur.filter(|_| path.len() >= 2) {
            chains.push(Chain { park, path, keys: seen });
        }
    }
    chains.sort_by(|a, b| b.path.len().cmp(&a.path.len()));

    let mut used: HashSet<String> = HashSet::new();
    let mut moves = Vec::new();
    'chains: for ch in &chains {
        let mut clips = Vec::new();
        let mut blends = Vec::new();
        for (i, (id, _)) in ch.path.iter().enumerate() {
            let Some(c) = clip_of(id) else { continue 'chains };
            if used.contains(id) {
                continue 'chains;
            }
            clips.push(c);
            blends.push(if i > 0 { ch.path[i - 1].1 } else { 0.0 });
        }
        let first = clip_of(&ch.path[0].0);
        let mut enter = 0.0;
        for e in &edges {
            if enter != 0.0 || e.when != "onrequest" || clip_of(&e.to) != first {
                continue;
            }
            enter = e.blend;
        }
        let mut end_keys = HashSet::new();
        let endings: Vec<&Edge> = req
            .get(&ch.park)
            .map(|list| {
                list.iter()
                    .filter(|e| {
                        let Some(k) = clip_of(&e.to) else { return false };
                        if ch.keys.contains(&k) || end_keys.contains(&k) || used.contains(&e.to) || is_hub(&e.to) {
                            return false;
                        }
                        let from = req_from.get(&k).cloned().unwrap_or_default();
                        let inside = from.iter().filter(|f| ch.keys.contains(*f)).count();
                        if inside * 2 <= from.len() {
                            return false;
                        }
                        end_keys.insert(k);
                        true
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut made: Vec<(Move, Option<String>)> = Vec::new();
        if endings.is_empty() {
            made.push((Move { label: move_label(&clips), clips: clips.clone(), blends: blends.clone(), enter }, None));
        } else {
            for e in endings {
                let mut c = clips.clone();
                c.push(clip_of(&e.to).unwrap_or_default());
                let mut b = blends.clone();
                b.push(e.blend);
                made.push((Move { label: move_label(&c), clips: c, blends: b, enter }, Some(e.to.clone())));
            }
        }
        for (id, _) in &ch.path {
            used.insert(id.clone());
        }
        for (m, id) in made {
            if let Some(id) = id {
                used.insert(id);
            }
            moves.push(m);
        }
    }
    let mut seen = HashSet::new();
    moves.retain(|m| seen.insert(m.clips.join("|")));
    moves
}

/// One button: a clip, or the clips a move is made of.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub key: String,
    /// The clip the bucket and label come from.
    pub name: String,
    /// A move's own label; a plain clip is labelled from its name.
    pub label: Option<String>,
    pub clips: Vec<String>,
    pub blends: Vec<f32>,
}

pub fn programs(names: &[String], graph: Option<&Value>) -> Vec<Program> {
    let have: HashSet<String> = names.iter().cloned().collect();
    let mut out = Vec::new();
    let mut covered = HashSet::new();
    for m in graph.map(|g| build_moves(g, &have)).unwrap_or_default() {
        let mut blends = m.blends.clone();
        blends[0] = m.enter;
        for c in &m.clips {
            covered.insert(c.clone());
        }
        out.push(Program { key: format!("move:{}", m.clips.join("+")), name: m.clips[0].clone(), label: Some(m.label), clips: m.clips, blends });
    }
    for c in names.iter().filter(|c| !covered.contains(*c)) {
        out.push(Program { key: c.clone(), name: c.clone(), label: None, clips: vec![c.clone()], blends: vec![0.0] });
    }
    out
}

impl Program {
    pub fn display(&self, bucketed: bool) -> String {
        match &self.label {
            Some(l) => l.clone(),
            None => clip_label(&self.name, if bucketed { clip_info(&self.name).1 } else { None }),
        }
    }
}

// --- playing -----------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Timeline {
    pub clips: Vec<Arc<Clip>>,
    pub blends: Vec<f32>,
    pub starts: Vec<f32>,
    pub total: f32,
}

pub fn timeline(p: &Program, loaded: &HashMap<String, Arc<Clip>>) -> Option<Timeline> {
    let clips: Vec<Arc<Clip>> = p.clips.iter().map(|c| loaded.get(c).filter(|c| c.frames > 0).cloned()).collect::<Option<_>>()?;
    let n = clips.len();
    let dur: Vec<f32> = clips.iter().map(|c| c.frames as f32 / c.fps as f32).collect();
    let blends: Vec<f32> = (0..n).map(|i| if n < 2 { 0.0 } else { p.blends.get(i).copied().unwrap_or(0.0).min(dur[i] / 2.0).min(dur[(i + n - 1) % n] / 2.0).max(0.0) }).collect();
    let mut starts = vec![0.0f32; n];
    for i in 1..n {
        starts[i] = starts[i - 1] + dur[i - 1] - blends[i];
    }
    let total = starts[n - 1] + dur[n - 1] - blends[0];
    Some(Timeline { clips, blends, starts, total })
}

/// The clip and frame to sample at `t`, and the clip being faded out of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct At {
    pub a: usize,
    pub f: f32,
    pub b: Option<usize>,
    pub g: f32,
    pub u: f32,
}

pub fn frame_at(p: &Timeline, t: f32) -> At {
    let n = p.clips.len();
    let t = ((t % p.total) + p.total) % p.total;
    let mut i = n - 1;
    while i > 0 && t < p.starts[i] {
        i -= 1;
    }
    let local = t - p.starts[i];
    let b = p.blends[i];
    let fps = |k: usize| p.clips[k].fps as f32;
    if n > 1 && b > 0.0 && local < b {
        let prev = (i + n - 1) % n;
        let ps = if i == 0 { p.starts[prev] - p.total } else { p.starts[prev] };
        return At { a: prev, f: (t - ps) * fps(prev), b: Some(i), g: local * fps(i), u: local / b };
    }
    At { a: i, f: local * fps(i), b: None, g: 0.0, u: 0.0 }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub p: [f32; 3],
    pub q: [f32; 4],
}

fn lerp_into(out: &mut Pose, o: &Pose, a: f32) {
    for i in 0..3 {
        out.p[i] += (o.p[i] - out.p[i]) * a;
    }
    let d: f32 = (0..4).map(|i| out.q[i] * o.q[i]).sum();
    let s = if d < 0.0 { -1.0 } else { 1.0 };
    for i in 0..4 {
        out.q[i] += (s * o.q[i] - out.q[i]) * a;
    }
    let len = out.q.iter().map(|v| v * v).sum::<f32>().sqrt();
    let len = if len > 0.0 { len } else { 1.0 };
    for v in &mut out.q {
        *v /= len;
    }
}

fn sample_one(c: &Clip, ai: u32, f: f32) -> Pose {
    let n = c.frames as usize;
    let f0 = f.floor();
    let a = f - f0;
    let at = |frame: usize| {
        let o = ((frame % n) * c.aps as usize + ai as usize) * 7;
        let d = &c.data[o..o + 7];
        Pose { p: [d[0], d[1], d[2]], q: [d[3], d[4], d[5], d[6]] }
    };
    let f0 = f0.max(0.0) as usize;
    let mut out = at(f0);
    if a != 0.0 {
        lerp_into(&mut out, &at(f0 + 1), a);
    }
    out
}

pub fn sample(p: &Timeline, at: &At, ap: &str) -> Option<Pose> {
    let a = &p.clips[at.a];
    let ai = *a.index.get(ap)?;
    let mut out = sample_one(a, ai, at.f);
    if let Some(bi) = at.b {
        let b = &p.clips[bi];
        if let Some(&k) = b.index.get(ap) {
            let other = sample_one(b, k, at.g);
            lerp_into(&mut out, &other, at.u);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    pub fn clip(fps: u32, aps: &[&str], frames: &[Vec<[f32; 7]>]) -> Vec<u8> {
        let mut names: Vec<u8> = aps.join("\0").into_bytes();
        names.push(0);
        while names.len() % 4 != 0 {
            names.push(0);
        }
        let mut out = b"TANIM1\0\0".to_vec();
        for v in [aps.len() as u32, frames.len() as u32, fps, names.len() as u32] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&names);
        for f in frames {
            for ap in f {
                for v in ap {
                    out.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        out
    }

    #[test]
    fn decodes_and_interpolates() {
        let id = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        let turned = [2.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let raw = clip(30, &["head", "tail"], &[vec![id, id], vec![turned, id]]);
        let c = Arc::new(decode(&raw).unwrap());
        assert_eq!((c.frames, c.aps, c.index["tail"]), (2, 2, 1));
        let p = Program { key: "x".into(), name: "x".into(), label: None, clips: vec!["x".into()], blends: vec![0.0] };
        let tl = timeline(&p, &HashMap::from([("x".to_string(), c)])).unwrap();
        assert!((tl.total - 2.0 / 30.0).abs() < 1e-6);
        let at = frame_at(&tl, 0.5 / 30.0);
        let pose = sample(&tl, &at, "head").unwrap();
        // halfway between identity and a half turn about Y: 90 degrees, x moved 1
        assert!((pose.p[0] - 1.0).abs() < 1e-5);
        let h = std::f32::consts::FRAC_1_SQRT_2;
        assert!((pose.q[1] - h).abs() < 1e-5 && (pose.q[3] - h).abs() < 1e-5, "{pose:?}");
        assert!(sample(&tl, &at, "wing").is_none());
        assert!(decode(b"TANIM2\0\0").is_err());
    }

    #[test]
    fn timeline_crossfades_and_wraps() {
        let one = |n: usize| Arc::new(decode(&clip(10, &["a"], &vec![vec![[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]]; n])).unwrap());
        let loaded = HashMap::from([("b".to_string(), one(10)), ("c".to_string(), one(20))]);
        let p = Program { key: "m".into(), name: "b".into(), label: None, clips: vec!["b".into(), "c".into()], blends: vec![0.25, 0.8] };
        let tl = timeline(&p, &loaded).unwrap();
        assert_eq!(tl.blends, vec![0.25, 0.5]);
        assert_eq!(tl.starts, vec![0.0, 0.5]);
        assert!((tl.total - 2.25).abs() < 1e-6);
        let mid = frame_at(&tl, 0.75);
        assert_eq!((mid.a, mid.b), (0, Some(1)));
        assert!((mid.u - 0.5).abs() < 1e-5);
        let wrap = frame_at(&tl, 0.1);
        assert_eq!((wrap.a, wrap.b), (1, Some(0)));
        assert!((wrap.f - 18.5).abs() < 1e-4, "{wrap:?}");
        assert_eq!(frame_at(&tl, 2.25 + 1.0), frame_at(&tl, 1.0));
    }

    #[test]
    fn labels_and_buckets() {
        assert_eq!(clip_info("unarmed_ability_drink"), ("combat", Some("ability")));
        assert_eq!(clip_info("mount_balance_idle"), ("mount", Some("mount")));
        assert_eq!(clip_info("zzz"), (OTHER, None));
        assert_eq!(clip_label("mount_balance_idle", Some("mount")), "balance idle");
        assert_eq!(clip_label("idle_class", Some("idle")), "idle class");
        assert_eq!(move_label(&["jump_begin".into(), "jump_cycle".into(), "jump_end_run_forward".into()]), "jump & run forward");
    }

    #[test]
    fn a_jump_becomes_one_move() {
        let graph = json!({
            "nodes": {"0": {"clip": "idle"}, "1": {"clip": "jump_begin"}, "2": {"clip": "jump_cycle"}, "3": {"clip": "jump_end"}, "4": {"clip": "wave"}},
            "edges": [
                {"from": 0, "to": 1, "when": "onrequest", "blend": 0.1},
                {"from": 1, "to": 2, "when": "onloop", "blend": 0.05},
                {"from": 2, "to": 3, "when": "onrequest", "blend": 0.2},
                {"from": 3, "to": 0, "when": "onloop"},
                {"from": 4, "to": 0, "when": "onloop"},
                {"from": 0, "to": 4, "when": "onrequest"}
            ]
        });
        let names: Vec<String> = ["idle", "jump_begin", "jump_cycle", "jump_end", "wave"].iter().map(|s| s.to_string()).collect();
        let progs = programs(&names, Some(&graph));
        assert_eq!(progs[0].key, "move:jump_begin+jump_cycle+jump_end");
        assert_eq!(progs[0].blends, vec![0.1, 0.05, 0.2]);
        assert_eq!(progs[0].label.as_deref(), Some("jump"));
        let rest: Vec<&str> = progs[1..].iter().map(|p| p.key.as_str()).collect();
        assert_eq!(rest, vec!["idle", "wave"]);
    }

    /// Every bundled rig with a graph, against anim_clips.js run by scratch/anim.js:
    /// `BTT_BP_ANIM=<js.json>`.
    #[test]
    #[ignore]
    fn agrees_with_anim_clips_js() {
        let Ok(js) = std::env::var("BTT_BP_ANIM") else { return };
        let js: Value = serde_json::from_slice(&std::fs::read(js).unwrap()).unwrap();
        let rigs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/rigs");
        let close = |a: f32, b: &Value| (a - b.as_f64().unwrap() as f32).abs() < 2e-3;
        let (mut checked, mut samples, mut bad) = (0, 0, Vec::new());
        for (rig, want) in js.as_object().unwrap() {
            let dir = rigs.join("anim").join(rig);
            let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".anim").map(String::from)).collect();
            names.sort();
            let graph: Value = serde_json::from_slice(&std::fs::read(rigs.join("graph").join(format!("{rig}.graph.json"))).unwrap()).unwrap();
            let progs = programs(&names, Some(&graph));
            let w = want["programs"].as_array().unwrap();
            if progs.len() != w.len() {
                bad.push(format!("{rig}: {} programs, js {}", progs.len(), w.len()));
                continue;
            }
            for (p, w) in progs.iter().zip(w) {
                let same = p.key == w["key"].as_str().unwrap()
                    && p.name == w["name"].as_str().unwrap()
                    && p.label.as_deref() == w["label"].as_str()
                    && p.display(true) == w["shown"].as_str().unwrap()
                    && p.blends.len() == w["blends"].as_array().unwrap().len()
                    && p.blends.iter().zip(w["blends"].as_array().unwrap()).all(|(a, b)| close(*a, b));
                if !same {
                    bad.push(format!("{rig}: {p:?} vs {w}"));
                }
                checked += 1;
            }
            for s in want["samples"].as_array().unwrap() {
                let p = progs.iter().find(|p| p.key == s["key"].as_str().unwrap()).unwrap();
                let loaded: HashMap<String, Arc<Clip>> = p.clips.iter().map(|c| (c.clone(), Arc::new(decode(&std::fs::read(dir.join(format!("{c}.anim"))).unwrap()).unwrap()))).collect();
                let tl = timeline(p, &loaded).unwrap();
                let t = s["t"].as_f64().unwrap() as f32;
                let got = sample(&tl, &frame_at(&tl, t), s["ap"].as_str().unwrap());
                let ok = close(tl.total, &s["total"])
                    && match (got, s["p"].as_array()) {
                        (Some(g), Some(p)) => g.p.iter().zip(p).all(|(a, b)| close(*a, b)) && g.q.iter().zip(s["q"].as_array().unwrap()).all(|(a, b)| close(*a, b)),
                        (None, None) => true,
                        _ => false,
                    };
                if !ok {
                    bad.push(format!("{rig}: sample {s} got {got:?} total {}", tl.total));
                }
                samples += 1;
            }
        }
        eprintln!("{} rigs, {checked} programs, {samples} samples, {} differ", js.as_object().unwrap().len(), bad.len());
        for b in bad.iter().take(10) {
            eprintln!("{b}");
        }
        assert!(bad.is_empty());
    }
}
