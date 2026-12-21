//! Drag and drop inside one window. A `source` starts a drag when the pointer moves past a
//! small threshold with the left button held, a `target` under the pointer on release gets
//! the source's key, and the root `pointer::track` draws a ghost and ends the drag. A press
//! and release without moving stays an ordinary click.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Shell};
use iced::{mouse, Background, Border, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use parking_lot::Mutex;

use crate::ui::theme::{accent, alpha, RADIUS_CONTROL};

const THRESHOLD: f32 = 5.0;

#[derive(Debug, Clone, Copy)]
struct Drag {
    key: usize,
    start: Point,
    size: Size,
    grab: Vector,
    active: bool,
}

static DRAG: Mutex<Option<Drag>> = Mutex::new(None);

/// The key being dragged, once the pointer has moved past the threshold.
pub fn dragging() -> Option<usize> {
    DRAG.lock().filter(|d| d.active).map(|d| d.key)
}

/// Called by the root before its children see `event`.
pub(crate) fn before(event: &Event, cursor: mouse::Cursor, shell_redraw: &mut dyn FnMut()) {
    if let (Event::Mouse(mouse::Event::CursorMoved { .. }), Some(p)) = (event, cursor.position()) {
        let mut drag = DRAG.lock();
        if let Some(d) = drag.as_mut() {
            if !d.active && (p.x - d.start.x).abs() + (p.y - d.start.y).abs() > THRESHOLD {
                d.active = true;
            }
            if d.active {
                shell_redraw();
            }
        }
    }
    if let Event::Window(iced::window::Event::Unfocused) | Event::Mouse(mouse::Event::CursorLeft) = event {
        *DRAG.lock() = None;
    }
}

/// Called by the root after its children saw `event`: a release ends any drag.
pub(crate) fn after(event: &Event, shell_redraw: &mut dyn FnMut()) {
    if let Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) = event {
        if DRAG.lock().take().is_some_and(|d| d.active) {
            shell_redraw();
        }
    }
}

/// The ghost under the pointer, drawn by the root over everything.
pub(crate) fn draw_ghost(renderer: &mut Renderer, theme: &Theme, cursor: mouse::Cursor, window: Rectangle) {
    use iced::advanced::Renderer as _;
    let (Some(d), Some(p)) = (*DRAG.lock(), cursor.position()) else { return };
    if !d.active {
        return;
    }
    let a = accent(theme);
    let bounds = Rectangle::new(Point::new(p.x - d.grab.x, p.y - d.grab.y), d.size);
    renderer.with_layer(window, |r| {
        r.fill_quad(
            renderer::Quad { bounds, border: Border { color: alpha(a, 0.9), width: 2.0, radius: RADIUS_CONTROL.into() }, ..Default::default() },
            Background::Color(alpha(a, 0.18)),
        );
    });
}

pub(crate) fn interaction() -> Option<mouse::Interaction> {
    dragging().map(|_| mouse::Interaction::Grabbing)
}

type OnDrop<'a, M> = Box<dyn Fn(usize, f32) -> Option<M> + 'a>;

pub struct Area<'a, M> {
    content: Element<'a, M>,
    key: Option<usize>,
    on_drop: Option<OnDrop<'a, M>>,
}

/// Lets `content` be dragged, carrying `key`.
pub fn source<'a, M: 'a>(content: impl Into<Element<'a, M>>, key: usize) -> Area<'a, M> {
    Area { content: content.into(), key: Some(key), on_drop: None }
}

/// Accepts drops on `content`: `on_drop(key, y)` gets the dragged key and the pointer's height
/// within the target from 0 to 1; `None` refuses the drop.
pub fn target<'a, M: 'a>(content: impl Into<Element<'a, M>>, on_drop: impl Fn(usize, f32) -> Option<M> + 'a) -> Area<'a, M> {
    Area { content: content.into(), key: None, on_drop: Some(Box::new(on_drop)) }
}

impl<'a, M: 'a> Area<'a, M> {
    /// Also accepts drops, for an item that is both a source and a target.
    pub fn on_drop(mut self, on_drop: impl Fn(usize, f32) -> Option<M> + 'a) -> Self {
        self.on_drop = Some(Box::new(on_drop));
        self
    }

    fn accepts(&self, layout: Layout<'_>, cursor: mouse::Cursor) -> Option<M> {
        let key = dragging()?;
        let bounds = layout.bounds();
        let p = cursor.position_over(bounds)?;
        let y = if bounds.height > 0.0 { (p.y - bounds.y) / bounds.height } else { 0.5 };
        (self.on_drop.as_ref()?)(key, y.clamp(0.0, 1.0))
    }
}

impl<'a, M: 'a> From<Area<'a, M>> for Element<'a, M> {
    fn from(a: Area<'a, M>) -> Self {
        Element::new(a)
    }
}

impl<M> Widget<M, Theme, Renderer> for Area<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(tree, layout, renderer, operation);
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, viewport: &Rectangle) {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let (Some(key), Some(p)) = (self.key, cursor.position_over(layout.bounds())) {
                    let b = layout.bounds();
                    *DRAG.lock() = Some(Drag { key, start: p, size: b.size(), grab: Vector::new(p.x - b.x, p.y - b.y), active: false });
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(m) = self.accepts(layout, cursor) {
                    shell.publish(m);
                    shell.capture_event();
                    return;
                }
            }
            _ => {}
        }
        self.content.as_widget_mut().update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        if self.key.is_some() && dragging().is_none() && cursor.is_over(layout.bounds()) {
            let inner = self.content.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer);
            return if inner == mouse::Interaction::None || inner == mouse::Interaction::Idle { mouse::Interaction::Grab } else { inner };
        }
        self.content.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        use iced::advanced::Renderer as _;
        self.content.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
        if self.accepts(layout, cursor).is_some() {
            renderer.fill_quad(
                renderer::Quad { bounds: layout.bounds(), border: Border { color: accent(theme), width: 2.0, radius: RADIUS_CONTROL.into() }, ..Default::default() },
                Background::Color(Color::TRANSPARENT),
            );
        }
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(tree, layout, renderer, viewport, translation)
    }
}
