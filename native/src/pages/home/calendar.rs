//! The yearly rotation timeline: a year either side of today, 40px a day, panned by drag or
//! wheel. Only the days on screen are drawn, and nothing is drawn while it sits still.

use std::cell::Cell;

use iced::mouse::{self, Cursor};
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Program, Text};
use iced::{Color, Element, Length, Pixels, Point, Rectangle, Renderer, Size, Theme};

use super::model::{Bar, Calendar, Zone, DAY_W, LABEL_W, SHORT_DATE_TIME, TOTAL_DAYS};
use crate::i18n::t;
use crate::ui::theme::*;

const MONTH_H: f32 = 24.0;
const DAY_H: f32 = 36.0;
const HEAD: f32 = MONTH_H + DAY_H;
pub const ROW_H: f32 = 36.0;

/// The scroll position lives in page state so Today and the jump buttons can move it.
pub struct Timeline<'a> {
    pub cal: &'a Calendar,
    pub rows: Vec<(usize, Vec<usize>)>,
    pub now_px: f32,
    pub zone: Zone,
    pub scroll: &'a Cell<f32>,
    pub width: &'a Cell<f32>,
    pub center: &'a Cell<bool>,
}

#[derive(Default)]
pub struct Drag {
    from: Option<(f32, f32)>,
}

pub fn height(rows: usize) -> f32 {
    HEAD + rows.max(1) as f32 * ROW_H + 2.0
}

fn max_scroll(width: f32) -> f32 {
    (LABEL_W + TOTAL_DAYS as f32 * DAY_W - width).max(0.0)
}

/// The scroll that puts timeline px `x` a fraction `at` across a view `width` wide.
pub fn scroll_to(x: f32, at: f32, width: f32) -> f32 {
    (x + LABEL_W - width * at).clamp(0.0, max_scroll(width))
}

fn rgb(v: u32) -> Color {
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn class_color(class: &str) -> Color {
    match class {
        "corruxion" => rgb(0x7a1e8a),
        "fluxion" => rgb(0x3a9cbd),
        "invasion" => rgb(0xff5252),
        "mana" => rgb(0x3e5a63),
        "stampy" => rgb(0x6b513d),
        _ => RAISED,
    }
}

impl Timeline<'_> {
    fn bar_at(&self, p: Point) -> Option<&Bar> {
        if p.x < LABEL_W || p.y < HEAD {
            return None;
        }
        let row = ((p.y - HEAD) / ROW_H) as usize;
        let (ti, bars) = self.rows.get(row)?;
        let x = p.x - LABEL_W + self.scroll.get();
        let y = p.y - HEAD - row as f32 * ROW_H;
        if !(6.0..30.0).contains(&y) {
            return None;
        }
        let track = &self.cal.tracks[*ti];
        bars.iter().map(|&i| &track.bars[i]).find(|b| x >= b.left && x <= b.left + b.width)
    }
}

fn text(frame: &mut Frame, content: String, at: Point, size: f32, color: Color, bold: bool) {
    frame.fill_text(Text { content, position: at, color, size: Pixels(size), font: if bold { weight(iced::font::Weight::Bold) } else { font() }, ..Text::default() });
}

impl<M> Program<M> for Timeline<'_> {
    type State = Drag;

    fn update(&self, drag: &mut Drag, event: &Event, bounds: Rectangle, cursor: Cursor) -> Option<Action<M>> {
        let at = cursor.position_in(bounds);
        let set = |v: f32| self.scroll.set(v.clamp(0.0, max_scroll(bounds.width)));
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                at?;
                let dy = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (if y.abs() >= x.abs() { *y } else { *x }) * 100.0,
                    mouse::ScrollDelta::Pixels { x, y } => if y.abs() >= x.abs() { *y } else { *x },
                };
                set(self.scroll.get() - dy);
                Some(Action::request_redraw().and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = at?;
                drag.from = Some((p.x, self.scroll.get()));
                Some(Action::capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some((x0, s0)) = drag.from {
                    let x = cursor.position().map(|p| p.x - bounds.x)?;
                    set(s0 - (x - x0) * 1.5);
                    return Some(Action::request_redraw().and_capture());
                }
                at.map(|_| Action::request_redraw())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                drag.from.take()?;
                Some(Action::capture())
            }
            _ => None,
        }
    }

    fn draw(&self, drag: &Drag, renderer: &Renderer, theme: &Theme, bounds: Rectangle, cursor: Cursor) -> Vec<Geometry> {
        let w = bounds.width;
        self.width.set(w);
        if self.center.get() && w > 0.0 {
            self.scroll.set(scroll_to(self.now_px, 0.5, w));
            self.center.set(false);
        }
        let scroll = self.scroll.get().clamp(0.0, max_scroll(w));
        let mut frame = Frame::new(renderer, bounds.size());
        let a = accent(theme);
        let x_of = |px: f32| LABEL_W + px - scroll;
        let first = (scroll / DAY_W).floor().max(0.0) as usize;
        let last = (((scroll + w - LABEL_W) / DAY_W).ceil() as usize + 1).min(self.cal.days.len());

        frame.fill_rectangle(Point::ORIGIN, Size::new(w, MONTH_H), PAGE);
        let mut day = 0usize;
        for m in &self.cal.months {
            let (s, e) = (day, day + m.days);
            day = e;
            if e <= first || s >= last {
                continue;
            }
            let x = x_of(s as f32 * DAY_W).max(LABEL_W);
            frame.fill_rectangle(Point::new(x_of(s as f32 * DAY_W), 0.0), Size::new(1.0, MONTH_H), HAIRLINE);
            text(&mut frame, format!("{} {}", m.name, m.year), Point::new(x + 6.0, 5.0), FS_LABEL, INK, true);
        }
        for i in first..last {
            let d = &self.cal.days[i];
            let x = x_of(i as f32 * DAY_W);
            if d.today {
                frame.fill_rectangle(Point::new(x, MONTH_H), Size::new(DAY_W, DAY_H), alpha(a, 0.18));
            }
            frame.fill_rectangle(Point::new(x, MONTH_H), Size::new(1.0, bounds.height - MONTH_H), alpha(HAIRLINE, 0.6));
            text(&mut frame, d.weekday.clone(), Point::new(x + 4.0, MONTH_H + 3.0), FS_MICRO, MUTED, false);
            text(&mut frame, d.num.to_string(), Point::new(x + 4.0, MONTH_H + 16.0), FS_BODY, if d.today { a } else { INK }, true);
        }
        frame.fill_rectangle(Point::new(0.0, HEAD - 1.0), Size::new(w, 1.0), HAIRLINE);

        for (row, (ti, bars)) in self.rows.iter().enumerate() {
            let y = HEAD + row as f32 * ROW_H;
            frame.fill_rectangle(Point::new(0.0, y + ROW_H - 1.0), Size::new(w, 1.0), alpha(HAIRLINE, 0.6));
            for b in bars.iter().map(|&i| &self.cal.tracks[*ti].bars[i]) {
                let (x, bw) = (x_of(b.left), b.width.max(2.0));
                if x + bw < LABEL_W || x > w {
                    continue;
                }
                let (fill, ink) = match b.fill {
                    Some((c, dark)) => (rgb(c), if dark { WHITE } else { Color::BLACK }),
                    None => (class_color(&b.class), INK),
                };
                frame.fill(&Path::rounded_rectangle(Point::new(x, y + 6.0), Size::new(bw, 24.0), 4.0.into()), fill);
                if let Some(l) = &b.label {
                    text(&mut frame, l.clone(), Point::new(x.max(LABEL_W) + 6.0, y + 11.0), FS_MICRO, ink, true);
                }
            }
        }
        if self.rows.is_empty() {
            text(&mut frame, t("home.no_entries_match_this_filter_right_now"), Point::new(LABEL_W + 16.0, HEAD + 10.0), FS_BODY, MUTED, false);
        }

        let now_x = x_of(self.now_px);
        if now_x >= LABEL_W && now_x <= w {
            frame.fill_rectangle(Point::new(now_x - 4.0, MONTH_H), Size::new(8.0, bounds.height - MONTH_H), alpha(a, 0.10));
            frame.fill_rectangle(Point::new(now_x - 1.0, MONTH_H), Size::new(2.0, bounds.height - MONTH_H), a);
        }

        frame.fill_rectangle(Point::ORIGIN, Size::new(LABEL_W, bounds.height), PANEL);
        frame.fill_rectangle(Point::new(LABEL_W - 1.0, 0.0), Size::new(1.0, bounds.height), HAIRLINE);
        for (row, (ti, _)) in self.rows.iter().enumerate() {
            let y = HEAD + row as f32 * ROW_H;
            text(&mut frame, t(self.cal.tracks[*ti].name), Point::new(10.0, y + 10.0), FS_LABEL, INK, true);
        }

        if drag.from.is_none() {
            if let Some(b) = cursor.position_in(bounds).and_then(|p| self.bar_at(p).map(|b| (p, b))) {
                tooltip(&mut frame, b.0, b.1, self.zone, w, bounds.height, a);
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, drag: &Drag, bounds: Rectangle, cursor: Cursor) -> mouse::Interaction {
        if drag.from.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}

fn tooltip(frame: &mut Frame, at: Point, b: &Bar, zone: Zone, w: f32, h: f32, a: Color) {
    let mut lines = vec![(t(&b.name), a, true, FS_BODY)];
    for n in &b.biome_names {
        lines.push((format!("- {}", t(n)), INK, false, FS_LABEL));
    }
    lines.push((format!("{} - {}", zone.format(b.start, SHORT_DATE_TIME), zone.format(b.end, SHORT_DATE_TIME)), MUTED, false, FS_LABEL));
    let width = 260.0;
    let height = 16.0 + lines.iter().map(|l| l.3 * 1.5).sum::<f32>();
    let x = if at.x + 14.0 + width > w { at.x - width - 14.0 } else { at.x + 14.0 };
    let y = (at.y + 14.0).min((h - height).max(0.0));
    let r = Path::rounded_rectangle(Point::new(x, y), Size::new(width, height), RADIUS_CONTROL.into());
    frame.fill(&r, RAISED);
    frame.stroke(&r, canvas::Stroke::default().with_color(HAIRLINE).with_width(1.0));
    let mut ly = y + 8.0;
    for (s, c, bold, size) in lines {
        text(frame, s, Point::new(x + 10.0, ly), size, c, bold);
        ly += size * 1.5;
    }
}

pub fn timeline<'a, M: 'a>(tl: Timeline<'a>) -> Element<'a, M> {
    let h = height(tl.rows.len());
    canvas::Canvas::new(tl).width(Length::Fill).height(h).into()
}
