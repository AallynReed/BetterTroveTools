//! The Ctrl+K command palette, as `commands` and `renderCmdResults` in web/js/main.js:
//! fuzzy jump to any tool, `@` searches Trovesaurus, `#` searches the codexes.

use iced::widget::{button as ibutton, column, container, row, text_input, Column};
use iced::{Alignment, Background, Color, Element, Length, Shadow, Task};

use crate::i18n::{t, tf};
use crate::pages::Page;
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

pub const VISITS_KEY: &str = "home_nav_visits";
const INPUT: &str = "command-palette-input";
const DOCS_URL: &str = "https://trove.aallyn.net/documentation";

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Page(Page, Option<String>),
    Url(&'static str),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub title: String,
    pub key: &'static str,
    pub icon: Icon,
    pub target: Target,
    beta: bool,
}

struct Command {
    title: &'static str,
    key: &'static str,
    icon: Icon,
    page: Option<Page>,
    tab: Option<&'static str>,
    beta: bool,
}

const fn cmd(title: &'static str, key: &'static str, icon: Icon, page: Option<Page>, tab: Option<&'static str>, beta: bool) -> Command {
    Command { title, key, icon, page, tab, beta }
}

const COMMANDS: [Command; 27] = [
    cmd("Home", "home", Icon::House, Some(Page::Home), None, false),
    cmd("My Mods", "mod_manager", Icon::Cubes, Some(Page::ModManager), Some("mod_manager"), false),
    cmd("Trovesaurus", "mod_manager", Icon::FolderOpen, Some(Page::ModManager), Some("trovesaurus"), false),
    cmd("File Explorer", "game_explorer", Icon::FolderTree, Some(Page::GameExplorer), Some("tab-explorer"), false),
    cmd("Update Tracker", "game_explorer", Icon::Satellite, Some(Page::GameExplorer), Some("tab-tracker"), false),
    cmd("Build TMod", "modder_tools", Icon::Hammer, Some(Page::ModderTools), Some("build"), false),
    cmd("Extract TMod", "modder_tools", Icon::BoxOpen, Some(Page::ModderTools), Some("extract"), false),
    cmd("Edit TMod", "modder_tools", Icon::Pen, Some(Page::ModderTools), Some("edit_tmod"), false),
    cmd("Steam Workshop", "modder_tools", Icon::Steam, Some(Page::ModderTools), Some("steam"), false),
    cmd("Blueprint Editor", "modder_tools", Icon::Code, Some(Page::ModderTools), Some("qb_editor"), false),
    cmd("Modding Software", "modder_tools", Icon::Toolbox, Some(Page::ModderTools), Some("software"), false),
    cmd("Gem Builds", "gems_and_builds", Icon::Gem, Some(Page::GemsAndBuilds), Some("gem-builds"), false),
    cmd("Star Chart", "gems_and_builds", Icon::Star, Some(Page::GemsAndBuilds), Some("star-chart"), false),
    cmd("Gem Evaluator", "gems_and_builds", Icon::Search, Some(Page::GemsAndBuilds), Some("gem-evaluator"), false),
    cmd("Gem Simulator", "gems_and_builds", Icon::Gem, Some(Page::GemsAndBuilds), Some("gem-simulator"), false),
    cmd("Calculators", "calculators", Icon::Calculator, Some(Page::Calculators), None, false),
    cmd("Ally Codex", "codexes", Icon::Paw, Some(Page::Codexes), Some("allies"), true),
    cmd("Mount Codex", "codexes", Icon::Horse, Some(Page::Codexes), Some("mounts"), true),
    cmd("Dragon Codex", "codexes", Icon::Dragon, Some(Page::Codexes), Some("dragons"), true),
    cmd("Memento Codex", "codexes", Icon::Scroll, Some(Page::Codexes), Some("mementos"), true),
    cmd("Recipe Codex", "codexes", Icon::Book, Some(Page::Codexes), Some("recipes"), true),
    cmd("Item Codex", "codexes", Icon::Box, Some(Page::Codexes), Some("items"), true),
    cmd("Fish Codex", "codexes", Icon::Fish, Some(Page::Codexes), Some("fish"), true),
    cmd("Badge Codex", "codexes", Icon::Shield, Some(Page::Codexes), Some("badges"), true),
    cmd("Settings", "settings", Icon::Gear, Some(Page::Settings), None, false),
    cmd("About", "about", Icon::Info, Some(Page::About), None, false),
    cmd("Documentation", "documentation", Icon::Book, None, None, false),
];

/// The codexes `#` searches, as `codexSearchTargets`.
const CODEX_SEARCH: [(&str, &str, Icon); 8] = [
    ("allies", "Allies", Icon::Paw),
    ("mounts", "Mounts", Icon::Horse),
    ("dragons", "Dragons", Icon::Dragon),
    ("mementos", "Mementos", Icon::Scroll),
    ("recipes", "Recipes", Icon::Book),
    ("items", "Items", Icon::Box),
    ("fish", "Fish", Icon::Fish),
    ("badges", "Badges", Icon::Shield),
];

/// `window.fuzzyMatchScore`: a substring scores 100 plus its length, else in-order characters
/// score more in streaks; 0 is no match.
pub fn fuzzy_score(haystack: &str, needle: &str) -> i64 {
    let h: Vec<char> = haystack.to_lowercase().chars().collect();
    let n = needle.trim().to_lowercase();
    if n.is_empty() {
        return 1;
    }
    if haystack.to_lowercase().contains(&n) {
        return 100 + n.chars().count() as i64;
    }
    let (mut hi, mut score, mut streak) = (0, 0, 0);
    for ch in n.chars() {
        let mut found = false;
        while hi < h.len() {
            if h[hi] == ch {
                found = true;
                streak += 1;
                score += 1 + streak;
                hi += 1;
                break;
            }
            streak = 0;
            hi += 1;
        }
        if !found {
            return 0;
        }
    }
    score
}

fn page_tab(tab: &str, query: &str) -> Option<String> {
    Some(format!("{tab}?q={}", url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>()))
}

fn trovesaurus_search(q: &str) -> Pick {
    Pick { title: tf("native.palette.search_trovesaurus", &[("query", q)]), key: "mod_manager", icon: Icon::FolderOpen, target: Target::Page(Page::ModManager, page_tab("trovesaurus", q)), beta: false }
}

fn codex_searches(q: &str, hide_beta: bool) -> Vec<Pick> {
    if hide_beta {
        return Vec::new();
    }
    CODEX_SEARCH
        .iter()
        .map(|(tab, name, icon)| Pick { title: tf("native.palette.search_codex", &[("codex", &t(name)), ("query", q)]), key: "codexes", icon: *icon, target: Target::Page(Page::Codexes, page_tab(tab, q)), beta: true })
        .collect()
}

/// The rows for `query`, best first.
pub fn results(query: &str, hide_beta: bool) -> Vec<Pick> {
    let query = query.trim();
    if let Some(sq) = query.strip_prefix('@') {
        let sq = sq.trim();
        return if sq.is_empty() { Vec::new() } else { vec![trovesaurus_search(sq)] };
    }
    if let Some(sq) = query.strip_prefix('#') {
        let sq = sq.trim();
        return if sq.is_empty() { Vec::new() } else { codex_searches(sq, hide_beta) };
    }
    let sq = query.strip_prefix('>').map(str::trim).unwrap_or(query);
    let mut scored: Vec<(i64, Pick)> = COMMANDS
        .iter()
        .filter(|c| !(c.beta && hide_beta))
        .map(|c| {
            let title = t(c.title);
            let score = fuzzy_score(&title, sq).max(fuzzy_score(c.key, sq));
            let target = match c.page {
                Some(p) => Target::Page(p, c.tab.map(str::to_string)),
                None => Target::Url(DOCS_URL),
            };
            (score, Pick { title, key: c.key, icon: c.icon, target, beta: c.beta })
        })
        .filter(|(s, _)| sq.is_empty() || *s > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    let mut picks: Vec<Pick> = scored.into_iter().map(|(_, p)| p).collect();
    if sq.chars().count() >= 3 && picks.is_empty() {
        picks.push(trovesaurus_search(sq));
        picks.extend(codex_searches(sq, hide_beta));
    }
    picks
}

#[derive(Debug, Default)]
pub struct Palette {
    query: String,
    active: usize,
}

pub fn focus<T: Send + 'static>() -> Task<T> {
    iced::widget::operation::focus(iced::widget::Id::new(INPUT))
}

impl Palette {
    pub fn set_query(&mut self, q: String) {
        self.query = q;
        self.active = 0;
    }

    pub fn results(&self, hide_beta: bool) -> Vec<Pick> {
        results(&self.query, hide_beta)
    }

    /// Moves the highlight; past the last row it wraps to the first, as the web does.
    pub fn step<T>(&mut self, by: i32, hide_beta: bool) -> Task<T> {
        self.active = if by < 0 { self.active.saturating_sub(1) } else { self.active + 1 };
        self.active = self.active(self.results(hide_beta).len());
        Task::none()
    }

    fn active(&self, count: usize) -> usize {
        if self.active >= count {
            0
        } else {
            self.active
        }
    }

    pub fn view<'a, M: Clone + 'a>(&'a self, hide_beta: bool, on_input: impl Fn(String) -> M + 'a, on_open: impl Fn(usize) -> M + 'a) -> Element<'a, M> {
        let picks = self.results(hide_beta);
        let active = self.active(picks.len());
        let input = text_input(&t("app.search_commands_or_jump_to_a_tool"), &self.query)
            .id(iced::widget::Id::new(INPUT))
            .on_input(on_input)
            .on_submit_maybe((!picks.is_empty()).then(|| on_open(active)))
            .font(font())
            .size(FS_HEADING)
            .padding([12, 10])
            .style(|theme, _| text_input::Style {
                background: Background::Color(Color::TRANSPARENT),
                border: border(Color::TRANSPARENT, 0.0),
                icon: MUTED,
                placeholder: PLACEHOLDER,
                value: INK,
                selection: alpha(accent(theme), 0.35),
            });
        let kbd = container(micro("Esc".into(), MUTED)).padding([3, 8]).style(|_| container::Style { border: border(HAIRLINE, 6.0), ..Default::default() });
        let head = row![icon(Icon::Search, 18.0, MUTED), input, kbd].spacing(S2).align_y(Alignment::Center).padding([0.0, S3]);
        let list: Element<'a, M> = if picks.is_empty() {
            container(muted(t("app.no_results_found"))).padding(S5).center_x(Length::Fill).into()
        } else {
            let rows = picks.into_iter().enumerate().map(|(i, p)| {
                let on = i == active;
                let mut line = row![icon(p.icon, 18.0, MUTED), body(p.title).width(Length::Fill)].spacing(S3).align_y(Alignment::Center);
                if p.beta {
                    line = line.push(beta_pill());
                }
                ibutton(line)
                    .width(Length::Fill)
                    .padding([10, 12])
                    .on_press(on_open(i))
                    .style(move |theme, status| {
                        let hot = on || matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
                        ibutton::Style { background: hot.then(|| Background::Color(alpha(accent(theme), 0.16))), text_color: INK, border: border(Color::TRANSPARENT, RADIUS_CONTROL), shadow: Shadow::default(), snap: true }
                    })
                    .into()
            });
            scroll(Column::with_children(rows).spacing(2).padding(S1)).height(Length::Shrink).into()
        };
        let card = column![head, divider(), container(list).max_height(420)];
        container(card)
            .width(Length::Fixed(600.0))
            .style(|_| container::Style { background: Some(Background::Color(PANEL)), border: border(HAIRLINE, RADIUS_SURFACE), shadow: MODAL, text_color: Some(INK), ..Default::default() })
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every page a command opens understands the web tab id it passes.
    #[test]
    fn every_command_tab_opens() {
        let mut targets: Vec<(Page, String)> = COMMANDS.iter().filter_map(|c| Some((c.page?, c.tab?.to_string()))).collect();
        for p in results("lantern", false).into_iter().chain(results("#lantern", false)).chain(results("@lantern", false)) {
            if let Target::Page(page, Some(tab)) = p.target {
                targets.push((page, tab));
            }
        }
        assert!(targets.iter().any(|(_, t)| t.contains("?q=")));
        targets.extend(["pr-tab", "mastery-tab", "mf-tab", "light-tab"].map(|t| (Page::Calculators, t.to_string())));
        for (page, tab) in targets {
            assert!(crate::pages::States::accepts_tab(page, &tab), "{page:?} does not open {tab}");
        }
    }

    #[test]
    fn fuzzy_matches_the_web() {
        assert_eq!(fuzzy_score("Star Chart", "star"), 104);
        assert_eq!(fuzzy_score("Star Chart", ""), 1);
        assert_eq!(fuzzy_score("Gem Builds", "gb"), 4);
        assert_eq!(fuzzy_score("Gem Builds", "zz"), 0);
    }

    #[test]
    fn prefixes_search() {
        let at = results("@lantern", false);
        assert_eq!(at.len(), 1);
        assert_eq!(at[0].target, Target::Page(Page::ModManager, Some("trovesaurus?q=lantern".into())));
        assert_eq!(results("#owl", false).len(), 8);
        assert!(results("#owl", true).is_empty());
        assert_eq!(results("", true).iter().filter(|p| p.beta).count(), 0);
    }
}
