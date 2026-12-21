//! Extract TMod, as web/views/modder_tools/extract.html and web/js/modder_tools/extract.js.

use iced::widget::{column, row};
use iced::{Alignment, Task};

use super::api::{self, Op, R};
use super::widgets::*;
use super::Message as Page;
use crate::i18n::{t, tf};
use crate::pages::Cx;
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

#[derive(Debug, Default)]
pub struct State {
    source: String,
    dest: String,
    validate: bool,
    extracting: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    BrowseSource,
    Source(R<Option<String>>),
    BrowseDest,
    Dest(R<Option<String>>),
    Extract,
    Extracted(Op<u64>),
    Cancel,
    Ignore,
}

fn wrap(m: Message) -> Page {
    Page::Extract(m)
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Page> {
    match message {
        Message::BrowseSource => return api::ask_tmod_file().map(|r| wrap(Message::Source(r))),
        Message::Source(Ok(Some(p))) => state.source = p,
        Message::BrowseDest => return api::ask_extract_destination().map(|r| wrap(Message::Dest(r))),
        Message::Dest(Ok(Some(p))) => state.dest = p,
        Message::Source(Ok(None)) | Message::Dest(Ok(None)) | Message::Ignore => {}
        Message::Source(Err(e)) | Message::Dest(Err(e)) => cx.toast_problem(e),
        Message::Extract => {
            state.validate = true;
            if state.source.is_empty() {
                cx.toast_problem(t("modder_tools.please_select_a_source_tmod_file"));
                return Task::none();
            }
            if state.dest.is_empty() {
                cx.toast_problem(t("modder_tools.please_select_a_destination_folder"));
                return Task::none();
            }
            state.extracting = true;
            return api::extract_tmod(state.source.clone(), state.dest.clone()).map(|r| wrap(Message::Extracted(r)));
        }
        Message::Extracted(op) => {
            state.extracting = false;
            match op {
                Op::Cancelled => cx.toast(t("common.extraction_cancelled")),
                Op::Done(count) => cx.toast(tf("modder_tools.successfully_extracted_count_files_to_pa_a5ca3e", &[("count", &count.to_string()), ("path", &state.dest)])),
                Op::Failed(e) => cx.toast_problem(tf("modder_tools.failed_to_extract_tmod_error", &[("error", &e)])),
                Op::FileExists => cx.toast_problem(t("modder_tools.an_unexpected_error_occurred_during_extr_0d9416")),
            }
        }
        Message::Cancel => return api::cancel("extract_tmod").map(|_| wrap(Message::Ignore)),
    }
    Task::none()
}

pub fn view(state: &State) -> El<'_, Page> {
    let source = row![
        readout(&t("modder_tools.select_a_tmod_file"), &state.source, state.validate && state.source.is_empty()),
        button(Kind::Primary, Some(Icon::FolderOpen), t("common.browse"), Some(wrap(Message::BrowseSource)))
    ]
    .spacing(S2)
    .align_y(Alignment::Center);
    let dest = row![
        readout(&t("modder_tools.select_where_to_extract_the_files"), &state.dest, state.validate && state.dest.is_empty()),
        button(Kind::Primary, Some(Icon::FolderOpen), t("common.browse"), Some(wrap(Message::BrowseDest)))
    ]
    .spacing(S2)
    .align_y(Alignment::Center);
    let run: El<'_, Page> = if state.extracting {
        row![button(Kind::Primary, Some(Icon::RotateLeft), t("modder_tools.extracting"), None), button(Kind::Ghost, Some(Icon::Close), t("common.cancel"), Some(wrap(Message::Cancel)))].spacing(S2).into()
    } else {
        button(Kind::Primary, Some(Icon::FolderOpen), t("modder_tools.extract_tmod"), Some(wrap(Message::Extract)))
    };
    card(
        column![
            heading(t("modder_tools.extract_an_existing_tmod")),
            label(t("modder_tools.select_a_tmod_archive_to_unpack_its_cont_0c6253")),
            labeled(t("modder_tools.source_tmod_file"), source),
            labeled(t("modder_tools.destination_folder"), dest),
            run,
        ]
        .spacing(S4)
        .max_width(760),
    )
    .into()
}
