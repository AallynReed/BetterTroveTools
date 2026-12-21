//! The Blueprint Editor's endpoints, reached the way the web page reaches them: multipart
//! posts and plain gets through `btt_core::routes::handle`, on a worker.

use std::sync::Arc;

use base64::Engine;
use btt_core::routes::{handle, Request, Response};
use iced::Task;
use serde_json::{json, Value};

use super::light::Brdf;
use crate::core::blocking;

pub type R<T> = Result<T, String>;

/// A file as the page posts it.
#[derive(Debug, Clone)]
pub struct Upload {
    pub name: String,
    pub bytes: Arc<Vec<u8>>,
}

pub enum Field<'a> {
    Text(&'a str, String),
    File(&'a str, &'a Upload),
}

const BOUNDARY: &str = "----btt-native-7d1f0c93b5a24e6e9c4f1a0b8d2e6f31";

pub fn multipart(fields: &[Field]) -> Vec<u8> {
    let mut body = Vec::new();
    for f in fields {
        body.extend_from_slice(format!("--{BOUNDARY}\r\n").as_bytes());
        match f {
            Field::Text(name, value) => {
                body.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes());
                body.extend_from_slice(value.as_bytes());
            }
            Field::File(name, up) => {
                let file = up.name.replace(['"', '\r', '\n'], "_");
                body.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{file}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
                body.extend_from_slice(&up.bytes);
            }
        }
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn post(path: &str, fields: &[Field]) -> Response {
    let body = multipart(fields);
    handle(&Request {
        method: "POST".into(),
        path: path.into(),
        headers: vec![("Content-Type".into(), format!("multipart/form-data; boundary={BOUNDARY}")), ("Content-Length".into(), body.len().to_string())],
        body,
        ..Default::default()
    })
}

fn get(path: &str, query: String) -> Response {
    handle(&Request { method: "GET".into(), path: path.into(), query, ..Default::default() })
}

fn header<'a>(r: &'a Response, name: &str) -> Option<&'a str> {
    r.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
}

/// The answer, or KiwiAPI's `{"detail"}` as the error.
fn checked(r: Response, fallback: &str) -> R<Response> {
    if r.status == 200 {
        return Ok(r);
    }
    let detail = serde_json::from_slice::<Value>(&r.body).ok().and_then(|v| v.get("detail").and_then(Value::as_str).map(String::from));
    Err(detail.unwrap_or_else(|| fallback.to_string()))
}

fn json_of(r: Response) -> R<Value> {
    serde_json::from_slice(&r.body).map_err(|e| e.to_string())
}

fn work<T: Send + 'static>(name: &str, f: impl FnOnce() -> R<T> + Send + 'static) -> Task<R<T>> {
    blocking(name, f).map(|r| r.and_then(|x| x))
}

pub fn read_file(path: std::path::PathBuf) -> R<Upload> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "blueprint".into());
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Upload { name, bytes: Arc::new(bytes) })
}

pub fn inspect_now(file: &Upload) -> R<Value> {
    json_of(checked(post("/api/blueprint-editor/inspect", &[Field::File("file", file)]), "That blueprint couldn't be opened.")?)
}

/// A `.tmod` or `.zip` as one archive, or loose `.blueprint` files.
pub fn open_model_now(files: &[Upload], archive: bool) -> R<Value> {
    let fields: Vec<Field> = files.iter().map(|f| Field::File(if archive { "file" } else { "files" }, f)).collect();
    json_of(checked(post("/api/blueprint-editor/model", &fields), "That model couldn't be opened.")?)
}

pub fn game_model_now(prefab: &str) -> R<Value> {
    json_of(checked(get("/api/blueprint-editor/game-model", format!("prefab={}", btt_core::http::quote_plus(prefab))), "That model couldn't be opened.")?)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub parts: i64,
    pub animated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Search {
    Indexing,
    Failed(String),
    Items(Vec<Found>, i64),
}

pub fn search(q: String, kind: String) -> Task<R<Search>> {
    work("bp-search", move || {
        let mut query = format!("limit=60&q={}", btt_core::http::quote_plus(&q));
        if !kind.is_empty() {
            query.push_str(&format!("&type={}", btt_core::http::quote_plus(&kind)));
        }
        let body = json_of(checked(get("/api/blueprint-editor/search", query), "The game data couldn't be searched just now.")?)?;
        if body.get("indexing").and_then(Value::as_bool) == Some(true) {
            return Ok(Search::Indexing);
        }
        if let Some(e) = body.get("error").and_then(Value::as_str).filter(|e| !e.is_empty()) {
            return Ok(Search::Failed(e.to_string()));
        }
        let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let items: Vec<Found> = body
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|e| Found {
                path: s(e, "path"),
                name: s(e, "name"),
                kind: if s(e, "codex_type").is_empty() { s(e, "type") } else { s(e, "codex_type") },
                parts: e.get("parts").and_then(Value::as_i64).unwrap_or(0),
                animated: e.get("animated").and_then(Value::as_bool).unwrap_or(false),
            })
            .filter(|f| f.kind != "recipe" && f.kind != "item")
            .collect();
        let total = items.len() as i64;
        Ok(Search::Items(items, total))
    })
}

pub fn clips(skeleton: String, names: Vec<String>) -> Task<R<Vec<(String, Vec<u8>)>>> {
    work("bp-anim", move || {
        names
            .into_iter()
            .map(|n| {
                let r = checked(get(&format!("/api/rigs/{}/anim/{}", btt_core::http::quote(&skeleton), btt_core::http::quote(&n)), String::new()), "That animation isn't available for this rig.")?;
                Ok((n, r.body))
            })
            .collect()
    })
}

/// The rig's state machine; a rig without one just lists its clips.
pub fn graph(skeleton: String) -> Task<R<Option<Value>>> {
    work("bp-graph", move || Ok(checked(get(&format!("/api/rigs/{}/graph", btt_core::http::quote(&skeleton)), String::new()), "").ok().and_then(|r| json_of(r).ok())))
}

/// The specular atlas, or nothing when the game install has none: highlights read black.
pub fn brdf() -> Task<R<Option<Brdf>>> {
    work("bp-brdf", || {
        let Ok(r) = checked(get("/api/render/brdf-map.png", String::new()), "") else { return Ok(None) };
        let img = image::load_from_memory(&r.body).map_err(|e| e.to_string())?.to_rgba8();
        let (width, height) = img.dimensions();
        Ok(Some(Brdf { width, height, rgba: img.into_raw() }))
    })
}

/// Writes `bytes` through the Save As dialog; `None` when it was cancelled.
fn write_out(name: &str, bytes: &[u8]) -> R<Option<String>> {
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    let out = btt_core::call("save_blueprint_editor_file", vec![json!(name), json!(b64)]).ok_or("save_blueprint_editor_file is missing")??;
    if out.get("cancelled").and_then(Value::as_bool) == Some(true) {
        return Ok(None);
    }
    Ok(Some(out.get("path").and_then(Value::as_str).unwrap_or(name).to_string()))
}

#[derive(Debug, Clone)]
pub struct Saved {
    pub path: Option<String>,
    pub ignored: i64,
}

/// A form field that owns its value, for posts made on a worker.
#[derive(Debug, Clone)]
pub enum Part {
    Text(&'static str, String),
    File(&'static str, Upload),
}

/// A binary answer and what its headers said.
#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub body: Arc<Vec<u8>>,
    pub summary: Value,
    pub notes: Vec<String>,
    pub name: Option<String>,
    pub ignored: i64,
}

pub fn send_now(path: &str, parts: &[Part], fallback: &str) -> R<Reply> {
    let fields: Vec<Field> = parts
        .iter()
        .map(|p| match p {
            Part::Text(k, v) => Field::Text(k, v.clone()),
            Part::File(k, u) => Field::File(k, u),
        })
        .collect();
    let r = checked(post(&format!("/api/blueprint-editor/{path}"), &fields), fallback)?;
    let parse = |k: &str| header(&r, k).and_then(|s| serde_json::from_str::<Value>(s).ok());
    let notes = parse("X-Kiwi-Notes").and_then(|v| v.as_array().cloned()).unwrap_or_default().iter().filter_map(|n| n.as_str().map(String::from)).collect();
    Ok(Reply {
        summary: parse("X-Kiwi-Summary").unwrap_or(Value::Null),
        notes,
        name: header(&r, "Content-Disposition").and_then(attachment_name),
        ignored: header(&r, "X-Kiwi-Ignored").and_then(|v| v.parse().ok()).unwrap_or(0),
        body: Arc::new(r.body),
    })
}

fn send(path: &'static str, parts: Vec<Part>, fallback: &'static str) -> Task<R<Reply>> {
    work("bp-post", move || send_now(path, &parts, fallback))
}

/// `/transform`: the blueprint turned or mirrored by `ops`.
pub fn transform_now(parts: &[Part]) -> R<Reply> {
    send_now("transform", parts, "The model couldn't be turned.")
}

/// `/flatten`: the stack unioned into one blueprint.
pub fn flatten(parts: Vec<Part>) -> Task<R<Reply>> {
    send("flatten", parts, "The layers could not be unioned.")
}

/// `/export-qb`: a zip of the .qb files.
pub fn export_qb_now(parts: &[Part]) -> R<Reply> {
    send_now("export-qb", parts, "The export failed.")
}

/// `/import-qb`: up to four .qb files compiled into one blueprint.
pub fn import_qb(parts: Vec<Part>) -> Task<R<Reply>> {
    send("import-qb", parts, "Those .qb files couldn't be compiled.")
}

/// `/check`'s report.
pub fn check(parts: Vec<Part>) -> Task<R<Value>> {
    work("bp-check", move || serde_json::from_slice(&send_now("check", &parts, "The check couldn't run.")?.body).map_err(|e| e.to_string()))
}

pub fn write_now(name: &str, bytes: &[u8]) -> R<Option<String>> {
    write_out(name, bytes)
}

/// One blueprint and its layers, as `/save` flattens them.
pub fn save(parts: Vec<Part>, name: String) -> Task<R<Saved>> {
    work("bp-save", move || {
        let r = send_now("save", &parts, "The blueprint couldn't be saved.")?;
        let path = write_out(&r.name.unwrap_or(name), &r.body)?;
        Ok(Saved { path, ignored: r.ignored })
    })
}

/// A whole model: the archive again (if it came as one), the parts that changed, per-part edits keyed by path.
pub fn save_model(archive: Option<Upload>, files: Vec<(Upload, String)>, edits: Value, moves: Value, name: String) -> Task<R<Saved>> {
    work("bp-save-model", move || {
        let (bytes, out_name, ignored) = save_model_now(archive.as_ref(), &files, &edits, &moves, &name)?;
        let path = write_out(&out_name, &bytes)?;
        Ok(Saved { path, ignored })
    })
}

/// The posted model and what to call it, without asking where to put it.
pub fn save_model_now(archive: Option<&Upload>, files: &[(Upload, String)], edits: &Value, moves: &Value, name: &str) -> R<(Vec<u8>, String, i64)> {
    {
        let mut fields: Vec<Field> = Vec::new();
        if let Some(a) = archive {
            fields.push(Field::File("file", a));
        }
        for (f, _) in files {
            fields.push(Field::File("files", f));
        }
        let paths: Vec<&String> = files.iter().map(|(_, p)| p).collect();
        fields.push(Field::Text("paths", json!(paths).to_string()));
        fields.push(Field::Text("edits", edits.to_string()));
        fields.push(Field::Text("moves", moves.to_string()));
        fields.push(Field::Text("name", name.to_string()));
        let r = checked(post("/api/blueprint-editor/model-save", &fields), "The model couldn't be saved.")?;
        let summary = header(&r, "X-Kiwi-Summary").and_then(|s| serde_json::from_str(s).ok()).unwrap_or(Value::Null);
        let out_name = header(&r, "Content-Disposition").and_then(attachment_name).unwrap_or_else(|| name.to_string());
        Ok((r.body, out_name, summary.get("ignored").and_then(Value::as_i64).unwrap_or(0)))
    }
}

fn attachment_name(h: &str) -> Option<String> {
    let start = h.find("filename=\"")? + "filename=\"".len();
    let end = h[start..].find('"')? + start;
    Some(h[start..end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Paint, erase and add on a real blueprint, save through `/save`, and read the result
    /// back: what the Save button posts, short of the Save As dialog. Needs
    /// `BTT_TROVE_BLUEPRINTS` set to an extracted blueprints folder.
    #[test]
    #[ignore]
    fn edits_survive_a_save() {
        let Some(dir) = std::env::var_os("BTT_TROVE_BLUEPRINTS") else { return };
        let Ok(up) = read_file(std::path::Path::new(&dir).join("c_c_raptor_baby_body.blueprint")) else { return };
        let mut d = super::super::doc::Doc::from_payload(up.clone(), &inspect_now(&up).unwrap(), String::new(), None);
        let mut b = Vec::new();
        assert!(d.apply(0, Some(0x123456), None, &mut b));
        let gone = d.cell(1);
        d.erase(1, &mut b);
        let top = (0..d.vox.len()).map(|i| d.cell(i)).max_by_key(|c| c[1]).unwrap();
        let new = [top[0], top[1] + 1, top[2]];
        d.add(new, super::super::doc::Paint { rgb: 0xabcdef, t: 21, w: 0 }, &mut b);
        d.commit(b);
        let r = checked(post("/api/blueprint-editor/save", &[Field::File("file", &up), Field::Text("edits", Value::Array(d.edit_list()).to_string())]), "save").unwrap();
        assert!(header(&r, "Content-Disposition").is_some());
        let back = inspect_now(&Upload { name: up.name.clone(), bytes: Arc::new(r.body) }).unwrap();
        let after = super::super::doc::Doc::from_payload(up, &back, String::new(), None);
        assert_eq!(after.live_count(), d.live_count());
        assert_eq!(after.row_at(gone), None);
        // a save re-centres the grid when it grows, so find cells by colour rather than place
        assert!(after.vox.rgb.contains(&0x123456));
        assert!(after.vox.rgb.contains(&0xabcdef));
    }

    /// A three-voxel .qb compiled to a blueprint and exported back as the four .qb files.
    #[test]
    fn qb_round_trips_through_core() {
        let mut qb: Vec<u8> = vec![1, 1, 0, 0];
        for v in [0u32, 1, 0, 0, 1] {
            qb.extend_from_slice(&v.to_le_bytes());
        }
        qb.push(1);
        qb.push(b'm');
        for v in [3u32, 1, 1] {
            qb.extend_from_slice(&v.to_le_bytes());
        }
        qb.extend_from_slice(&[0u8; 12]);
        for c in [[255u8, 0, 0], [0, 255, 0], [0, 0, 255]] {
            qb.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
        let file = Upload { name: "t.qb".into(), bytes: Arc::new(qb) };
        let r = send_now("import-qb", &[Part::File("files", file)], "").unwrap();
        assert!(r.summary.is_object(), "{:?}", r.summary);
        let bp = Upload { name: "t.blueprint".into(), bytes: r.body };
        let v = inspect_now(&bp).unwrap();
        let rgb: Vec<i64> = v["rgb"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect();
        assert_eq!(rgb.len(), 3);
        for c in [0xff0000, 0x00ff00, 0x0000ff] {
            assert!(rgb.contains(&c), "{rgb:?}");
        }
        let out = send_now("export-qb", &[Part::File("file", bp), Part::Text("edits", "[]".into())], "").unwrap();
        assert_eq!(out.name.as_deref(), Some("t_qb.zip"));
        assert_eq!(&out.body[..2], b"PK");
        for name in ["t.qb", "t_a.qb", "t_s.qb", "t_t.qb"] {
            assert!(out.body.windows(name.len()).any(|w| w == name.as_bytes()), "{name} missing");
        }
    }

    #[test]
    fn multipart_round_trips_through_core() {
        let file = Upload { name: "a\"b.blueprint".into(), bytes: Arc::new(vec![0, 1, 2, 255]) };
        let body = multipart(&[Field::File("file", &file), Field::Text("edits", "[]".into())]);
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("filename=\"a_b.blueprint\""));
        assert!(text.ends_with(&format!("--{BOUNDARY}--\r\n")));
        // core's own parser answers "That file is empty." only when it found no file, and a
        // decode error when it did: these bytes are not a blueprint, so the decode error proves the parse.
        let r = post("/api/blueprint-editor/inspect", &[Field::File("file", &file)]);
        assert_eq!(r.status, 400);
        let detail = serde_json::from_slice::<Value>(&r.body).unwrap()["detail"].as_str().unwrap().to_string();
        assert_ne!(detail, "That file is empty.");
        assert_eq!(attachment_name("attachment; filename=\"x_y.tmod\"; filename*=UTF-8''x"), Some("x_y.tmod".into()));
    }
}
