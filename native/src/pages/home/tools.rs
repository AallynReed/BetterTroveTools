//! The Quick Tools catalog, as `QUICK_TOOLS_CATALOG` in home.js. Tabs are the web's tab ids.

use super::super::Page;
use crate::ui::icons::Icon;

#[derive(Debug, PartialEq)]
pub struct Tool {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: Icon,
    pub target: &'static str,
    pub page: Page,
    pub tab: Option<&'static str>,
    pub beta: bool,
}

const fn tool(id: &'static str, label: &'static str, icon: Icon, target: &'static str, page: Page, tab: Option<&'static str>, beta: bool) -> Tool {
    Tool { id, label, icon, target, page, tab, beta }
}

pub const CATALOG: [Tool; 19] = [
    tool("gems_and_builds:gem-builds", "Gem Builds", Icon::Gem, "gems_and_builds", Page::GemsAndBuilds, Some("gem-builds"), false),
    tool("gems_and_builds:star-chart", "Star Chart", Icon::Star, "gems_and_builds", Page::GemsAndBuilds, Some("star-chart"), false),
    tool("gems_and_builds:gem-evaluator", "Gem Evaluator", Icon::Search, "gems_and_builds", Page::GemsAndBuilds, Some("gem-evaluator"), false),
    tool("gems_and_builds:gem-simulator", "Gem Simulator", Icon::Gem, "gems_and_builds", Page::GemsAndBuilds, Some("gem-simulator"), false),
    tool("mod_manager:mod_manager", "My Mods", Icon::Cubes, "mod_manager", Page::ModManager, Some("mod_manager"), false),
    tool("mod_manager:trovesaurus", "Trovesaurus", Icon::FolderOpen, "mod_manager", Page::ModManager, Some("trovesaurus"), false),
    tool("game_explorer:file_explorer", "File Explorer", Icon::FolderTree, "game_explorer", Page::GameExplorer, Some("tab-explorer"), false),
    tool("game_explorer:update_tracker", "Update Tracker", Icon::Satellite, "game_explorer", Page::GameExplorer, Some("tab-tracker"), false),
    tool("modder_tools:build", "Build TMod", Icon::Hammer, "modder_tools", Page::ModderTools, Some("build"), false),
    tool("modder_tools:extract", "Extract TMod", Icon::BoxOpen, "modder_tools", Page::ModderTools, Some("extract"), false),
    tool("calculators", "Calculators", Icon::Calculator, "calculators", Page::Calculators, None, false),
    tool("codexes:allies", "Ally Codex", Icon::Paw, "codexes", Page::Codexes, Some("allies"), true),
    tool("codexes:mounts", "Mount Codex", Icon::Horse, "codexes", Page::Codexes, Some("mounts"), true),
    tool("codexes:dragons", "Dragon Codex", Icon::Dragon, "codexes", Page::Codexes, Some("dragons"), true),
    tool("codexes:mementos", "Memento Codex", Icon::Scroll, "codexes", Page::Codexes, Some("mementos"), true),
    tool("codexes:recipes", "Recipe Codex", Icon::Book, "codexes", Page::Codexes, Some("recipes"), true),
    tool("codexes:items", "Item Codex", Icon::Box, "codexes", Page::Codexes, Some("items"), true),
    tool("codexes:fish", "Fish Codex", Icon::Fish, "codexes", Page::Codexes, Some("fish"), true),
    tool("codexes:badges", "Badge Codex", Icon::Shield, "codexes", Page::Codexes, Some("badges"), true),
];

#[cfg(test)]
mod tests {
    /// Every quick tool's page understands the web tab id it passes.
    #[test]
    fn every_tool_tab_opens() {
        for tool in &super::CATALOG {
            if let Some(tab) = tool.tab {
                assert!(crate::pages::States::accepts_tab(tool.page, tab), "{:?} does not open {tab}", tool.page);
            }
        }
    }
}
