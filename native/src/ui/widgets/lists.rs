//! Long collections. The virtual list and grid build only the rows on screen, so a
//! 50,000 entry archive tree or codex grid costs what one screenful costs.

use std::ops::Range;

use iced::widget::{button as ibutton, column, container, operation, responsive, row, scrollable, Column, Id, Row, Space};
use iced::{Alignment, Background, Color, Length, Shadow, Size, Task};

use super::{body, icon, label, scroll, themed_icon, tri_check, Check, El};
use crate::ui::icons::Icon;
use crate::ui::theme::*;

/// The rows to build for a scroll offset: `(first, last_exclusive)`, with one spare each side.
pub fn visible_range(count: usize, row_height: f32, offset: f32, viewport: f32) -> (usize, usize) {
    if count == 0 || row_height <= 0.0 {
        return (0, 0);
    }
    let first = ((offset / row_height).floor() as isize - 1).max(0) as usize;
    let shown = (viewport / row_height).ceil() as usize + 3;
    (first.min(count), (first + shown).min(count))
}

/// Where each list and grid on screen should be scrolled, by id, as its page last drew it.
static EXPECTED: parking_lot::Mutex<Vec<(&'static str, f32)>> = parking_lot::Mutex::new(Vec::new());

fn expect(id: &'static str, y: f32) {
    let mut all = EXPECTED.lock();
    match all.iter_mut().find(|(i, _)| *i == id) {
        Some(e) => e.1 = y,
        None => all.push((id, y)),
    }
}

/// Puts back the scroll of any list or grid that was rebuilt at the top while its page still
/// holds a position further down.
pub fn restore_scroll<T: Send + 'static>() -> Task<T> {
    struct Restore;
    impl<T> iced::advanced::widget::Operation<T> for Restore {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<T>)) {
            operate(self);
        }

        fn scrollable(&mut self, id: Option<&Id>, _bounds: iced::Rectangle, _content: iced::Rectangle, translation: iced::Vector, state: &mut dyn iced::advanced::widget::operation::Scrollable) {
            let Some(id) = id else { return };
            let wanted = EXPECTED.lock().iter().find(|(name, _)| *id == Id::new(*name)).map(|(_, y)| *y);
            if let Some(y) = wanted.filter(|y| *y > 1.0 && translation.y.abs() < 0.5) {
                state.scroll_to(operation::AbsoluteOffset { x: None, y: Some(y) });
            }
        }
    }
    if EXPECTED.lock().is_empty() {
        return Task::none();
    }
    iced::advanced::widget::operate(Restore)
}

/// A vertical list of `count` rows, each exactly `row_height` tall. Keep the last offset from
/// `on_scroll` in page state and pass it back as `offset`.
pub fn virtual_list<'a, M: 'a>(count: usize, row_height: f32, offset: f32, row_view: impl Fn(usize) -> El<'a, M> + 'a, on_scroll: impl Fn(f32) -> M + Clone + 'a) -> El<'a, M> {
    responsive(move |size: Size| {
        let (first, last) = visible_range(count, row_height, offset, size.height);
        let mut col = Column::new().width(Length::Fill).push(Space::new().height(first as f32 * row_height));
        for i in first..last {
            col = col.push(container(row_view(i)).height(row_height).width(Length::Fill));
        }
        col = col.push(Space::new().height((count - last) as f32 * row_height));
        let on_scroll = on_scroll.clone();
        scroll(col).on_scroll(move |v| on_scroll(v.absolute_offset().y)).into()
    })
    .into()
}

/// Where a list or grid is scrolled, and the size of its viewport when it last reported.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Scroll {
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Scroll {
    fn of(v: scrollable::Viewport) -> Self {
        Scroll { y: v.absolute_offset().y, width: v.bounds().width, height: v.bounds().height }
    }
}

/// `virtual_list` whose scrollable carries `id`, so a page can move it with [`scroll_to_y`].
pub fn virtual_list_id<'a, M: 'a>(id: &'static str, count: usize, row_height: f32, offset: f32, row_view: impl Fn(usize) -> El<'a, M> + 'a, on_scroll: impl Fn(Scroll) -> M + Clone + 'a) -> El<'a, M> {
    expect(id, offset);
    responsive(move |size: Size| {
        let (first, last) = visible_range(count, row_height, offset, size.height);
        let mut col = Column::new().width(Length::Fill).push(Space::new().height(first as f32 * row_height));
        for i in first..last {
            col = col.push(container(row_view(i)).height(row_height).width(Length::Fill));
        }
        col = col.push(Space::new().height((count - last) as f32 * row_height));
        let on_scroll = on_scroll.clone();
        scroll(col).id(Id::new(id)).on_scroll(move |v| on_scroll(Scroll::of(v))).into()
    })
    .into()
}

/// Scrolls the list or grid with this id to `y`.
pub fn scroll_to_y<T>(id: &'static str, y: f32) -> Task<T> {
    operation::scroll_to(Id::new(id), operation::AbsoluteOffset { x: None, y: Some(y.max(0.0)) })
}

/// How many cells fit across `width`.
pub fn grid_columns(width: f32, cell_width: f32, gap: f32) -> usize {
    (((width + gap) / (cell_width + gap)).floor() as usize).max(1)
}

/// A grid whose scrollable carries `id`. `cell` is the smallest cell; cells stretch to fill
/// each line. `header` is the height of a section header line.
#[derive(Debug, Clone, Copy)]
pub struct Grid {
    pub id: &'static str,
    pub cell: Size,
    pub gap: f32,
    pub header: f32,
}

impl Grid {
    pub fn new(id: &'static str, cell: Size, gap: f32) -> Self {
        Grid { id, cell, gap, header: 44.0 }
    }

    fn columns(&self, width: f32) -> (usize, f32) {
        let avail = (width - 12.0).max(self.cell.width);
        let columns = grid_columns(avail, self.cell.width, self.gap);
        (columns, ((avail - self.gap * (columns as f32 - 1.0)) / columns as f32).floor().max(self.cell.width))
    }

    /// Scrolls so the line holding `index` is in view; returns the task and the new offset.
    /// For grids without sections.
    pub fn reveal<T>(&self, index: usize, at: Scroll) -> (Task<T>, f32) {
        self.reveal_in(index, &[], at)
    }

    /// `reveal` for a grid drawn with these `sections`.
    pub fn reveal_in<T>(&self, index: usize, sections: &[Range<usize>], at: Scroll) -> (Task<T>, f32) {
        let viewport = if at.height > 0.0 { at.height } else { 600.0 };
        let (columns, _) = self.columns(if at.width > 0.0 { at.width } else { 1000.0 });
        let pitch = self.cell.height + self.gap;
        let count = sections.last().map_or(index + 1, |s| s.end);
        let (all, _) = lines(count, sections, columns, pitch, self.header);
        let Some(top) = all.iter().find(|(_, _, l)| matches!(l, Line::Cells(a, b) if (*a..*b).contains(&index))).map(|(y, _, _)| *y) else { return (Task::none(), at.y) };
        let y = if top < at.y {
            top
        } else if top + pitch > at.y + viewport {
            top + pitch - viewport
        } else {
            return (Task::none(), at.y);
        };
        (scroll_to_y(self.id, y), y.max(0.0))
    }
}

enum Line {
    Header(usize),
    Cells(usize, usize),
}

/// Every line for `columns`, as `(y, height, line)`; no sections means one headless run.
fn lines(count: usize, sections: &[Range<usize>], columns: usize, pitch: f32, header: f32) -> (Vec<(f32, f32, Line)>, f32) {
    let mut out = Vec::new();
    let mut y = 0.0;
    let cells = |range: Range<usize>, y: &mut f32, out: &mut Vec<(f32, f32, Line)>| {
        let mut i = range.start;
        while i < range.end {
            let end = (i + columns).min(range.end);
            out.push((*y, pitch, Line::Cells(i, end)));
            *y += pitch;
            i = end;
        }
    };
    if sections.is_empty() {
        cells(0..count, &mut y, &mut out);
    } else {
        for (s, range) in sections.iter().enumerate() {
            out.push((y, header, Line::Header(s)));
            y += header;
            cells(range.clone(), &mut y, &mut out);
        }
    }
    (out, y)
}

/// `virtual_grid_id` without sections.
pub fn virtual_grid_flat<'a, M: 'a>(grid: Grid, count: usize, at: Scroll, cell: impl Fn(usize) -> El<'a, M> + 'a, on_scroll: impl Fn(Scroll) -> M + Clone + 'a) -> El<'a, M> {
    virtual_grid_id(grid, count, Vec::new(), at, |_| Space::new().into(), move |i, _| cell(i), on_scroll)
}

/// A virtual grid with an id and optional section headers: `sections` are the index ranges
/// under each header, drawn by `header(section)`. `cell(index, width)` gets the stretched width.
pub fn virtual_grid_id<'a, M: 'a>(
    grid: Grid,
    count: usize,
    sections: Vec<Range<usize>>,
    at: Scroll,
    header: impl Fn(usize) -> El<'a, M> + 'a,
    cell: impl Fn(usize, f32) -> El<'a, M> + 'a,
    on_scroll: impl Fn(Scroll) -> M + Clone + 'a,
) -> El<'a, M> {
    expect(grid.id, at.y);
    responsive(move |size: Size| {
        let (columns, mut width) = grid.columns(size.width);
        let mut beside = 12.0;
        let pitch = grid.cell.height + grid.gap;
        let (all, total) = lines(count, &sections, columns, pitch, grid.header);
        if total <= size.height {
            beside = 0.0;
            width = ((size.width - grid.gap * (columns as f32 - 1.0)) / columns as f32).floor().max(grid.cell.width);
        }
        let (lo, hi) = (at.y - pitch, at.y + size.height + pitch);
        let mut col = Column::new().width(Length::Fill);
        let mut top = 0.0;
        let mut drawn_to: Option<f32> = None;
        for (y, h, line) in &all {
            if y + h < lo {
                top = y + h;
                continue;
            }
            if *y > hi {
                break;
            }
            if drawn_to.is_none() && top > 0.0 {
                col = col.push(Space::new().height(top));
            }
            match line {
                Line::Header(s) => col = col.push(container(header(*s)).padding(iced::Padding::ZERO.right(beside)).height(*h).width(Length::Fill).align_y(Alignment::Center)),
                Line::Cells(a, b) => {
                    let mut r = Row::new().spacing(grid.gap).height(*h).align_y(Alignment::Start);
                    for i in *a..*b {
                        r = r.push(container(cell(i, width)).width(width).height(grid.cell.height));
                    }
                    col = col.push(r);
                }
            }
            drawn_to = Some(y + h);
        }
        let drawn_to = match drawn_to {
            Some(d) => d,
            None => {
                col = col.push(Space::new().height(top));
                top
            }
        };
        col = col.push(Space::new().height((total - drawn_to).max(0.0)));
        let on_scroll = on_scroll.clone();
        scroll(col).id(Id::new(grid.id)).on_scroll(move |v| on_scroll(Scroll::of(v))).into()
    })
    .into()
}

/// A wrapping grid of `count` cells of one size, built a screenful at a time.
pub fn virtual_grid<'a, M: 'a>(count: usize, cell: Size, gap: f32, offset: f32, cell_view: impl Fn(usize) -> El<'a, M> + 'a, on_scroll: impl Fn(f32) -> M + Clone + 'a) -> El<'a, M> {
    responsive(move |size: Size| {
        let columns = grid_columns(size.width - 12.0, cell.width, gap);
        let rows = count.div_ceil(columns);
        let pitch = cell.height + gap;
        let (first, last) = visible_range(rows, pitch, offset, size.height);
        let mut col = Column::new().width(Length::Fill).push(Space::new().height(first as f32 * pitch));
        for r in first..last {
            let mut line = Row::new().spacing(gap).height(pitch).align_y(Alignment::Start);
            for c in 0..columns {
                let i = r * columns + c;
                if i >= count {
                    break;
                }
                line = line.push(container(cell_view(i)).width(cell.width).height(cell.height));
            }
            col = col.push(line);
        }
        col = col.push(Space::new().height((rows - last) as f32 * pitch));
        let on_scroll = on_scroll.clone();
        scroll(col).on_scroll(move |v| on_scroll(v.absolute_offset().y)).into()
    })
    .into()
}

/// One row of a tree: indented by `depth`, with a chevron when it can open.
pub fn tree_row<'a, M: Clone + 'a>(depth: usize, label_text: String, glyph: Option<Icon>, expandable: bool, expanded: bool, selected: bool, on_toggle: Option<M>, on_select: M) -> El<'a, M> {
    let chevron: El<'a, M> = if expandable {
        ibutton(icon(if expanded { Icon::ChevronDown } else { Icon::ChevronRight }, 14.0, MUTED))
            .padding(3)
            .on_press_maybe(on_toggle)
            .style(|_, _| ibutton::Style { background: None, text_color: MUTED, border: border(Color::TRANSPARENT, 0.0), shadow: Shadow::default(), snap: true })
            .into()
    } else {
        Space::new().width(20).into()
    };
    let mut content = row![Space::new().width(depth as f32 * 16.0), chevron].spacing(S1).align_y(Alignment::Center);
    if let Some(g) = glyph {
        content = content.push(themed_icon(g, 16.0, move |theme| if selected { accent(theme) } else { MUTED }));
    }
    content = content.push(body(label_text));
    ibutton(content)
        .width(Length::Fill)
        .padding([3, 6])
        .on_press(on_select)
        .style(move |theme, status| {
            let a = accent(theme);
            let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
            ibutton::Style {
                background: if selected { Some(Background::Color(alpha(a, 0.16))) } else if hot { Some(Background::Color(alpha(RAISED, 0.6))) } else { None },
                text_color: if selected { INK } else { MUTED },
                border: border(if selected { alpha(a, 0.35) } else { Color::TRANSPARENT }, RADIUS_CONTROL),
                shadow: Shadow::default(),
                snap: true,
            }
        })
        .into()
}

/// `tree_row` with a three-state checkbox in front and a muted text on the right, such as a
/// folder's counts or a file's size.
#[allow(clippy::too_many_arguments)]
pub fn tree_row_with<'a, M: Clone + 'a>(
    check: Option<(Check, Option<M>)>,
    trailing: Option<String>,
    depth: usize,
    label_text: String,
    glyph: Option<Icon>,
    expandable: bool,
    expanded: bool,
    selected: bool,
    on_toggle: Option<M>,
    on_select: M,
) -> El<'a, M> {
    let mut line = row![].spacing(S2).align_y(Alignment::Center);
    if let Some((state, on_check)) = check {
        line = line.push(tri_check(state, on_check));
    }
    line = line.push(tree_row(depth, label_text, glyph, expandable, expanded, selected, on_toggle, on_select));
    if let Some(t) = trailing {
        line = line.push(label(t));
    }
    line.into()
}

/// A list row with a hairline under it, for plain tables of text.
pub fn list_row<'a, M: 'a>(cells: Vec<El<'a, M>>) -> El<'a, M> {
    column![row(cells).spacing(S3).align_y(Alignment::Center).padding([8, 0]), super::divider()].into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_visible_rows_are_built() {
        assert_eq!(visible_range(10_000, 24.0, 0.0, 480.0), (0, 23));
        assert_eq!(visible_range(10_000, 24.0, 2400.0, 480.0), (99, 122));
        assert_eq!(visible_range(5, 24.0, 0.0, 480.0), (0, 5));
        assert_eq!(grid_columns(1000.0, 96.0, 8.0), 9);
    }

    #[test]
    fn grid_lines_cover_sections() {
        let (all, total) = lines(4, &[0..3, 3..4], 2, 100.0, 44.0);
        assert_eq!(all.len(), 5);
        assert_eq!(total, 44.0 * 2.0 + 300.0);
        let (flat, h) = lines(5, &[], 2, 10.0, 44.0);
        assert_eq!((flat.len(), h), (3, 30.0));
    }
}
