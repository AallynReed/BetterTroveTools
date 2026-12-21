//! The app's own updates, as `runUpdateCheck` and `checkDesktopUpdate` in the old web main.js:
//! a check at launch, every five minutes and on demand, through the Kiwi API's `btt/check`
//! relay, then core's installer for this install type, or the release page when it has none.

use std::cmp::Ordering;
use std::time::Duration;

use iced::Task;
use serde_json::{json, Value};

use crate::core::{self, envelope, s, typed, Settings};
use crate::i18n::t;
use crate::pages::Tone;

pub const INTERVAL: Duration = Duration::from_secs(5 * 60);
const EXIT_DELAY_SECS: f64 = 2.2;

// --- Versions --------------------------------------------------------------------------

/// `YYYY.MM.XX` with an optional `a` or `b`; same numbers sort alpha < beta < stable.
#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    parts: Vec<u64>,
    stage: u8,
}

pub fn normalize(tag: &str) -> &str {
    let tag = tag.trim();
    tag.strip_prefix(['v', 'V']).unwrap_or(tag)
}

pub fn parse(tag: &str) -> Option<Version> {
    let tag = normalize(tag);
    let (numbers, stage) = match tag.chars().last()?.to_ascii_lowercase() {
        'a' => (&tag[..tag.len() - 1], 0),
        'b' => (&tag[..tag.len() - 1], 1),
        _ => (tag, 2),
    };
    let parts = numbers.split('.').map(|p| if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) { p.parse().ok() } else { None }).collect::<Option<Vec<u64>>>()?;
    Some(Version { parts, stage })
}

/// As `compareVersionTags`: missing parts count as 0, and a tag that does not parse compares equal.
pub fn compare(a: &str, b: &str) -> Ordering {
    let (Some(a), Some(b)) = (parse(a), parse(b)) else { return Ordering::Equal };
    for i in 0..a.parts.len().max(b.parts.len()) {
        let (x, y) = (a.parts.get(i).copied().unwrap_or(0), b.parts.get(i).copied().unwrap_or(0));
        if x != y {
            return x.cmp(&y);
        }
    }
    a.stage.cmp(&b.stage)
}

pub fn is_prerelease(tag: &str) -> bool {
    parse(tag).is_some_and(|v| v.stage < 2)
}

pub fn is_beta(tag: &str) -> bool {
    parse(tag).is_some_and(|v| v.stage == 1)
}

/// Testers already on a beta pre-date the opt-in, so an unset `beta_builds` starts on for them.
pub fn seeds_beta(settings: &Settings, installed: &str) -> bool {
    !settings.raw.contains_key("beta_builds") && is_prerelease(installed)
}

/// Opting in to betas means "always the newest build", so both channels are asked.
pub fn channels(beta: bool) -> &'static [&'static str] {
    if beta {
        &["release", "beta"]
    } else {
        &["release"]
    }
}

// --- Releases --------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub tag: String,
    pub html_url: String,
    pub assets: Vec<Asset>,
}

/// One channel's answer from `kiwi_request`'s `{status, body}`. `Ok(None)`: nothing newer there.
pub fn read_check(reply: &Value) -> Result<Option<Release>, String> {
    let status = reply.get("status").and_then(Value::as_u64).unwrap_or(0);
    if !(200..300).contains(&status) {
        return Err(format!("btt/check answered HTTP {status}"));
    }
    let body: Value = serde_json::from_str(reply.get("body").and_then(Value::as_str).unwrap_or("")).map_err(|e| format!("btt/check: {e}"))?;
    let latest = body.get("latest").filter(|l| l.is_object());
    let (true, Some(latest)) = (body.get("update_available") == Some(&Value::Bool(true)), latest) else { return Ok(None) };
    let release = latest.get("release").cloned().unwrap_or_default();
    let assets: Vec<Asset> = latest
        .get("assets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|a| !s(a, "url").is_empty())
        .map(|a| Asset { name: s(a, "name"), url: s(a, "url"), size: a.get("size").and_then(Value::as_u64).unwrap_or(0) })
        .collect();
    let tag = s(&release, "tag_name");
    if tag.is_empty() || assets.is_empty() {
        return Ok(None);
    }
    Ok(Some(Release { tag, html_url: s(&release, "html_url"), assets }))
}

/// The newest release across the channels that is newer than `installed`. Unlike the web, a
/// failed channel is an error unless another channel found an update.
pub fn best(installed: &str, answers: Vec<Result<Option<Release>, String>>) -> Result<Option<Release>, String> {
    let mut found: Option<Release> = None;
    let mut errors = Vec::new();
    for answer in answers {
        match answer {
            Ok(Some(r)) => {
                if parse(&r.tag).is_some() && compare(&r.tag, installed) != Ordering::Greater {
                    continue;
                }
                if found.as_ref().is_none_or(|b| compare(&r.tag, &b.tag) == Ordering::Greater) {
                    found = Some(r);
                }
            }
            Ok(None) => {}
            Err(e) => errors.push(e),
        }
    }
    match found {
        Some(r) => Ok(Some(r)),
        None if !errors.is_empty() => Err(errors.join("; ")),
        None => Ok(None),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Msi,
    AppImage,
    Deb,
    Manual,
}

impl Mode {
    fn from_core(mode: &str) -> Option<Mode> {
        match mode {
            "msi" => Some(Mode::Msi),
            "appimage" => Some(Mode::AppImage),
            "deb" => Some(Mode::Deb),
            "manual" => Some(Mode::Manual),
            _ => None,
        }
    }

    fn suffix(self) -> Option<&'static str> {
        match self {
            Mode::Msi => Some(".msi"),
            Mode::AppImage => Some(".appimage"),
            Mode::Deb => Some(".deb"),
            Mode::Manual => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub platform: String,
    pub mode: Mode,
}

/// The installer this install can run itself; `None` means open the release page.
pub fn asset_for(release: &Release, mode: Mode) -> Option<Asset> {
    let suffix = mode.suffix()?;
    release.assets.iter().find(|a| a.name.to_lowercase().ends_with(suffix)).cloned()
}

// --- Endpoints -------------------------------------------------------------------------

fn target() -> Task<Result<Target, String>> {
    typed("get_update_target", vec![], |v| {
        let mode = s(&v, "mode");
        let mode = Mode::from_core(&mode).ok_or_else(|| format!("get_update_target returned an unknown mode '{mode}'"))?;
        Ok(Target { platform: s(&v, "platform"), mode })
    })
}

fn check(installed: &str, platform: &str, channel: &str) -> Task<Result<Option<Release>, String>> {
    let query = url::form_urlencoded::Serializer::new(String::new()).append_pair("installed", installed).append_pair("platform", platform).append_pair("channel", channel).finish();
    let args = vec![json!("GET"), json!(format!("btt/check?{query}")), json!({}), json!(t("app.looking_for_updates"))];
    typed("kiwi_request", args, |v| Ok(read_check(&v))).map(|r| r.and_then(|x| x))
}

/// Every channel in turn, then the best answer.
fn check_all(installed: String, platform: String, beta: bool) -> Task<Result<Option<Release>, String>> {
    let mut task: Task<Vec<Result<Option<Release>, String>>> = Task::done(Vec::new());
    for channel in channels(beta) {
        let (installed, platform) = (installed.clone(), platform.clone());
        task = task.then(move |mut done| {
            check(&installed, &platform, channel).map(move |r| {
                done.push(r);
                std::mem::take(&mut done)
            })
        });
    }
    task.map(move |answers| best(&installed, answers))
}

fn start_install(release: &Release, asset: &Asset) -> Task<Result<(), String>> {
    let args = vec![json!(asset.url), json!(release.tag), json!(asset.name), json!(asset.size)];
    typed("start_self_update", args, |v| envelope(v).map(|_| ()))
}

fn finalize() -> Task<Result<(), String>> {
    typed("finalize_self_update_exit", vec![json!(EXIT_DELAY_SECS)], |v| envelope(v).map(|_| ()))
}

pub fn clear_cache() -> Task<Result<(), String>> {
    typed("clear_update_cache", vec![], |v| envelope(v).map(|_| ()))
}

// --- State -----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub release: Release,
    pub asset: Option<Asset>,
}

impl Offer {
    pub fn version(&self) -> &str {
        normalize(&self.release.tag)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    Install,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Downloading,
    Installing,
}

#[derive(Debug, Default)]
pub struct State {
    target: Option<Target>,
    started: bool,
    checking: bool,
    manual: bool,
    cache_cleared: bool,
    demo: bool,
    pub offer: Option<Offer>,
    pub ask: Option<Ask>,
    pub phase: Option<Phase>,
}

impl State {
    pub fn checking(&self) -> bool {
        self.checking
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Check { manual: bool },
    Tick,
    Target(Result<Target, String>),
    Checked(Result<Option<Release>, String>),
    Press,
    Confirm,
    Cancel,
    Started(Result<(), String>),
    Finalized(Result<(), String>),
    CacheCleared(Result<(), String>),
}

/// What the shell does for the update flow.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    Toast(String, Tone),
    OpenUrl(String),
    /// Run [`clear_cache`]: the installer a past update left behind.
    ClearCache,
    Quit,
}

/// What the shell knows that a check needs.
pub struct Context<'a> {
    pub installed: &'a str,
    pub beta: bool,
}

/// The launch check and the five-minute chain, once per run.
pub fn start(state: &mut State, cx: &Context) -> (Task<Message>, Vec<Effect>) {
    if std::mem::replace(&mut state.started, true) {
        return (Task::none(), vec![]);
    }
    if let Some(stage) = demo_stage() {
        state.demo(&stage);
        return (Task::none(), vec![]);
    }
    let (check, effects) = update(state, Message::Check { manual: false }, cx);
    (Task::batch([check, core::after(INTERVAL).map(|_| Message::Tick)]), effects)
}

pub fn update(state: &mut State, message: Message, cx: &Context) -> (Task<Message>, Vec<Effect>) {
    let none = |effects| (Task::none(), effects);
    match message {
        Message::Check { manual } => {
            if !state.started || state.demo || state.checking || state.phase.is_some() || state.ask.is_some() {
                return none(vec![]);
            }
            state.checking = true;
            state.manual = manual;
            if parse(cx.installed).is_none() {
                return update(state, Message::Checked(Err(format!("the installed version '{}' does not parse", cx.installed))), cx);
            }
            match &state.target {
                Some(target) => (check_all(cx.installed.to_string(), target.platform.clone(), cx.beta).map(Message::Checked), vec![]),
                None => (target().map(Message::Target), vec![]),
            }
        }
        Message::Tick => {
            let (check, effects) = update(state, Message::Check { manual: false }, cx);
            (Task::batch([check, core::after(INTERVAL).map(|_| Message::Tick)]), effects)
        }
        Message::Target(Ok(target)) => {
            let task = check_all(cx.installed.to_string(), target.platform.clone(), cx.beta).map(Message::Checked);
            state.target = Some(target);
            (task, vec![])
        }
        Message::Target(Err(e)) => update(state, Message::Checked(Err(e)), cx),
        Message::Checked(result) => {
            state.checking = false;
            let manual = std::mem::take(&mut state.manual);
            match result {
                Ok(Some(release)) => {
                    let mode = state.target.as_ref().map(|t| t.mode).unwrap_or(Mode::Manual);
                    crate::log::info("update", format!("{} is available ({:?})", release.tag, mode));
                    state.offer = Some(Offer { asset: asset_for(&release, mode), release });
                    none(vec![])
                }
                Ok(None) => {
                    crate::log::info("update", format!("{} is the newest build", cx.installed));
                    state.offer = None;
                    let mut effects = if manual { vec![Effect::Toast(t("app.you_re_on_the_latest_version"), Tone::Info)] } else { vec![] };
                    if !std::mem::replace(&mut state.cache_cleared, true) {
                        effects.push(Effect::ClearCache);
                    }
                    none(effects)
                }
                Err(e) => {
                    crate::log::warn("update", format!("check failed: {e}"));
                    none(if manual { vec![Effect::Toast(t("app.failed_to_check_for_updates"), Tone::Problem)] } else { vec![] })
                }
            }
        }
        Message::Press => {
            let Some(offer) = &state.offer else { return none(vec![]) };
            if state.phase.is_some() {
                return none(vec![]);
            }
            if offer.asset.is_some() {
                state.ask = Some(Ask::Install);
                return none(vec![]);
            }
            none(vec![open_release(offer)])
        }
        Message::Cancel => {
            state.ask = None;
            none(vec![])
        }
        Message::Confirm => match (state.ask.take(), &state.offer) {
            (Some(Ask::Install), Some(Offer { release, asset: Some(asset) })) => {
                state.phase = Some(Phase::Downloading);
                if state.demo {
                    return none(vec![]);
                }
                crate::log::info("update", format!("installing {}", release.tag));
                (start_install(release, asset).map(Message::Started), vec![])
            }
            (Some(Ask::Failed(_)), Some(offer)) => none(vec![open_release(offer)]),
            _ => none(vec![]),
        },
        Message::Started(Ok(())) => {
            state.phase = Some(Phase::Installing);
            (finalize().map(Message::Finalized), vec![])
        }
        Message::Started(Err(e)) => {
            crate::log::warn("update", format!("install did not start: {e}"));
            state.phase = None;
            state.ask = Some(Ask::Failed(e));
            none(vec![])
        }
        Message::Finalized(Ok(())) => none(vec![]),
        Message::Finalized(Err(e)) => {
            crate::log::warn("update", format!("finalize_self_update_exit: {e}"));
            none(vec![Effect::Quit])
        }
        Message::CacheCleared(result) => {
            if let Err(e) = result {
                crate::log::warn("update", format!("clear_update_cache: {e}"));
            }
            none(vec![])
        }
    }
}

fn open_release(offer: &Offer) -> Effect {
    if offer.release.html_url.is_empty() {
        crate::log::warn("update", format!("{} has no release page", offer.release.tag));
        return Effect::Toast(t("app.failed_to_start_self_update"), Tone::Problem);
    }
    Effect::OpenUrl(offer.release.html_url.clone())
}

/// Debug builds can show a stage without any network or installer:
/// `BTT_NATIVE_UPDATE=available|confirm|downloading|installing|failed`.
fn demo_stage() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("BTT_NATIVE_UPDATE").ok().filter(|v| !v.is_empty())
}

impl State {
    fn demo(&mut self, stage: &str) {
        let asset = Asset { name: "BetterTroveTools-2099.01.01.msi".into(), url: "https://example.invalid/BetterTroveTools-2099.01.01.msi".into(), size: 1 };
        let release = Release { tag: "2099.01.01".into(), html_url: "https://example.invalid/releases/2099.01.01".into(), assets: vec![asset.clone()] };
        self.demo = true;
        self.target = Some(Target { platform: std::env::consts::OS.into(), mode: Mode::Msi });
        self.offer = Some(Offer { release, asset: Some(asset) });
        match stage {
            "confirm" => self.ask = Some(Ask::Install),
            "downloading" => self.phase = Some(Phase::Downloading),
            "installing" => self.phase = Some(Phase::Installing),
            "failed" => self.ask = Some(Ask::Failed("The download was cut short (12 of 34 bytes).".into())),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> Release {
        Release { tag: tag.into(), html_url: format!("https://x/{tag}"), assets: vec![Asset { name: format!("BTT-{tag}.msi"), url: "https://x/a".into(), size: 3 }] }
    }

    fn reply(body: Value) -> Value {
        json!({"status": 200, "body": body.to_string()})
    }

    #[test]
    fn versions_compare_like_the_web() {
        assert_eq!(compare("2026.12.03", "2026.12.02"), Ordering::Greater);
        assert_eq!(compare("v2026.12.03", "2026.12.03"), Ordering::Equal);
        assert_eq!(compare("2026.12.03b", "2026.12.03"), Ordering::Less);
        assert_eq!(compare("2026.12.03a", "2026.12.03b"), Ordering::Less);
        assert_eq!(compare("2026.12.04b", "2026.12.03"), Ordering::Greater);
        assert_eq!(compare("2026.12", "2026.12.0"), Ordering::Equal);
        assert_eq!(compare("2026.10.10", "2026.9.30"), Ordering::Greater);
        assert_eq!(compare("nightly", "2026.12.03"), Ordering::Equal);
        assert!(parse("2026.12.03B").is_some());
        assert!(parse("2026..03").is_none());
        assert!(parse("2026.12.03rc").is_none());
        assert!(parse("").is_none());
        assert!(is_beta("v2026.12.03b") && is_prerelease("2026.12.03a") && !is_prerelease("2026.12.03"));
        assert_eq!(normalize(" v2026.12.03 "), "2026.12.03");
    }

    #[test]
    fn beta_opt_in_asks_both_channels_and_seeds_for_testers() {
        assert_eq!(channels(false), ["release"]);
        assert_eq!(channels(true), ["release", "beta"]);
        let unset = Settings::default();
        assert!(seeds_beta(&unset, "2026.12.03b"));
        assert!(!seeds_beta(&unset, "2026.12.03"));
        let mut off = Settings::default();
        off.set("beta_builds", json!(false));
        assert!(!seeds_beta(&off, "2026.12.03b"));
    }

    #[test]
    fn the_newest_newer_build_wins() {
        let installed = "2026.12.03";
        assert_eq!(best(installed, vec![Ok(Some(release("2026.12.05"))), Ok(Some(release("2026.12.04b")))]), Ok(Some(release("2026.12.05"))));
        assert_eq!(best(installed, vec![Ok(Some(release("2026.12.04"))), Ok(Some(release("2026.12.06b")))]), Ok(Some(release("2026.12.06b"))));
        assert_eq!(best(installed, vec![Ok(None), Ok(Some(release("2026.12.03b")))]), Ok(None), "a beta never walks a release back");
        assert_eq!(best(installed, vec![Ok(Some(release("2026.12.03")))]), Ok(None));
        assert_eq!(best(installed, vec![Ok(Some(release("latest")))]), Ok(Some(release("latest"))), "an unparsed tag passes, as on the web");
        assert_eq!(best(installed, vec![Ok(None), Err("down".into())]), Err("down".into()));
        assert_eq!(best(installed, vec![Err("down".into()), Ok(Some(release("2026.12.04")))]), Ok(Some(release("2026.12.04"))));
        assert_eq!(best(installed, vec![]), Ok(None));
    }

    #[test]
    fn check_answers_are_read() {
        let body = json!({"update_available": true, "latest": {"release": {"tag_name": "2026.12.05", "html_url": "https://r", "prerelease": false}, "assets": [{"name": "a.msi", "url": "https://a", "size": 42}, {"name": "b", "url": ""}]}});
        let r = read_check(&reply(body)).unwrap().unwrap();
        assert_eq!((r.tag.as_str(), r.html_url.as_str(), r.assets.len(), r.assets[0].size), ("2026.12.05", "https://r", 1, 42));
        assert_eq!(read_check(&reply(json!({"update_available": false, "latest": null}))), Ok(None));
        assert_eq!(read_check(&reply(json!({"update_available": true, "latest": {"release": {"tag_name": "x"}, "assets": []}}))), Ok(None));
        assert!(read_check(&json!({"status": 503, "body": ""})).is_err());
        assert!(read_check(&json!({"status": 200, "body": "<html>"})).is_err());
    }

    #[test]
    fn assets_match_the_install_type() {
        let r = Release { tag: "1".into(), html_url: String::new(), assets: ["x.deb", "x.AppImage", "x.MSI"].iter().map(|n| Asset { name: n.to_string(), url: "u".into(), size: 0 }).collect() };
        assert_eq!(asset_for(&r, Mode::Msi).unwrap().name, "x.MSI");
        assert_eq!(asset_for(&r, Mode::AppImage).unwrap().name, "x.AppImage");
        assert_eq!(asset_for(&r, Mode::Deb).unwrap().name, "x.deb");
        assert_eq!(asset_for(&r, Mode::Manual), None);
        assert_eq!(Mode::from_core("portable"), None);
    }

    #[test]
    fn the_flow_offers_asks_and_reports() {
        crate::i18n::set_language("en_US");
        let cx = Context { installed: "2026.12.03", beta: false };
        let mut state = State { target: Some(Target { platform: "windows".into(), mode: Mode::Manual }), started: true, checking: true, manual: true, ..State::default() };
        let (_, fx) = update(&mut state, Message::Checked(Ok(Some(release("2026.12.04")))), &cx);
        assert!(fx.is_empty() && !state.checking());
        let (_, fx) = update(&mut state, Message::Press, &cx);
        assert_eq!(fx, vec![Effect::OpenUrl("https://x/2026.12.04".into())], "manual installs open the release page");
        assert_eq!(state.ask, None);

        state.offer = Some(Offer { asset: asset_for(&release("2026.12.04"), Mode::Msi), release: release("2026.12.04") });
        let _ = update(&mut state, Message::Press, &cx);
        assert_eq!(state.ask, Some(Ask::Install));
        let _ = update(&mut state, Message::Cancel, &cx);
        assert_eq!(state.ask, None);
        let _ = update(&mut state, Message::Started(Err("cut short".into())), &cx);
        assert_eq!((state.phase, state.ask.clone()), (None, Some(Ask::Failed("cut short".into()))));
        let (_, fx) = update(&mut state, Message::Confirm, &cx);
        assert_eq!(fx, vec![Effect::OpenUrl("https://x/2026.12.04".into())]);

        state.checking = true;
        state.manual = true;
        let (_, fx) = update(&mut state, Message::Checked(Err("offline".into())), &cx);
        assert_eq!(fx, vec![Effect::Toast("Couldn't check for updates.".into(), Tone::Problem)]);
        assert!(state.offer.is_some(), "a failed check keeps the offer");
        assert!(!state.cache_cleared);

        state.checking = true;
        state.manual = true;
        let (_, fx) = update(&mut state, Message::Checked(Ok(None)), &cx);
        assert_eq!(fx, vec![Effect::Toast("You're on the latest version.".into(), Tone::Info), Effect::ClearCache]);
        assert!(state.offer.is_none());
        state.checking = true;
        let (_, fx) = update(&mut state, Message::Checked(Ok(None)), &cx);
        assert_eq!(fx, vec![], "the cache is cleared once per run and background checks stay quiet");

        state.ask = Some(Ask::Install);
        let _ = update(&mut state, Message::Check { manual: false }, &cx);
        assert!(!state.checking(), "no check while a question is open");
        state.ask = None;
        state.phase = Some(Phase::Installing);
        let _ = update(&mut state, Message::Check { manual: true }, &cx);
        assert!(!state.checking(), "no check while installing");
    }

    #[test]
    #[ignore = "needs the network"]
    fn the_live_relay_answers_in_the_expected_shape() {
        btt_core::ctx::testing::init();
        let path = "btt/check?installed=2026.10.06&platform=windows&channel=release";
        let reply = btt_core::call("kiwi_request", vec![json!("GET"), json!(path)]).unwrap().unwrap();
        let release = read_check(&reply).unwrap().expect("an old install is offered an update");
        assert!(compare(&release.tag, "2026.10.06") == Ordering::Greater, "{release:?}");
        assert!(asset_for(&release, Mode::Msi).is_some(), "{release:?}");
    }

    #[test]
    fn reused_strings_exist() {
        crate::i18n::set_language("en_US");
        for id in [
            "app.update_v_version",
            "app.a_new_version_is_available_click_to_upda_1d6574",
            "app.check_for_updates",
            "app.looking_for_updates",
            "app.install_update",
            "app.download_and_install_v_version_now_the_a_2231eb",
            "app.update_now",
            "app.updating_better_trove_tools",
            "app.downloading_the_installer_and_preparing_6c20a2",
            "app.installing_update",
            "app.closing_the_app_window_and_starting_the_e43133",
            "app.failed_to_start_self_update",
            "app.open_release",
            "app.you_re_on_the_latest_version",
            "app.failed_to_check_for_updates",
        ] {
            assert_ne!(t(id), id, "{id} is missing from the locale");
        }
    }
}
