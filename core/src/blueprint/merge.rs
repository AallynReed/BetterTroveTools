//! utils/kiwi_blueprint/merge.py: flatten a stack of blueprints into one. The topmost
//! layer with a voxel at a cell wins it; the anchor layer defines the frame.

use serde_json::{json, Map, Value};

use super::codec::{self, Decoded, Voxel};
use super::transform;
use crate::py;
use super::util::{Cell, Error, Kind, OrderedMap, Result};

pub const ALIGN_MODES: [(&str, &str); 3] = [
    ("attachment", "Line up the attachment points"),
    ("centre", "Line up the centres"),
    ("corner", "Line up the corners"),
];

const MAX_MERGED_VOXELS: usize = 150_000;

fn err(msg: impl Into<String>) -> Error {
    Error::value(Kind::Merge, msg)
}

/// `align_offset`: where the incoming model's (0,0,0) lands in the base grid.
fn align_offset(base: &Decoded, over: &Decoded, mode: &str) -> [i64; 3] {
    match mode {
        "corner" => [0, 0, 0],
        "centre" => std::array::from_fn(|i| py::round_i64((base.size[i] - 1) as f64 / 2.0 - (over.size[i] - 1) as f64 / 2.0)),
        _ => {
            let (a, b) = (codec::attachment_point(base), codec::attachment_point(over));
            [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
        }
    }
}

/// `flatten(docs, anchor)`: `docs` is `(decoded, mode, offset)` bottom to top.
pub fn flatten(docs: &[(Decoded, String, [i64; 3])], anchor: usize) -> Result<(Decoded, Map<String, Value>)> {
    if docs.is_empty() {
        return Err(err("There's nothing to flatten."));
    }
    if anchor >= docs.len() {
        return Err(err("The anchor layer isn't in the stack."));
    }
    let base = &docs[anchor].0;
    if base.voxels.is_empty() {
        return Err(err("The anchor blueprint needs at least one voxel."));
    }
    let total: usize = docs.iter().map(|d| d.0.voxels.len()).sum();
    if total > MAX_MERGED_VOXELS {
        return Err(err(format!("Together those are more than {} voxels, past what the editor can hold.", py::thousands(MAX_MERGED_VOXELS as i64))));
    }

    let mut placements = Vec::with_capacity(docs.len());
    let mut cells: OrderedMap<Cell, (Voxel, usize)> = OrderedMap::with_capacity(total);
    let mut hidden = 0;
    for (i, (decoded, mode, offset)) in docs.iter().enumerate() {
        if decoded.voxels.is_empty() {
            return Err(err("A layer has no voxels."));
        }
        let t = if i == anchor {
            [0, 0, 0]
        } else {
            if !ALIGN_MODES.iter().any(|m| m.0 == mode) {
                return Err(err(format!("Unknown alignment: {mode}.")));
            }
            let a = align_offset(base, decoded, mode);
            [a[0] + offset[0], a[1] + offset[1], a[2] + offset[2]]
        };
        placements.push(t);
        for v in &decoded.voxels {
            let key = (v.x + t[0], v.y + t[1], v.z + t[2]);
            if cells.insert(key, (Voxel { x: key.0, y: key.1, z: key.2, ..*v }, i)) {
                hidden += 1;
            }
        }
    }
    let mn = [
        cells.iter().map(|c| c.0 .0).min().unwrap().min(0),
        cells.iter().map(|c| c.0 .1).min().unwrap().min(0),
        cells.iter().map(|c| c.0 .2).min().unwrap().min(0),
    ];
    let shift = [-mn[0], -mn[1], -mn[2]];
    let (entity_blob, note) = merge_entities(anchor, docs, &placements, shift, |cell, layer| cells.get(cell).is_some_and(|c| c.1 == layer))?;
    let mut voxels: Vec<Voxel> = cells.items.into_iter().map(|(_, (v, _))| Voxel { x: v.x + shift[0], y: v.y + shift[1], z: v.z + shift[2], ..v }).collect();
    voxels.sort_by_key(|v| (v.y, v.z, v.x));
    let size = [
        (voxels.iter().map(|v| v.x).max().unwrap() + 1).max(base.size[0] + shift[0]),
        (voxels.iter().map(|v| v.y).max().unwrap() + 1).max(base.size[1] + shift[1]),
        (voxels.iter().map(|v| v.z).max().unwrap() + 1).max(base.size[2] + shift[2]),
    ];

    let attach = codec::attachment_point(base);
    let attach = [attach[0] + shift[0], attach[1] + shift[1], attach[2] + shift[2]];
    // v3 has no room for placed objects.
    let version = if base.version == 3 && codec::entity_count(&entity_blob) > 0 { 5 } else { base.version };
    let (pos, offset) = transform::reorigin(version, attach);
    let count = voxels.len();
    let merged = Decoded { version, size, pos, voxels, entity_blob, offset };
    let summary = json!({
        "voxels": count,
        "from_base": base.voxels.len(),
        "from_layers": total - base.voxels.len(),
        "layers": docs.len() - 1,
        "anchor": anchor,
        "hidden": hidden,
        "placed_at": placements,
        "size": size,
        "attachment": attach,
        "entities": note,
    });
    let Value::Object(summary) = summary else { unreachable!() };
    Ok((merged, summary))
}

/// Every layer's placed objects whose own voxel came through, moved into the flattened grid.
fn merge_entities(
    anchor: usize,
    docs: &[(Decoded, String, [i64; 3])],
    placements: &[[i64; 3]],
    shift: [i64; 3],
    visible: impl Fn(&Cell, usize) -> bool,
) -> Result<(Vec<u8>, String)> {
    let reads: Option<Vec<_>> = docs.iter().map(|d| codec::read_entity_records(&d.0.entity_blob)).collect();
    let Some(reads) = reads else {
        let (kept, _) = transform::drop_entities(&docs[anchor].0.entity_blob, |cell| !visible(cell, anchor))?;
        return Ok((transform::translate_entities(&kept, shift)?, "the placed objects couldn't be read on one of the models, so only the anchor's were kept".into()));
    };
    let tail = &reads[anchor].1;
    let mut out = Vec::new();
    let mut carried = 0;
    for (i, ((recs, _), t)) in reads.iter().zip(placements).enumerate() {
        for (x, y, z, sub) in recs {
            let to = (x + t[0], y + t[1], z + t[2]);
            if !visible(&to, i) {
                continue;
            }
            if i != anchor {
                carried += 1;
            }
            out.push((to.0 + shift[0], to.1 + shift[1], to.2 + shift[2], sub.clone()));
        }
    }
    if out.is_empty() && tail.is_empty() {
        return Ok((Vec::new(), String::new()));
    }
    let note = if carried > 0 { format!("{carried} placed object{} came across too", if carried != 1 { "s" } else { "" }) } else { String::new() };
    Ok((codec::write_entity_records(&out, tail), note))
}
