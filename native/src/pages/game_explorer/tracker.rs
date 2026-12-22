//! The Update Tracker tab and its Add Extraction Path dialog.

use iced::font::Weight;
use iced::widget::{column, container, row, Space};
use iced::{Alignment, Color, Element, Length, Theme};

use super::explorer::install_choices;
use super::{since_text, AddForm, Message, Op, State, Tracker};
use crate::i18n::t;
use crate::pages::settings::Choice;
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

fn dir_choices(state: &State) -> (Vec<Choice>, Option<Choice>) {
    let list: Vec<Choice> = if state.dirs.is_empty() {
        vec![Choice { key: String::new(), text: t("file_manager.no_paths_saved_add_one") }]
    } else {
        state
            .dirs
            .iter()
            .map(|d| {
                let mut text = format!("{} ({})", d.name, d.path);
                if !d.last_used.is_empty() {
                    text.push_str(&format!(" - {} {}", t("file_manager.last_used"), since_text(&d.last_used)));
                }
                Choice { key: d.path.clone(), text }
            })
            .collect()
    };
    let current = list.iter().find(|c| c.key == state.dir).cloned().or_else(|| list.first().filter(|c| c.key.is_empty()).cloned());
    (list, current)
}

fn step<'a>(n: u32, title_id: &str, copy_id: &str, active: bool) -> Element<'a, Message> {
    row![
        badge(n.to_string(), if active { PillTone::Accent } else { PillTone::Neutral }),
        column![body(t(title_id)).font(weight(Weight::Semibold)), label(t(copy_id))].spacing(S1),
    ]
    .spacing(S3)
    .align_y(Alignment::Start)
    .into()
}

fn local_time(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_else(|_| iso.to_string())
}

pub fn view(state: &State) -> Element<'_, Message> {
    let busy = state.running();
    let baseline = matches!(state.tracker, Tracker::Baseline { .. });
    let head = row![heading(t("common.update_tracker")).width(Length::Fill), pill(t("file_manager.guided"), PillTone::Accent)].align_y(Alignment::Center);
    let steps = column![
        step(1, "file_manager.pick_trove_path", "file_manager.choose_the_install_you_want_to_monitor_f_eb5c73", !state.install.is_empty()),
        step(2, "file_manager.pick_tracking_folder", "file_manager.store_your_baseline_hashes_and_extracted_ddb930", !state.dir.is_empty()),
        step(3, "file_manager.build_baseline_cache", "file_manager.run_this_once_before_you_try_scanning_fo_eaa986", baseline),
        step(4, "file_manager.scan_extract_updates", "file_manager.after_a_patch_compare_against_the_baseli_8169f6", baseline),
    ]
    .spacing(S3);

    let (installs, install) = install_choices(state);
    let game = column![
        label(t("file_manager.target_trove_installation")),
        row![
            select_width(installs, install, Length::Shrink, Message::PickInstall),
            icon_button(Icon::FolderOpen, t("common.open_selected_game_folder"), (!state.install.is_empty() && !busy).then_some(Message::OpenInstall)),
            label(state.install.clone()),
        ]
        .spacing(CONTROL_GAP)
        .align_y(Alignment::Center),
    ]
    .spacing(S1);

    let (dirs, dir) = dir_choices(state);
    let folder = column![
        label(t("file_manager.tracking_directory_where_to_save_hashes_bb2428")),
        row![
            select(dirs, dir, Message::PickDir),
            icon_button(Icon::FolderOpen, t("file_manager.open_selected_tracking_folder"), (!state.dir.is_empty() && !busy).then_some(Message::OpenDir)),
            button(Kind::Primary, Some(Icon::Plus), t("file_manager.add_path"), (!busy).then_some(Message::AddStart)),
            label(state.dir.clone()),
        ]
        .spacing(CONTROL_GAP)
        .align_y(Alignment::Center),
    ]
    .spacing(S1);

    let advanced_button = button(
        Kind::Secondary,
        Some(if state.advanced { Icon::ChevronDown } else { Icon::ChevronRight }),
        t(if state.advanced { "file_manager.hide_advanced" } else { "file_manager.show_advanced" }),
        (!busy).then_some(Message::Advanced),
    );
    let mut form = column![game, folder, row![advanced_button]].spacing(S4);
    if state.advanced {
        form = form.push(row![checkbox(t("file_manager.run_catalog_mode"), state.catalog, Message::Catalog), tip(icon(Icon::Info, 16.0, MUTED), t("file_manager.catalogs_generate_image_previews_of_blue_e06fa5"))].spacing(S2).align_y(Alignment::Center));
    }

    let next = if state.install.is_empty() {
        "file_manager.next_step_pick_trove_path"
    } else if state.dir.is_empty() {
        "file_manager.next_step_pick_tracking_folder"
    } else if !baseline {
        "file_manager.next_step_build_baseline_cache"
    } else {
        "file_manager.next_step_scan_extract_updates"
    };
    let (headline, sub, color): (String, String, fn(&Theme) -> Color) = match &state.tracker {
        Tracker::Empty => (t("file_manager.select_or_add_a_tracking_directory_to_co_f836db"), String::new(), |_| INK),
        Tracker::Checking => (t("file_manager.checking_directory"), String::new(), |_| WARNING),
        Tracker::NoBaseline(problem) => {
            let mut sub = t("file_manager.build_the_initial_cache_once_for_this_fo_e7f9e9");
            if let Some(p) = problem {
                sub = format!("{sub}\n{p}");
            }
            (t("file_manager.no_baseline_found_yet"), sub, |_| WARNING)
        }
        Tracker::Baseline { last_scan, game_path } => (
            t("file_manager.baseline_ready"),
            format!("{} {}\n{} {}\n{}", t("file_manager.last_scanned"), local_time(last_scan), t("file_manager.tracking_game"), game_path, t("file_manager.you_can_now_compare_future_patches_again_e54fe0")),
            |_| SUCCESS,
        ),
    };
    let mut status = column![
        icon(Icon::Info, 24.0, MUTED),
        micro(t(next), MUTED),
        text(headline, FS_HEADING, INK, Weight::Bold).style(move |theme: &Theme| iced::widget::text::Style { color: Some(color(theme)) }),
    ]
    .spacing(S2)
    .align_x(Alignment::Center);
    if !sub.is_empty() {
        status = status.push(label(sub).align_x(Alignment::Center));
    }
    if state.tracker != Tracker::Empty {
        let build_text = if state.building {
            t("file_manager.building_baseline_cache")
        } else if baseline {
            t("file_manager.force_rebuild_cache")
        } else {
            t("file_manager.build_baseline_cache")
        };
        let build_kind = if baseline { Kind::Secondary } else { Kind::Primary };
        let mut actions = row![button(build_kind, Some(if baseline { Icon::RotateLeft } else { Icon::Cubes }), build_text, (!busy).then_some(Message::Build))].spacing(CONTROL_GAP);
        if baseline {
            let scan_text = t(if state.scanning { "file_manager.scanning_for_updates" } else { "file_manager.scan_extract_updates" });
            actions = actions.push(button(Kind::Primary, Some(Icon::Satellite), scan_text, (!busy).then_some(Message::Scan)));
        }
        if state.building || state.scanning {
            let op = if state.scanning { Op::ScanUpdates } else { Op::BuildBaseline };
            actions = actions.push(button(Kind::Danger, None, t("file_manager.cancel_current_operation"), Some(Message::Cancel(op))));
        }
        status = status.push(Space::new().height(S2)).push(actions);
    }
    let status_box = container(status).padding(S5).width(Length::Fill).center_x(Length::Fill).style(|_| container::Style {
        background: Some(iced::Background::Color(PAGE)),
        border: border(HAIRLINE, RADIUS_SURFACE),
        ..Default::default()
    });

    let panel = column![head, label(t("file_manager.track_game_updates_generate_patch_baseli_e69db7")), steps, divider(), form, status_box].spacing(S4);
    scroll(card(panel).padding(S5)).into()
}

pub fn add_dialog<'a>(state: &'a State, form: &'a AddForm) -> Element<'a, Message> {
    let busy = state.running();
    let path_text = if form.path.is_empty() { t("file_manager.select_a_folder") } else { form.path.clone() };
    let content = column![
        label(t("file_manager.name")),
        field(&t("file_manager.e_g_trove_pts_live_build"), &form.name, Some(Message::AddName)).on_submit(Message::AddSave).width(Length::Fill),
        label(t("file_manager.directory")),
        row![
            muted(path_text).width(Length::Fill),
            button(Kind::Secondary, Some(Icon::FolderOpen), t("common.browse"), (!form.browsing && !busy).then_some(Message::AddBrowse)),
        ]
        .spacing(CONTROL_GAP)
        .align_y(Alignment::Center),
    ]
    .spacing(S2);
    let ready = !form.name.trim().is_empty() && !form.path.trim().is_empty() && !busy;
    let save = button(Kind::Primary, None, t("file_manager.save_path"), ready.then_some(Message::AddSave));
    dialog(t("file_manager.add_extraction_path"), Some(Icon::FolderOpen), content, vec![save], Message::AddClose, 450.0)
}
