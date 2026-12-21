//! Feedback's endpoint: a multipart post to the Kiwi API's `misc/feedback`.

use base64::Engine;
use iced::Task;
use serde_json::{json, Value};

use crate::core::{envelope, typed};
use crate::i18n::t;

#[derive(Debug, Clone)]
pub struct Attachment {
    pub name: String,
    pub content_type: &'static str,
    pub bytes: std::sync::Arc<[u8]>,
}

pub struct Report {
    pub category: String,
    pub message: String,
    pub contact: String,
    pub app_version: String,
}

/// Why the server turned a report away.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    RateLimited,
    Other(String),
}

pub fn send(report: Report, attachments: &[Attachment]) -> Task<Result<(), Refusal>> {
    let mut form = vec![json!({"name": "message", "value": report.message}), json!({"name": "category", "value": report.category})];
    if !report.contact.is_empty() {
        form.push(json!({"name": "contact", "value": report.contact}));
    }
    if !report.app_version.is_empty() {
        form.push(json!({"name": "app_version", "value": report.app_version}));
    }
    for a in attachments {
        let data = base64::engine::general_purpose::STANDARD.encode(&a.bytes);
        form.push(json!({"name": "attachments", "filename": a.name, "content_type": a.content_type, "data_b64": data}));
    }
    let args = vec![json!("POST"), json!("misc/feedback"), json!({ "form": form }), json!(t("feedback.sending"))];
    typed("kiwi_request", args, |v| Ok(envelope(v))).map(|r| match r.and_then(|x| x) {
        Ok(reply) => answer(&reply),
        Err(e) => Err(Refusal::Other(e)),
    })
}

fn answer(reply: &Value) -> Result<(), Refusal> {
    let status = reply.get("status").and_then(Value::as_u64).unwrap_or(0);
    if (200..300).contains(&status) {
        return Ok(());
    }
    let body: Value = reply.get("body").and_then(Value::as_str).and_then(|b| serde_json::from_str(b).ok()).unwrap_or(Value::Null);
    let error = body.get("error");
    let field = |k: &str| error.and_then(|e| e.get(k)).and_then(Value::as_str).map(str::to_string);
    if status == 429 || field("code").as_deref() == Some("rate_limited") {
        return Err(Refusal::RateLimited);
    }
    let mut parts = vec![field("message").unwrap_or_else(|| format!("HTTP {status}"))];
    if let Some(id) = field("request_id") {
        parts.push(format!("({id})"));
    }
    Err(Refusal::Other(parts.join(" ")))
}

/// The accepted image types, by extension, as the web form's file types.
pub fn content_type(name: &str) -> Option<&'static str> {
    let ext = name.rsplit('.').next()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_refusals_read_like_the_web() {
        assert_eq!(answer(&json!({"status": 201, "body": ""})), Ok(()));
        assert_eq!(answer(&json!({"status": 429, "body": ""})), Err(Refusal::RateLimited));
        let body = json!({"error": {"code": "rate_limited"}}).to_string();
        assert_eq!(answer(&json!({"status": 400, "body": body})), Err(Refusal::RateLimited));
        let body = json!({"error": {"code": "bad", "message": "Too long", "request_id": "r1"}}).to_string();
        assert_eq!(answer(&json!({"status": 400, "body": body})), Err(Refusal::Other("Too long (r1)".into())));
        assert_eq!(content_type("Shot.JPG"), Some("image/jpeg"));
        assert_eq!(content_type("notes.txt"), None);
    }
}
