//! Images for every page: remote thumbnails, files under `web/`, and core's `/api/cache` files.
//!
//! A view asks for an image by source; the first ask queues it and draws a placeholder. Four
//! worker threads fetch (logged in the network list like every other request), keep a copy on
//! disk under core's cache root, decode and downscale, then wake the UI once. Decoded images
//! live in memory under a fixed budget, least recently drawn first out. Nothing decodes on the
//! UI thread.

use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;
use std::time::Duration;

pub use iced::widget::image::Handle;
use iced::widget::{container, image as iimage};
use iced::{Background, ContentFit, Length};
use parking_lot::{Condvar, Mutex};

use crate::host::{push, Event};
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::{icon, El};

/// Decoded pixels kept in memory, in bytes.
const BUDGET: usize = 160 * 1024 * 1024;
/// Images are scaled down to fit this edge; nothing on screen draws larger.
const MAX_EDGE: u32 = 1024;
const WORKERS: usize = 4;
/// Requests beyond this many waiting are dropped oldest first; a view asks again if it still needs them.
const QUEUE: usize = 512;
const MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Src {
    /// An `http(s)://` URL. Bilibili thumbnails go through core's referer proxy.
    Remote(String),
    /// A file under `web/`, such as `assets/images/logo.png`.
    Bundled(String),
    /// A file core serves at `/api/cache/<name>`.
    Cache(String),
}

impl Src {
    fn key(&self) -> String {
        match self {
            Src::Remote(u) => format!("r:{u}"),
            Src::Bundled(p) => format!("b:{p}"),
            Src::Cache(n) => format!("c:{n}"),
        }
    }
}

enum Slot {
    Queued(Src),
    Loading,
    Ready { handle: Handle, bytes: usize, used: u64 },
    Failed,
}

#[derive(Default)]
struct Store {
    slots: HashMap<String, Slot>,
    queue: VecDeque<String>,
    total: usize,
    tick: u64,
    started: bool,
}

static STORE: LazyLock<(Mutex<Store>, Condvar)> = LazyLock::new(|| (Mutex::new(Store::default()), Condvar::new()));
static WOKEN: AtomicBool = AtomicBool::new(false);

/// What a view can draw for a source right now.
#[derive(Debug, Clone)]
pub enum Look {
    Ready(Handle),
    Loading,
    Failed,
}

/// Looks `src` up, queueing it on first sight. Cheap enough to call from `view`.
pub fn look(src: &Src) -> Look {
    let key = src.key();
    let (lock, cv) = &*STORE;
    let mut store = lock.lock();
    store.tick += 1;
    let tick = store.tick;
    match store.slots.get_mut(&key) {
        Some(Slot::Ready { handle, used, .. }) => {
            *used = tick;
            return Look::Ready(handle.clone());
        }
        Some(Slot::Failed) => return Look::Failed,
        Some(_) => return Look::Loading,
        None => {}
    }
    store.slots.insert(key.clone(), Slot::Queued(src.clone()));
    store.queue.push_back(key);
    while store.queue.len() > QUEUE {
        if let Some(old) = store.queue.pop_front() {
            store.slots.remove(&old);
        }
    }
    if !store.started {
        store.started = true;
        for n in 0..WORKERS {
            let _ = std::thread::Builder::new().name(format!("images-{n}")).spawn(worker);
        }
    }
    drop(store);
    cv.notify_one();
    Look::Loading
}

/// The shell calls this when it handles [`Event::ImagesReady`], so the next batch wakes it again.
pub fn woken() {
    WOKEN.store(false, Ordering::SeqCst);
}

/// An image box of a fixed size: the picture once loaded, a quiet tile while loading, and the
/// no-preview tile if it could not be loaded.
pub fn image<'a, M: 'a>(src: &Src, width: f32, height: f32) -> El<'a, M> {
    image_fit(src, width, height, ContentFit::Contain)
}

pub fn image_fit<'a, M: 'a>(src: &Src, width: f32, height: f32, fit: ContentFit) -> El<'a, M> {
    match look(src) {
        Look::Ready(h) => iimage(h).width(width).height(height).content_fit(fit).into(),
        Look::Loading => tile(None, width, height),
        Look::Failed => tile(Some(Icon::Image), width, height),
    }
}

fn tile<'a, M: 'a>(glyph: Option<Icon>, width: f32, height: f32) -> El<'a, M> {
    let inner: El<'a, M> = match glyph {
        Some(g) => icon(g, (width.min(height) * 0.4).clamp(12.0, 32.0), PLACEHOLDER),
        None => iced::widget::Space::new().into(),
    };
    container(inner)
        .center(Length::Fixed(width))
        .height(height)
        .style(|_| container::Style { background: Some(Background::Color(RAISED)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() })
        .into()
}

fn worker() {
    let (lock, cv) = &*STORE;
    loop {
        let job = {
            let mut store = lock.lock();
            loop {
                if let Some(key) = store.queue.pop_back() {
                    if let Some(Slot::Queued(src)) = store.slots.insert(key.clone(), Slot::Loading) {
                        break (key, src);
                    }
                    continue;
                }
                cv.wait(&mut store);
            }
        };
        let (key, src) = job;
        let result = load(&src);
        if let Err(e) = &result {
            crate::log::warn("images", format!("{key}: {e}"));
        }
        let mut store = lock.lock();
        match result {
            Ok(handle) => {
                let bytes = handle_bytes(&handle);
                store.tick += 1;
                let used = store.tick;
                store.total += bytes;
                store.slots.insert(key, Slot::Ready { handle, bytes, used });
                evict(&mut store);
            }
            Err(_) => {
                store.slots.insert(key, Slot::Failed);
            }
        }
        drop(store);
        if !WOKEN.swap(true, Ordering::SeqCst) {
            push(Event::ImagesReady);
        }
    }
}

fn handle_bytes(h: &Handle) -> usize {
    match h {
        Handle::Rgba { width, height, .. } => (*width as usize) * (*height as usize) * 4,
        _ => 0,
    }
}

/// Drops every decoded picture. Views queue what they need again when they are next drawn.
pub fn clear() {
    let mut store = STORE.0.lock();
    store.slots.retain(|_, slot| !matches!(slot, Slot::Ready { .. } | Slot::Failed));
    store.total = 0;
}

fn evict(store: &mut Store) {
    while store.total > BUDGET {
        let oldest = store.slots.iter().filter_map(|(k, s)| if let Slot::Ready { used, .. } = s { Some((*used, k.clone())) } else { None }).min();
        let Some((_, key)) = oldest else { break };
        if let Some(Slot::Ready { bytes, .. }) = store.slots.remove(&key) {
            store.total -= bytes;
        }
    }
}

fn load(src: &Src) -> Result<Handle, String> {
    let raw = match src {
        Src::Remote(url) => remote_bytes(url)?,
        Src::Bundled(rel) => {
            let ctx = btt_core::ctx::try_ctx().ok_or("core is not running")?;
            std::fs::read(ctx.web_path(rel)).map_err(|e| e.to_string())?
        }
        Src::Cache(name) => {
            let resp = btt_core::routes::handle(&btt_core::routes::Request { method: "GET".into(), path: format!("/api/cache/{name}"), ..Default::default() });
            if resp.status != 200 {
                return Err(format!("cache file answered {}", resp.status));
            }
            resp.body
        }
    };
    decode(&raw)
}

/// Decodes and scales down to [`MAX_EDGE`].
pub fn decode(raw: &[u8]) -> Result<Handle, String> {
    let img = image::load_from_memory(raw).map_err(|e| e.to_string())?;
    let img = if img.width() > MAX_EDGE || img.height() > MAX_EDGE { img.thumbnail(MAX_EDGE, MAX_EDGE) } else { img };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(Handle::from_rgba(w, h, rgba.into_raw()))
}

fn disk_path(url: &str) -> PathBuf {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut hasher);
    btt_core::paths::get_cache_root().join("native-images").join(format!("{:016x}", hasher.finish()))
}

fn is_bilibili(url: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or("").split(['/', '?']).next().unwrap_or("").to_ascii_lowercase();
    host.ends_with("hdslb.com") || host.ends_with("biliimg.com")
}

fn remote_bytes(url: &str) -> Result<Vec<u8>, String> {
    let path = disk_path(url);
    if let Ok(bytes) = std::fs::read(&path) {
        return Ok(bytes);
    }
    let ctx = btt_core::ctx::try_ctx().ok_or("core is not running")?;
    let logged = ctx.external_request(&crate::i18n::t("native.loading_image"), url);
    let fetched = if is_bilibili(url) {
        let query = format!("url={}", btt_core::http::quote_plus(url));
        let resp = btt_core::routes::handle(&btt_core::routes::Request { method: "GET".into(), path: "/proxy/bilibili_image".into(), query, ..Default::default() });
        if resp.status == 200 {
            Ok(resp.body)
        } else {
            Err(format!("the image proxy answered {}", resp.status))
        }
    } else {
        btt_core::http::send(btt_core::http::get(url).timeout(Duration::from_secs(20))).map_err(|e| e.to_string()).and_then(|resp| {
            if resp.status() != 200 {
                return Err(format!("the server answered {}", resp.status()));
            }
            let body = btt_core::http::read_bytes(resp, MAX_BYTES + 1).map_err(|e| e.to_string())?;
            if body.len() as u64 > MAX_BYTES {
                return Err("the image is too large".into());
            }
            Ok(body)
        })
    };
    logged.finish(fetched.is_ok());
    let bytes = fetched?;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
        let tmp = path.with_extension("part");
        if std::fs::write(&tmp, &bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_and_caps_the_edge() {
        let mut png = Vec::new();
        let img = image::RgbaImage::from_pixel(2048, 512, image::Rgba([1, 2, 3, 255]));
        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let h = decode(&png).unwrap();
        assert_eq!(handle_bytes(&h), 1024 * 256 * 4);
        assert!(decode(b"not an image").is_err());
        assert!(is_bilibili("https://i0.hdslb.com/bfs/a.jpg") && !is_bilibili("https://trovesaurus.com/x.png"));
    }
}
