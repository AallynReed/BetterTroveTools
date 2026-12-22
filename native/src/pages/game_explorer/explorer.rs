//! The File Explorer tab: install controls, search, the virtual tree and the extraction bar.

use iced::font::Weight;
use iced::widget::{column, container, row};
use iced::{Alignment, Background, Element, Length};

use super::tree::{size_text, Check, Row, Tree};
use super::{time_text, Message, Op, State, HINT_KEY, LIST_ID, ROW_H, SEARCH_ID};
use crate::i18n::{t, tf};
use crate::pages::settings::Choice;
use crate::pages::Shared;
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

pub fn install_choices(state: &State) -> (Vec<Choice>, Option<Choice>) {
    let list: Vec<Choice> = match &state.installs {
        Some(list) if !list.is_empty() => list.iter().map(|g| Choice { key: g.path.clone(), text: tf("common.name_path", &[("name", &t(&g.name)), ("path", &g.path)]) }).collect(),
        _ => vec![Choice { key: String::new(), text: t("common.searching") }],
    };
    let current = list.iter().find(|c| c.key == state.install).cloned().or_else(|| list.first().filter(|c| c.key.is_empty()).cloned());
    (list, current)
}

fn search_count(state: &State) -> String {
    let chars = state.query.trim().chars().count();
    if state.search_pending {
        t("file_manager.searching_files")
    } else if let Some(f) = &state.filter {
        format!("{} {} {}", t("file_manager.found"), f.matches.len(), t("file_manager.matches"))
    } else if chars > 0 && chars < super::tree::MIN_SEARCH {
        t("file_manager.minimum_4_characters_required")
    } else {
        String::new()
    }
}

pub fn view<'a>(state: &'a State, shared: &'a Shared) -> Element<'a, Message> {
    let busy = state.running();
    let loaded = state.tree.is_some();
    let (installs, current) = install_choices(state);
    let controls = row![
        select_width(installs, current, Length::Shrink, Message::PickInstall),
        icon_button(Icon::FolderOpen, t("common.open_selected_game_folder"), (!state.install.is_empty() && !busy).then_some(Message::OpenInstall)),
        icon_button(Icon::RotateLeft, t("common.refresh_detected_games"), (!busy).then_some(Message::Refresh)),
        button(Kind::Primary, Some(Icon::Cubes), t("file_manager.load_archives"), (!busy && !state.install.is_empty()).then_some(Message::Load)),
        tip(button(Kind::Secondary, Some(Icon::ChevronRight), t("file_manager.collapse"), (!busy && loaded).then_some(Message::Collapse)), t("file_manager.collapse_all_folders")),
        button(Kind::Secondary, Some(Icon::CircleCheck), t("file_manager.select_all"), (!busy && loaded).then_some(Message::SelectAll)),
        tip(
            button(Kind::Secondary, Some(Icon::Check), t("file_manager.select_visible"), (!busy && loaded && state.searching()).then_some(Message::SelectVisible)),
            t(if state.searching() { "file_manager.select_only_the_currently_filtered_files" } else { "file_manager.select_visible_requires_an_active_search_af07fc" }),
        ),
    ]
    .spacing(CONTROL_GAP)
    .align_y(Alignment::Center)
    .wrap();

    let has_matches = !state.matches().is_empty();
    let mut search = row![field(&t("file_manager.search_files_e_g_swf_dragon_ui"), &state.query, Some(Message::Query)).id(SEARCH_ID).on_submit(Message::NextMatch).width(Length::Fill)]
        .spacing(S2)
        .align_y(Alignment::Center);
    if !state.query.is_empty() {
        search = search.push(icon_button(Icon::Close, t("common.clear"), Some(Message::Query(String::new()))));
    }
    search = search
        .push(button(Kind::Ghost, None, t("common.previous"), has_matches.then_some(Message::PrevMatch)))
        .push(button(Kind::Ghost, None, t("common.next"), has_matches.then_some(Message::NextMatch)))
        .push(text(search_count(state), FS_LABEL, MUTED, Weight::Bold).style(|theme: &iced::Theme| iced::widget::text::Style { color: Some(accent(theme)) }));

    let mut col = column![controls, search, row![label(t("file_manager.search_starts_after_4_characters_and_aut_92af6e")).width(Length::Fill), label(t("file_manager.tip_use_select_visible_after_filtering_t_28ece0"))].spacing(S3)].spacing(S3).height(Length::Fill);
    if shared.settings.pref(HINT_KEY).and_then(|v| v.as_str()) != Some("dismissed") {
        col = col.push(
            row![label(t("file_manager.shortcuts_ctrl_cmd_f_focus_search_arrow_887ea8")).width(Length::Fill), icon_button(Icon::Close, t("common.hide_this_tip"), Some(Message::DismissHint))]
                .spacing(S2)
                .align_y(Alignment::Center),
        );
    }
    col = col.push(card(tree_area(state)).padding(S2).height(Length::Fill));
    col.into()
}

fn tree_area(state: &State) -> Element<'_, Message> {
    let Some(tree) = &state.tree else {
        let text = state.placeholder.clone().unwrap_or_else(|| t("file_manager.select_a_game_installation_to_view_files"));
        if state.loading {
            let cancel = button(Kind::Danger, None, t("file_manager.cancel_current_operation"), Some(Message::Cancel(Op::LoadTree)));
            return container(column![loading_state(text), cancel].spacing(S3).align_x(Alignment::Center)).center(Length::Fill).into();
        }
        return container(empty_state(Icon::FolderTree, text, String::new(), None)).center(Length::Fill).into();
    };
    if state.rows.is_empty() {
        return container(muted(search_count(state))).center(Length::Fill).into();
    }
    let active = state.active.and_then(|a| state.matches().get(a).copied());
    virtual_list_id(LIST_ID, state.rows.len(), ROW_H, state.offset, move |i| row_view(state, tree, state.rows[i], active), |s| Message::Scrolled(s.y, s.height))
}

fn row_view<'a>(state: &'a State, tree: &'a Tree, row: Row, active: Option<u32>) -> Element<'a, Message> {
    let depth = row.depth(tree);
    let (check, name, glyph, expandable, expanded, meta, on_select) = match row {
        Row::Folder(id) => {
            let f = &tree.folders[id as usize];
            let meta = format!("({} {}, {} {})", f.dirs_total, t("file_manager.dirs"), f.all.len(), t("file_manager.files_a1f13b"));
            (state.selection.check(f.all.clone()), f.name.to_string(), Some(Icon::FolderOpen), true, state.open.folders[id as usize], meta, Message::Toggle(row))
        }
        Row::Group(id) => {
            let f = &tree.folders[id as usize];
            let name = format!("{} ({})", t("file_manager.files"), f.files.len());
            (state.selection.check(f.files.clone()), name, Some(Icon::List), true, state.open.groups[id as usize], String::new(), Message::Toggle(row))
        }
        Row::File(i) => {
            let f = &tree.files[i as usize];
            let on = state.selection.bits.get(i);
            let meta = format!("archive{}.tfa | {}", f.archive, size_text(f.size));
            (if on { Check::On } else { Check::Off }, f.name.to_string(), None, false, false, meta, Message::Check(row))
        }
    };
    let line = container(tree_row_with(Some((check, Some(Message::Check(row)))), Some(meta), depth, name, glyph, expandable, expanded, false, Some(Message::Toggle(row)), on_select))
        .padding(iced::Padding { top: 0.0, right: S4, bottom: 0.0, left: S2 });
    let is_active = active.is_some_and(|a| row == Row::File(a));
    let framed = container(line).height(Length::Fill).align_y(Alignment::Center).style(move |theme| {
        if is_active {
            container::Style { background: Some(Background::Color(alpha(accent(theme), 0.10))), border: border(alpha(accent(theme), 0.6), RADIUS_CONTROL), ..Default::default() }
        } else {
            container::Style::default()
        }
    });
    context_area(framed, Message::RowMenu(row))
}

/// The bar under both tabs: the selection and Extract, or the running operation's progress.
pub fn bar(state: &State) -> Element<'_, Message> {
    let busy = state.running();
    if !state.bar.active {
        let count = state.selection.count;
        let mb = format!("{} ({:.2} MB)", t("file_manager.files_selected"), state.selection.bytes as f64 / 1_048_576.0);
        let content = row![
            text(count.to_string(), FS_BODY, INK, Weight::Bold).style(|theme: &iced::Theme| iced::widget::text::Style { color: Some(accent(theme)) }),
            muted(mb).width(Length::Fill),
            button(Kind::Primary, Some(Icon::External), t("file_manager.extract_selected"), (!busy).then_some(Message::Extract)),
            button(Kind::Secondary, Some(Icon::Close), t("file_manager.clear_selection"), (!busy && count > 0).then_some(Message::ClearSelection)),
        ]
        .spacing(CONTROL_GAP)
        .align_y(Alignment::Center);
        return card(content).into();
    }
    let b = &state.bar;
    let percent = b.percent();
    let mut details = row![].spacing(S4);
    let status = if b.complete { t("file_manager.complete") } else if b.progress.status.is_empty() { String::new() } else { t(&b.progress.status) };
    if !status.is_empty() {
        details = details.push(label(format!("{} {status}", t("file_manager.status"))));
    }
    if let Some(s) = b.progress.elapsed {
        details = details.push(label(format!("{} {}", t("file_manager.elapsed"), time_text(s))));
    }
    if let Some(s) = b.progress.eta {
        details = details.push(label(format!("{} {}", t("file_manager.eta"), time_text(s))));
    }
    if !b.progress.filename.is_empty() {
        details = details.push(label(format!("{} {}", t("file_manager.current"), b.progress.filename)));
    }
    let mut top = row![progress(percent as f32 / 100.0), text(format!("{percent}%"), FS_LABEL, INK, Weight::Bold)].spacing(S3).align_y(Alignment::Center);
    if state.extracting && !b.complete {
        top = top.push(button(Kind::Danger, None, t("file_manager.cancel_current_operation"), Some(Message::Cancel(Op::MassExtract))));
    }
    card(column![top, details].spacing(S2)).into()
}
