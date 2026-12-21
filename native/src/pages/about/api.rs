//! About's endpoints.

use iced::Task;
use serde_json::Value;

use crate::core::{blocking, envelope, s, typed};
use crate::i18n::t;

const CONTRIBUTORS: &str = "https://api.github.com/repos/AallynReed/BetterTroveTools/contributors";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SystemInfo {
    pub os: String,
    pub os_release: String,
    pub architecture: String,
    pub processor: String,
}

pub fn system_info() -> Task<Result<SystemInfo, String>> {
    typed("get_system_info", vec![], |v| {
        let d = envelope(v)?;
        Ok(SystemInfo { os: s(&d, "os"), os_release: s(&d, "os_release"), architecture: s(&d, "architecture"), processor: s(&d, "processor") })
    })
}

pub fn app_license() -> Task<Result<String, String>> {
    typed("get_app_license", vec![], |v| envelope(v).map(|d| s(&d, "text")))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Contributor {
    pub login: String,
    pub avatar: String,
    pub url: String,
    pub contributions: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Commit {
    pub short_sha: String,
    pub url: String,
    /// The conventional-commit prefix of the first line, such as `feat(ui):`, and its type.
    pub prefix: Option<(String, String)>,
    pub rest: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub version: String,
    pub commits: Vec<Commit>,
}

/// GETs JSON off the UI thread, logged in the network list under `label`.
fn get(name: &'static str, label: String, url: String) -> Task<Result<Value, String>> {
    blocking(name, move || {
        let ctx = btt_core::ctx::try_ctx().ok_or("core is not running")?;
        let req = ctx.external_request(&label, &url);
        let got = btt_core::http::get_json(&url, std::time::Duration::from_secs(15));
        req.finish(got.is_ok());
        got.map_err(|e| e.to_string())
    })
    .map(|r| r.and_then(|x| x))
}

pub fn contributors() -> Task<Result<Vec<Contributor>, String>> {
    get("about-contributors", t("about.fetching_contributors"), CONTRIBUTORS.to_string()).map(|r| r.map(|v| parse_contributors(&v)))
}

/// The supporter wall, in the order the site lists it.
pub fn supporters() -> Task<Result<Vec<String>, String>> {
    get("about-supporters", t("about.fetching_supporters"), format!("{}/misc/supporters", btt_core::KIWI_API_BASE)).map(|r| r.map(|v| parse_supporters(&v)))
}

/// The changelog grouped by release, or the reason it could not be shown.
pub fn changelog() -> Task<Result<Vec<Group>, String>> {
    get("about-changelog", t("about.fetching_changelog_commits"), format!("{}/btt/changelog", btt_core::KIWI_API_BASE)).map(|r| match r {
        Ok(v) if v.get("rate_limited").and_then(Value::as_bool) == Some(true) => Err(t("about.changelog_rate_limited")),
        Ok(v) => Ok(parse_changelog(&v)),
        Err(e) => {
            crate::log::warn("about", format!("changelog: {e}"));
            Err(t("about.changelog_load_failed"))
        }
    })
}

pub fn parse_contributors(v: &Value) -> Vec<Contributor> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter(|c| !s(c, "login").is_empty())
        .map(|c| Contributor { login: s(c, "login"), avatar: s(c, "avatar_url"), url: s(c, "html_url"), contributions: c.get("contributions").and_then(Value::as_i64).unwrap_or(0) })
        .collect()
}

pub fn parse_supporters(v: &Value) -> Vec<String> {
    v.get("supporters").and_then(Value::as_array).into_iter().flatten().filter_map(|n| n.as_str().map(str::trim).filter(|n| !n.is_empty()).map(String::from)).collect()
}

/// `type(scope):` or `type:` at the start of a first line.
fn split_prefix(line: &str) -> Option<(String, String)> {
    let letters = line.chars().take_while(|c| c.is_ascii_alphabetic()).count();
    if letters == 0 {
        return None;
    }
    let mut end = letters;
    if line[end..].starts_with('(') {
        end += line[end..].find(')')? + 1;
        if end == letters + 2 {
            return None;
        }
    }
    line[end..].starts_with(':').then(|| (line[..end + 1].to_string(), line[..letters].to_lowercase()))
}

pub fn parse_changelog(v: &Value) -> Vec<Group> {
    v.get("groups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|g| {
            let version = s(g, "version");
            let commits = g
                .get("commits")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|c| {
                    let message = s(c, "message");
                    let first = message.lines().next().unwrap_or_default().to_string();
                    let prefix = split_prefix(&first).map(|(p, kind)| {
                        let given = s(c, "type").to_lowercase();
                        (p, if given.is_empty() { kind } else { given })
                    });
                    let rest = match &prefix {
                        Some((p, _)) => first[p.len()..].to_string(),
                        None => first,
                    };
                    let sha = s(c, "sha");
                    let short = s(c, "short_sha");
                    Commit { short_sha: if short.is_empty() { sha.chars().take(7).collect() } else { short }, url: s(c, "url"), prefix, rest }
                })
                .collect();
            Group { version: if version == "Unreleased" { t("about.unreleased") } else { version }, commits }
        })
        .filter(|g: &Group| !g.commits.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn changelog_groups_and_prefixes() {
        crate::i18n::set_language("en_US");
        let v = json!({ "groups": [
            { "version": "Unreleased", "commits": [
                { "sha": "abcdef0123", "url": "https://x/1", "message": "feat(ui): add tiles\n\nbody" },
                { "sha": "1234567890", "short_sha": "1234567", "url": "https://x/2", "message": "Plain message" },
                { "sha": "fedcba9876", "url": "https://x/3", "message": "fix: crash", "type": "Fix" }
            ]},
            { "version": "v1.0", "commits": [] }
        ]});
        let groups = parse_changelog(&v);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].version, "Unreleased");
        let c = &groups[0].commits;
        assert_eq!(c[0].short_sha, "abcdef0");
        assert_eq!(c[0].prefix, Some(("feat(ui):".into(), "feat".into())));
        assert_eq!(c[0].rest, " add tiles");
        assert_eq!(c[1].prefix, None);
        assert_eq!(c[1].rest, "Plain message");
        assert_eq!(c[2].prefix, Some(("fix:".into(), "fix".into())));
        assert_eq!(split_prefix("feat(): x"), None);
        assert_eq!(split_prefix("12: x"), None);
    }

    #[test]
    fn supporters_and_contributors() {
        assert_eq!(parse_supporters(&json!({ "supporters": [" Ann ", "", 3, "Bo"] })), vec!["Ann", "Bo"]);
        let c = parse_contributors(&json!([{ "login": "a", "avatar_url": "u", "html_url": "h", "contributions": 4 }, { "login": "" }]));
        assert_eq!(c, vec![Contributor { login: "a".into(), avatar: "u".into(), url: "h".into(), contributions: 4 }]);
        assert!(parse_contributors(&json!({ "message": "rate limited" })).is_empty());
    }
}
