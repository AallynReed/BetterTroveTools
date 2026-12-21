//! The layer stack (editor.js) and the model's own undo history, without the UI.

use std::collections::HashSet;

use serde_json::{json, Value};

use super::doc::Doc;

pub const MAX_LAYERS: usize = 8;
pub const MAX_PARTS: usize = 48;

/// `alignOffset`, rounded the way merge.rs rounds it so the preview matches what is saved.
pub fn align_offset(anchor: &Doc, d: &Doc, mode: &str) -> Option<[i32; 3]> {
    match mode {
        "corner" => Some([0; 3]),
        "centre" => Some(std::array::from_fn(|i| ((anchor.size[i] - 1) as f64 / 2.0 - (d.size[i] - 1) as f64 / 2.0).round_ties_even() as i32)),
        _ => {
            let (a, b) = (anchor.attachment?, d.attachment?);
            Some([a[0] - b[0], a[1] - b[1], a[2] - b[2]])
        }
    }
}

/// `placement`: where layer `i`'s grid sits in the anchor's; `None` when its mode can't line up.
pub fn placement(docs: &[Doc], anchor: usize, i: usize) -> Option<[i32; 3]> {
    if i == anchor {
        return Some([0; 3]);
    }
    let (a, d) = (docs.get(anchor)?, docs.get(i)?);
    let base = align_offset(a, d, &d.mode)?;
    Some([base[0] + d.offset[0], base[1] + d.offset[1], base[2] + d.offset[2]])
}

/// `stackStats`: the flattened voxel count, and how many cells a higher layer covers.
pub fn stats(docs: &[Doc], anchor: usize) -> (usize, usize) {
    let mut cells = HashSet::new();
    let mut hidden = 0;
    for i in 0..docs.len() {
        let Some(t) = placement(docs, anchor, i) else { continue };
        let d = &docs[i];
        for r in (0..d.vox.len()).filter(|&r| d.vox.live[r]) {
            let c = d.cell(r);
            if !cells.insert([c[0] + t[0], c[1] + t[1], c[2] + t[2]]) {
                hidden += 1;
            }
        }
    }
    (cells.len(), hidden)
}

/// `setAnchor`: everything keeps the position it is shown at.
pub fn set_anchor(docs: &mut [Doc], anchor: &mut usize, i: usize) {
    if i >= docs.len() || i == *anchor {
        return;
    }
    let world: Vec<Option<[i32; 3]>> = (0..docs.len()).map(|k| placement(docs, *anchor, k)).collect();
    *anchor = i;
    for k in 0..docs.len() {
        if k == i {
            docs[k].offset = [0; 3];
            continue;
        }
        let (Some(here), Some(there)) = (world[k], world[i]) else {
            docs[k].offset = [0; 3];
            continue;
        };
        let base = align_offset(&docs[i], &docs[k], &docs[k].mode).unwrap_or([0; 3]);
        docs[k].offset = std::array::from_fn(|a| here[a] - there[a] - base[a]);
    }
}

/// `reorderLayer`: swaps `i` with its neighbour; the anchor and the active layer follow their documents.
pub fn reorder(docs: &mut [Doc], anchor: &mut usize, active: &mut usize, i: usize, up: bool) {
    let Some(j) = (if up { i.checked_add(1) } else { i.checked_sub(1) }).filter(|&j| j < docs.len()) else { return };
    if i >= docs.len() {
        return;
    }
    docs.swap(i, j);
    for x in [anchor, active] {
        if *x == i {
            *x = j;
        } else if *x == j {
            *x = i;
        }
    }
}

/// `stackParts`: the other layers bottom to top, and their specs.
pub fn spec(docs: &[Doc], anchor: usize) -> Value {
    Value::Array(docs.iter().enumerate().filter(|(i, _)| *i != anchor).map(|(_, d)| json!({"mode": d.mode, "offset": d.offset, "edits": d.edit_list()})).collect())
}

// --- the model view's undo -----------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// An edit on that part while the whole model was showing; its batch lives in the part.
    Edit(u64),
    Move(u64, [i32; 3]),
    Ap(u64, Option<String>, Option<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Done {
    Edit(usize),
    Move,
    Ap(usize, Option<String>),
}

#[derive(Debug, Default)]
pub struct History {
    pub undo: Vec<Entry>,
    pub redo: Vec<Entry>,
}

impl History {
    pub fn push(&mut self, e: Entry) {
        self.undo.push(e);
        self.redo.clear();
    }

    fn walk(docs: &mut [Doc], from: &mut Vec<Entry>, to: &mut Vec<Entry>, back: bool) -> Option<Done> {
        while let Some(e) = from.pop() {
            let id = match &e {
                Entry::Edit(id) | Entry::Move(id, _) | Entry::Ap(id, _, _) => *id,
            };
            let Some(i) = docs.iter().position(|d| d.id == id) else { continue };
            let d = &mut docs[i];
            let done = match &e {
                Entry::Edit(_) => {
                    let ok = if back { d.undo() } else { d.redo() };
                    if !ok {
                        continue;
                    }
                    Done::Edit(i)
                }
                Entry::Move(_, delta) => {
                    let s = if back { -1 } else { 1 };
                    d.mov = std::array::from_fn(|a| d.mov[a] + s * delta[a]);
                    Done::Move
                }
                Entry::Ap(_, was, now) => {
                    d.ap = if back { was.clone() } else { now.clone() };
                    Done::Ap(i, d.ap.clone())
                }
            };
            to.push(e);
            return Some(done);
        }
        None
    }

    /// `undoModel`: the last thing done to the model, skipping references gone stale.
    pub fn undo(&mut self, docs: &mut [Doc]) -> Option<Done> {
        Self::walk(docs, &mut self.undo, &mut self.redo, true)
    }

    pub fn redo(&mut self, docs: &mut [Doc]) -> Option<Done> {
        Self::walk(docs, &mut self.redo, &mut self.undo, false)
    }
}

#[cfg(test)]
mod tests {
    use super::super::select::tests::plate;
    use super::*;

    #[test]
    fn layers_line_up_and_keep_their_place_when_the_anchor_moves() {
        let mut a = plate();
        let mut b = plate();
        a.attachment = Some([2, 0, 0]);
        b.attachment = Some([0, 1, 0]);
        b.size = [3, 1, 1];
        let mut docs = vec![a, b];
        assert_eq!(placement(&docs, 0, 1), Some([2, -1, 0]));
        docs[1].mode = "centre".into();
        // (6-1)/2 - (3-1)/2 = 1.5 rounds to even, as the save does
        assert_eq!(placement(&docs, 0, 1), Some([2, 0, 0]));
        docs[1].offset = [1, 0, 0];
        let shown = placement(&docs, 0, 1).unwrap();
        let mut anchor = 0;
        set_anchor(&mut docs, &mut anchor, 1);
        let back = placement(&docs, 1, 0).unwrap();
        assert_eq!(back, [-shown[0], -shown[1], -shown[2]]);
        docs[0].attachment = None;
        docs[0].mode = "attachment".into();
        assert_eq!(placement(&docs, 1, 0), None);
    }

    #[test]
    fn overlaps_are_counted_once() {
        let mut docs = vec![plate(), plate()];
        docs[1].mode = "corner".into();
        assert_eq!(stats(&docs, 0), (5, 5));
        docs[1].offset = [0, 0, 1];
        assert_eq!(stats(&docs, 0), (10, 0));
        let (mut anchor, mut active) = (0, 1);
        reorder(&mut docs, &mut anchor, &mut active, 1, false);
        assert_eq!((anchor, active), (1, 0));
        assert_eq!(spec(&docs, 1).as_array().unwrap().len(), 1);
    }

    #[test]
    fn the_model_history_skips_stale_edits() {
        let mut docs = vec![plate(), plate()];
        let (a, b) = (docs[0].id, docs[1].id);
        let mut h = History::default();
        let mut batch = Vec::new();
        docs[0].apply(0, Some(7), None, &mut batch);
        docs[0].commit(batch);
        h.push(Entry::Edit(a));
        docs[1].mov = [0, 2, 0];
        h.push(Entry::Move(b, [0, 2, 0]));
        h.push(Entry::Ap(b, None, Some("head".into())));
        docs[1].ap = Some("head".into());
        assert_eq!(h.undo(&mut docs), Some(Done::Ap(1, None)));
        assert_eq!(h.undo(&mut docs), Some(Done::Move));
        assert_eq!(docs[1].mov, [0; 3]);
        // undone from inside the part already, so the model's reference is stale
        docs[0].undo();
        assert_eq!(h.undo(&mut docs), None);
        assert_eq!(h.redo(&mut docs), Some(Done::Move));
        assert_eq!(docs[1].mov, [0, 2, 0]);
    }
}
