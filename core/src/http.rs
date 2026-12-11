//! utils/http.py: one pooled HTTP agent for every outbound call.
//!
//! Unlike `ureq`'s default, [`send`] treats any HTTP status as a response (like
//! `requests`); only transport failures are errors. Call `raise_for_status` to reject
//! non-2xx the way `response.raise_for_status()` did.

use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{anyhow, Result};
use serde_json::Value;

/// A request being built. Headers set twice keep the last value, as in ureq 2.
pub struct Request {
    agent: &'static ureq::Agent,
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    query: Vec<(String, String)>,
    timeout: Option<Duration>,
}

impl Request {
    pub fn new(agent: &'static ureq::Agent, method: &str, url: &str) -> Self {
        Request {
            agent,
            method: method.to_ascii_uppercase(),
            url: url.to_string(),
            headers: Vec::new(),
            query: Vec::new(),
            timeout: None,
        }
    }

    pub fn set(mut self, name: &str, value: &str) -> Self {
        self.headers.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    pub fn query(mut self, name: &str, value: &str) -> Self {
        self.query.push((name.to_string(), value.to_string()));
        self
    }

    /// Overall deadline for the whole call, body included.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    pub fn method(&self) -> &str {
        &self.method
    }

    fn has_header(&self, name: &str) -> bool {
        self.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name))
    }

    fn run<B: ureq::AsSendBody>(self, body: B) -> Result<Response> {
        let mut url = self.url;
        if !self.query.is_empty() {
            let pairs: Vec<(&str, String)> = self.query.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            url.push(if url.contains('?') { '&' } else { '?' });
            url.push_str(&urlencode(&pairs));
        }
        let mut builder = ureq::http::Request::builder().method(self.method.as_str()).uri(url.as_str());
        for (k, v) in &self.headers {
            builder = builder.header(k.as_str(), v.as_str());
        }
        let req = self
            .agent
            .configure_request(builder.body(body)?)
            .http_status_as_error(false)
            .timeout_global(self.timeout)
            .build();
        let resp = self.agent.run(req).map_err(|e| anyhow!(e.to_string()))?;
        Ok(Response::from(resp))
    }
}

pub struct Response {
    status: ureq::http::StatusCode,
    url: String,
    headers: ureq::http::HeaderMap,
    body: ureq::Body,
}

impl From<ureq::http::Response<ureq::Body>> for Response {
    fn from(resp: ureq::http::Response<ureq::Body>) -> Self {
        use ureq::ResponseExt;
        let url = resp.get_uri().to_string();
        let (parts, body) = resp.into_parts();
        Response { status: parts.status, url, headers: parts.headers, body }
    }
}

impl Response {
    pub fn status(&self) -> u16 {
        self.status.as_u16()
    }

    pub fn status_text(&self) -> &str {
        self.status.canonical_reason().unwrap_or("")
    }

    pub fn get_url(&self) -> &str {
        &self.url
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }

    pub fn into_reader(self) -> impl Read + Send + 'static {
        self.body.into_reader()
    }
}

pub fn user_agent() -> &'static str {
    static UA: OnceLock<String> = OnceLock::new();
    UA.get_or_init(|| format!("BetterTroveTools/{}", crate::app::app_version()))
}

/// The shared agent. Keeps connections alive, so only the first call to a host pays for TLS.
pub fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .max_idle_connections_per_host(16)
                .timeout_connect(Some(Duration::from_secs(15)))
                .user_agent(user_agent())
                .http_status_as_error(false)
                .build(),
        )
    })
}

pub fn get(url: &str) -> Request {
    Request::new(agent(), "GET", url)
}

pub fn post(url: &str) -> Request {
    Request::new(agent(), "POST", url)
}

pub fn request(method: &str, url: &str) -> Request {
    Request::new(agent(), method, url)
}

/// Sends with no body. Non-2xx statuses are returned, not raised. Like requests, any
/// method but GET and HEAD carries `Content-Length: 0`.
pub fn send(req: Request) -> Result<Response> {
    if sends_empty_length(req.method()) {
        return send_bytes(req, &[]);
    }
    req.run(())
}

/// requests' `prepare_content_length` for a request without a body.
fn sends_empty_length(method: &str) -> bool {
    !method.eq_ignore_ascii_case("GET") && !method.eq_ignore_ascii_case("HEAD")
}

/// Sends a JSON body.
pub fn send_json(mut req: Request, body: &Value) -> Result<Response> {
    if !req.has_header("Content-Type") {
        req = req.set("Content-Type", "application/json; charset=utf-8");
    }
    req.run(serde_json::to_vec(body)?)
}

/// Sends a urlencoded form.
pub fn send_form(mut req: Request, form: &[(&str, &str)]) -> Result<Response> {
    if !req.has_header("Content-Type") {
        req = req.set("Content-Type", "application/x-www-form-urlencoded");
    }
    let pairs: Vec<(&str, String)> = form.iter().map(|(k, v)| (*k, v.to_string())).collect();
    req.run(urlencode(&pairs))
}

/// Sends raw bytes.
pub fn send_bytes(req: Request, body: &[u8]) -> Result<Response> {
    req.run(body)
}

/// `response.raise_for_status()`, with requests' wording ("404 Client Error: ...").
pub fn raise_for_status(resp: Response) -> Result<Response> {
    let status = resp.status();
    let kind = match status {
        400..=499 => "Client",
        500..=599 => "Server",
        _ => return Ok(resp),
    };
    Err(anyhow!("{} {} Error: {} for url: {}", status, kind, resp.status_text(), resp.get_url()))
}

pub fn is_ok(resp: &Response) -> bool {
    (200..300).contains(&resp.status())
}

/// The whole body as bytes (no size cap beyond `limit`).
pub fn read_bytes(resp: Response, limit: u64) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    resp.into_reader().take(limit).read_to_end(&mut buf)?;
    Ok(buf)
}

pub fn read_text(resp: Response) -> Result<String> {
    let bytes = read_bytes(resp, 256 * 1024 * 1024)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn read_json(resp: Response) -> Result<Value> {
    let bytes = read_bytes(resp, 256 * 1024 * 1024)?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// GET → raise_for_status → JSON, with a timeout.
pub fn get_json(url: &str, timeout: Duration) -> Result<Value> {
    read_json(raise_for_status(send(get(url).timeout(timeout))?)?)
}

/// `urllib.parse.quote(s, safe="")`. Python's default is `safe="/"`, so a bare
/// `quote(s)` in the Python source is `quote_safe(s, "/")`.
pub fn quote(s: &str) -> String {
    quote_safe(s, "")
}

/// `urllib.parse.quote(s, safe=safe)` (letters, digits and `_.-~` are always safe).
pub fn quote_safe(s: &str, safe: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        let c = b as char;
        if c.is_ascii_alphanumeric() || "_.-~".contains(c) || safe.contains(c) {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// `urllib.parse.urlencode(pairs)` (quote_plus semantics).
pub fn urlencode(pairs: &[(&str, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", quote_plus(k), quote_plus(v)))
        .collect::<Vec<_>>()
        .join("&")
}

pub fn quote_plus(s: &str) -> String {
    quote_safe(s, " ").replace(' ', "+")
}
