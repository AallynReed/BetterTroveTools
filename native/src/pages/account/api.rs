//! Account's endpoints: Discord sign-in through the website, and the signed-in profile.

use iced::Task;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::core::{envelope, typed};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct User {
    pub avatar_url: Option<String>,
    pub display_name: Option<String>,
    pub username: Option<String>,
    pub discord_handle: Option<String>,
    pub is_verified: bool,
    pub email: Option<String>,
    pub claimed_trove_display: Option<String>,
    pub claim_verified: bool,
}

/// The signed-in user, or `None` when signed out.
fn user(v: Value) -> Result<Option<User>, String> {
    let data = envelope(v)?;
    if data.get("authenticated").and_then(Value::as_bool) != Some(true) {
        return Ok(None);
    }
    match data.get("user") {
        Some(u) if u.is_object() => serde_json::from_value(u.clone()).map(Some).map_err(|e| e.to_string()),
        _ => Ok(None),
    }
}

pub fn me() -> Task<Result<Option<User>, String>> {
    typed("site_auth_me", vec![], user)
}

/// Opens the website's Discord sign-in in the browser. It finishes through a `btt://` link.
pub fn begin_login() -> Task<Result<(), String>> {
    typed("site_auth_begin_login", vec![], |v| envelope(v).map(|_| ()))
}

/// Trades the one-time code from the `btt://auth/discord` link for a session.
pub fn complete(code: String) -> Task<Result<Option<User>, String>> {
    typed("site_auth_complete", vec![json!(code)], user)
}

pub fn logout() -> Task<Result<(), String>> {
    typed("site_auth_logout", vec![], |v| envelope(v).map(|_| ()))
}
