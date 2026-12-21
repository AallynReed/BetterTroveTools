//! The rail clock's Global Times dialog (main.js `server-time-modal`): Trove time, a dozen zones
//! side by side, and a converter from any of them to Trove time and Discord timestamps.
//!
//! The zones' daylight-saving rules are written out here rather than read from a time zone
//! database: the US, EU and Sydney rules below are the ones in force, the rest have none.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use iced::widget::{column, container, row, Column};
use iced::{Alignment, Background, Length};

use crate::i18n::{t, tn};
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

const HOUR: i64 = 3600;
const TROVE: i64 = -11 * HOUR;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Rule {
    Trove,
    Local,
    Fixed(i64),
    /// US: second Sunday of March to first Sunday of November, at 02:00 local.
    Us(i64),
    /// EU: last Sunday of March to last Sunday of October, at 01:00 UTC.
    Eu(i64),
    /// Sydney: first Sunday of October to first Sunday of April.
    Sydney,
}

/// The web's `globalTimezones`, names as its locale content keys.
const ZONES: [(&str, Rule); 12] = [
    ("Trove Server (Reset)", Rule::Trove),
    ("Local Time", Rule::Local),
    ("UTC", Rule::Fixed(0)),
    ("Brazil (Brasília)", Rule::Fixed(-3 * HOUR)),
    ("US Eastern", Rule::Us(-5 * HOUR)),
    ("US Pacific", Rule::Us(-8 * HOUR)),
    ("Portugal / UK", Rule::Eu(0)),
    ("Central Europe (FR, DE, ES)", Rule::Eu(HOUR)),
    ("Russia (Moscow)", Rule::Fixed(3 * HOUR)),
    ("China (Beijing)", Rule::Fixed(8 * HOUR)),
    ("Japan & South Korea", Rule::Fixed(9 * HOUR)),
    ("Australia (Sydney)", Rule::Sydney),
];
const LOCAL: usize = 1;

/// Discord's timestamp styles in the web's order, with their caption ids.
const FORMATS: [(char, &str); 7] = [('t', "app.short_time"), ('T', "app.long_time"), ('d', "app.short_date"), ('D', "app.long_date"), ('f', "app.short_d_t"), ('F', "app.long_d_t"), ('R', "app.relative")];

fn sunday(year: i32, month: u32, nth: u32) -> NaiveDate {
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or_default();
    let ahead = (7 - first.weekday().num_days_from_sunday()) % 7;
    first + Duration::days(i64::from(ahead + 7 * (nth - 1)))
}

fn last_sunday(year: i32, month: u32) -> NaiveDate {
    let next = if month == 12 { NaiveDate::from_ymd_opt(year + 1, 1, 1) } else { NaiveDate::from_ymd_opt(year, month + 1, 1) }.unwrap_or_default();
    let last = next - Duration::days(1);
    last - Duration::days(i64::from(last.weekday().num_days_from_sunday()))
}

fn at(date: NaiveDate, hour: u32) -> i64 {
    date.and_hms_opt(hour, 0, 0).unwrap_or_default().and_utc().timestamp()
}

/// Seconds east of UTC in `rule` at the instant `ts`.
fn offset(rule: Rule, ts: i64) -> i64 {
    let year = DateTime::from_timestamp(ts, 0).unwrap_or_default().year();
    match rule {
        Rule::Trove => TROVE,
        Rule::Local => Local.timestamp_opt(ts, 0).single().map_or(0, |d| i64::from(d.offset().local_minus_utc())),
        Rule::Fixed(o) => o,
        Rule::Us(std) => {
            let start = at(sunday(year, 3, 2), 2) - std;
            let end = at(sunday(year, 11, 1), 2) - std - HOUR;
            std + if (start..end).contains(&ts) { HOUR } else { 0 }
        }
        Rule::Eu(std) => {
            let (start, end) = (at(last_sunday(year, 3), 1), at(last_sunday(year, 10), 1));
            std + if (start..end).contains(&ts) { HOUR } else { 0 }
        }
        Rule::Sydney => {
            let std = 10 * HOUR;
            let start = at(sunday(year, 10, 1), 2) - std;
            let end = at(sunday(year, 4, 1), 3) - std - HOUR;
            std + if ts >= start || ts < end { HOUR } else { 0 }
        }
    }
}

fn wall(rule: Rule, ts: i64) -> NaiveDateTime {
    DateTime::from_timestamp(ts + offset(rule, ts), 0).unwrap_or_default().naive_utc()
}

/// The instant a wall-clock time in `rule` names; in a skipped or repeated hour, the earlier reading.
fn instant(rule: Rule, wall: NaiveDateTime) -> i64 {
    let naive = wall.and_utc().timestamp();
    let first = naive - offset(rule, naive);
    naive - offset(rule, first)
}

pub fn trove_now() -> (String, String) {
    let w = wall(Rule::Trove, Utc::now().timestamp());
    (w.format("%a, %b %-d").to_string(), w.format("%H:%M:%S").to_string())
}

fn parse_input(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim().replace('T', " ");
    ["%Y-%m-%d %H:%M", "%Y-%m-%d %H:%M:%S"].iter().find_map(|f| NaiveDateTime::parse_from_str(&s, f).ok())
}

/// `formatUtcTimestamp`: what "Copy normal timestamp" copies.
fn utc_text(ts: i64) -> String {
    DateTime::from_timestamp(ts, 0).unwrap_or_default().format("%Y-%m-%d %H:%M:%S UTC").to_string()
}

fn relative(ts: i64, now: i64) -> String {
    let minutes = (ts - now) as f64 / 60.0;
    let round = |x: f64| (x + 0.5).floor() as i64;
    let (n, unit) = match minutes.abs() {
        m if m < 60.0 => (round(minutes), "minutes"),
        m if m < 1440.0 => (round(minutes / 60.0), "hours"),
        m if m < 43200.0 => (round(minutes / 1440.0), "days"),
        _ => (round(minutes / 43200.0), "months"),
    };
    if n < 0 {
        tn(&format!("native.time.{unit}_ago"), -n, &[])
    } else {
        tn(&format!("native.time.in_{unit}"), n, &[])
    }
}

/// The preview Discord shows for each style, in the reader's own zone (English month names).
fn preview(style: char, ts: i64, now: i64) -> String {
    let local = Local.timestamp_opt(ts, 0).single().map(|d| d.naive_local()).unwrap_or_default();
    let pattern = match style {
        't' => "%-I:%M %p",
        'T' => "%-I:%M:%S %p",
        'd' => "%m/%d/%Y",
        'D' => "%B %-d, %Y",
        'f' => "%b %-d, %Y, %-I:%M %p",
        'F' => "%A, %B %-d, %Y at %-I:%M %p",
        _ => return relative(ts, now),
    };
    local.format(pattern).to_string()
}

#[derive(Debug, Clone)]
pub struct Times {
    input: String,
    zone: usize,
    style: char,
}

impl Times {
    pub fn new() -> Self {
        let now = Local::now().naive_local();
        Times { input: now.format("%Y-%m-%d %H:%M").to_string(), zone: LOCAL, style: 'f' }
    }

    fn converted(&self) -> Option<i64> {
        parse_input(&self.input).map(|w| instant(ZONES[self.zone].1, w))
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    Input(String),
    Zone(String),
    Style(String),
    CopyNow,
    CopyNormal,
    CopyDiscord,
}

/// What the shell copies, and the toast that says so.
pub fn update(times: &mut Times, msg: Msg) -> Option<(String, String)> {
    match msg {
        Msg::Input(s) => times.input = s,
        Msg::Zone(key) => times.zone = key.parse().unwrap_or(LOCAL).min(ZONES.len() - 1),
        Msg::Style(key) => times.style = key.chars().next().unwrap_or('f'),
        Msg::CopyNow => {
            let (date, clock) = trove_now();
            return Some((format!("{date} {clock}"), t("app.server_time_copied_to_clipboard")));
        }
        Msg::CopyNormal => return times.converted().map(|ts| (utc_text(ts), t("app.timestamp_copied"))),
        Msg::CopyDiscord => return times.converted().map(|ts| (format!("<t:{ts}:{}>", times.style), t("app.discord_timestamp_copied"))),
    }
    None
}

fn zone_row<'a>(name: &str, rule: Rule, now: i64) -> El<'a, Msg> {
    let w = wall(rule, now);
    let trove = rule == Rule::Trove;
    let r = row![
        body(t(name)).width(Length::Fill),
        column![text(w.format("%H:%M:%S").to_string(), FS_BODY, INK, iced::font::Weight::Bold).font(iced::Font::MONOSPACE), label(w.format("%a, %b %-d").to_string())].align_x(Alignment::End),
    ]
    .spacing(S3)
    .align_y(Alignment::Center);
    container(r)
        .padding([S2, S3])
        .width(Length::Fill)
        .style(move |theme| {
            let a = accent(theme);
            container::Style {
                background: Some(Background::Color(if trove { alpha(a, 0.14) } else { PAGE })),
                border: border(if trove { alpha(a, 0.45) } else { HAIRLINE }, RADIUS_CONTROL),
                ..Default::default()
            }
        })
        .into()
}

fn panel<'a>(glyph: Icon, name: String, hint: String, content: El<'a, Msg>) -> El<'a, Msg> {
    card(column![row![icon(glyph, 16.0, MUTED), heading(name)].spacing(S2).align_y(Alignment::Center), label(hint), content].spacing(S3)).width(Length::Fill).into()
}

pub fn view(times: &Times) -> El<'_, Msg> {
    let now = Utc::now().timestamp();
    let (date, clock) = trove_now();
    let hero = row![
        column![micro(t("app.current_trove_time"), MUTED), text(clock, FS_DISPLAY, INK, iced::font::Weight::Bold).font(iced::Font::MONOSPACE), label(date)].spacing(S1).width(Length::Fill),
        icon_button(Icon::Copy, t("app.copy_current_trove_time"), Some(Msg::CopyNow)),
    ]
    .align_y(Alignment::Center);

    let zones = Column::with_children(ZONES.iter().map(|(name, rule)| zone_row(name, *rule, now))).spacing(S1);

    let zone_choices: Vec<Choice> = ZONES.iter().enumerate().map(|(i, (name, _))| Choice::new(i.to_string(), t(name))).collect();
    let converted = times.converted();
    let result = converted.map(|ts| wall(Rule::Trove, ts).format("%b %-d, %Y, %-I:%M %p").to_string()).unwrap_or_else(|| "--".into());
    let styles: Vec<Choice> = FORMATS.iter().map(|(c, id)| Choice::new(c.to_string(), format!("{} ({})", t(id), converted.map(|ts| preview(*c, ts, now)).unwrap_or_default()))).collect();
    let converter = column![
        row![
            field("YYYY-MM-DD HH:MM", &times.input, Some(Msg::Input)).width(Length::Fill),
            choice_select(zone_choices, &times.zone.to_string(), Length::Fixed(240.0), Msg::Zone),
        ]
        .spacing(S2)
        .align_y(Alignment::Center),
        column![label(t("common.trove_time")), text(result, FS_HEADING, INK, iced::font::Weight::Bold)].spacing(S1),
        row![
            choice_select(styles, &times.style.to_string(), Length::Fill, Msg::Style),
            tip(button(Kind::Primary, Some(Icon::Clock), String::new(), converted.map(|_| Msg::CopyNormal)), t("app.copy_normal_timestamp")),
            tip(button(Kind::Primary, Some(Icon::Discord), String::new(), converted.map(|_| Msg::CopyDiscord)), t("app.copy_discord_timestamp")),
        ]
        .spacing(S2)
        .align_y(Alignment::Center),
    ]
    .spacing(S3);

    let panels = row![
        panel(Icon::List, t("app.global_times"), t("app.side_by_side_for_quick_comparison"), zones.into()),
        panel(Icon::RotateLeft, t("app.time_converter"), t("app.convert_to_trove_time_or_copy_a_discord_b5264f"), converter.into()),
    ]
    .spacing(SURFACE_GAP)
    .align_y(Alignment::Start);
    column![label(t("app.reference_clocks_timezone_comparison_and_b425b3")), card(hero), panels].spacing(SURFACE_GAP).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> i64 {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap().and_utc().timestamp()
    }

    #[test]
    fn daylight_saving_rules() {
        let ny = Rule::Us(-5 * HOUR);
        assert_eq!(offset(ny, ts("2026-03-08 06:59")), -5 * HOUR);
        assert_eq!(offset(ny, ts("2026-03-08 07:00")), -4 * HOUR);
        assert_eq!(offset(ny, ts("2026-11-01 05:59")), -4 * HOUR);
        assert_eq!(offset(ny, ts("2026-11-01 06:00")), -5 * HOUR);
        let paris = Rule::Eu(HOUR);
        assert_eq!(offset(paris, ts("2026-03-29 00:59")), HOUR);
        assert_eq!(offset(paris, ts("2026-03-29 01:00")), 2 * HOUR);
        assert_eq!(offset(paris, ts("2026-10-25 01:00")), HOUR);
        assert_eq!(offset(Rule::Sydney, ts("2026-01-15 00:00")), 11 * HOUR);
        assert_eq!(offset(Rule::Sydney, ts("2026-04-04 15:59")), 11 * HOUR);
        assert_eq!(offset(Rule::Sydney, ts("2026-04-04 16:00")), 10 * HOUR);
        assert_eq!(offset(Rule::Sydney, ts("2026-10-03 15:59")), 10 * HOUR);
        assert_eq!(offset(Rule::Sydney, ts("2026-10-03 16:00")), 11 * HOUR);
        assert_eq!(offset(Rule::Trove, 0), -11 * HOUR);
    }

    #[test]
    fn converter_and_copies() {
        crate::i18n::set_language("en_US");
        let w = parse_input("2026-07-01T12:00").unwrap();
        assert_eq!(instant(Rule::Us(-8 * HOUR), w), ts("2026-07-01 19:00"));
        assert_eq!(instant(Rule::Trove, w), ts("2026-07-01 23:00"));
        assert_eq!(instant(Rule::Eu(0), parse_input("2026-01-10 08:30").unwrap()), ts("2026-01-10 08:30"));
        assert_eq!(utc_text(ts("2026-07-01 19:00")), "2026-07-01 19:00:00 UTC");
        let mut times = Times { input: "2026-07-01 12:00".into(), zone: 2, style: 'R' };
        let (copied, _) = update(&mut times, Msg::CopyDiscord).unwrap();
        assert_eq!(copied, format!("<t:{}:R>", ts("2026-07-01 12:00")));
        times.input = "not a date".into();
        assert!(update(&mut times, Msg::CopyNormal).is_none());
        assert_eq!(relative(0, 2 * 3600), "2 hours ago");
        assert_eq!(relative(60, 0), "in 1 minute");
        assert_eq!(relative(3 * 86_400, 0), "in 3 days");
    }
}
