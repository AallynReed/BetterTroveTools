//! Modding software links, as web/views/modder_tools/software.html.

use std::sync::OnceLock;

use iced::widget::{button as ibutton, column, row};
use iced::{Alignment, Background, Length, Shadow};
use serde::Deserialize;

use super::Message as Page;
use crate::i18n::t;
use crate::ui::icons::Icon;
use crate::ui::images::{self, Src};
use crate::ui::theme::*;
use crate::ui::widgets::*;

#[derive(Debug, Deserialize)]
struct Category {
    software: Vec<Software>,
}

#[derive(Debug, Deserialize)]
struct Software {
    name: String,
    free: bool,
    #[serde(default)]
    author: bool,
    url: String,
    description: String,
    #[serde(default)]
    icon: String,
}

fn catalog() -> &'static Result<Vec<(String, Category)>, String> {
    static CATALOG: OnceLock<Result<Vec<(String, Category)>, String>> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(include_str!("../../../../web/assets/data/modding_software.json")).map_err(|e| e.to_string())?;
        map.into_iter().map(|(k, v)| serde_json::from_value(v).map(|c| (k, c)).map_err(|e| e.to_string())).collect()
    })
}

fn category_icon(key: &str) -> Icon {
    match key {
        "blueprints" => Icon::Cubes,
        "vfx" => Icon::Burst,
        "ui" => Icon::List,
        "sound" => Icon::Bell,
        "textures" => Icon::Image,
        _ => Icon::Toolbox,
    }
}

fn category_name(key: &str) -> String {
    match key {
        "vfx" | "ui" => t(key).to_uppercase(),
        _ => capitalize(&t(key)),
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn badge_for(sw: &'static Software, glyph: Icon) -> El<'static, Page> {
    let picture: El<'static, Page> = if sw.icon.is_empty() { icon(glyph, 16.0, MUTED) } else { images::image(&Src::Bundled(sw.icon.clone()), 20.0, 20.0) };
    let mut content = row![picture, body(sw.name.clone())].spacing(S2).align_y(Alignment::Center);
    if sw.author {
        content = content.push(icon(Icon::Star, 12.0, WARNING));
    }
    content = content.push(pill(t(if sw.free { "modder_tools.free" } else { "modder_tools.paid" }), if sw.free { PillTone::Success } else { PillTone::Warning }));
    let b = ibutton(content).padding([6, 10]).on_press(Page::OpenUrl(sw.url.clone())).style(move |theme, status| {
        let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
        ibutton::Style {
            background: Some(Background::Color(if hot { RAISED } else { PAGE })),
            text_color: INK,
            border: border(if hot || sw.author { accent(theme) } else { HAIRLINE }, RADIUS_CONTROL),
            shadow: Shadow::default(),
            snap: true,
        }
    });
    let hint = if sw.author { format!("{} \u{00b7} {}", t("modder_tools.made_by_btt_developer"), t(&sw.description)) } else { t(&sw.description) };
    tip(b, hint)
}

pub fn view() -> El<'static, Page> {
    let mut col = column![heading(t("modder_tools.modding_software")), label(t("modder_tools.tools_and_software_used_for_creating_tro_2664e8"))].spacing(S3);
    match catalog() {
        Err(e) => col = col.push(note(e.clone(), true)),
        Ok(cats) => {
            for (key, cat) in cats {
                let glyph = category_icon(key);
                let group = column![row![icon(glyph, 16.0, MUTED), heading(category_name(key))].spacing(S2).align_y(Alignment::Center), divider(), wrap(cat.software.iter().map(|sw| badge_for(sw, glyph)).collect())].spacing(S2);
                col = col.push(iced::widget::container(group).padding(iced::Padding { top: S2, ..Default::default() }));
            }
        }
    }
    card(col.width(Length::Fill)).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_parses_in_order() {
        let cats = catalog().as_ref().unwrap();
        assert_eq!(cats[0].0, "blueprints");
        assert!(cats.iter().all(|(_, c)| !c.software.is_empty()));
        assert_eq!((category_name("vfx"), category_name("sound")), ("VFX".into(), "Sound".into()));
    }
}
