//! Remembers where the pointer is without sending a message per move, so the shell can open a
//! context menu where the user right-clicked, which modifier keys are held, and whether a text
//! field has focus. Wraps the window's root element.

use std::sync::atomic::{AtomicBool, Ordering};

use iced::keyboard;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Shell};
use iced::{mouse, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use parking_lot::Mutex;

static LAST: Mutex<(Point, Size)> = Mutex::new((Point::ORIGIN, Size::ZERO));
static MODIFIERS: Mutex<keyboard::Modifiers> = Mutex::new(keyboard::Modifiers::empty());
static TYPING: AtomicBool = AtomicBool::new(false);

/// The pointer's last position in window coordinates, and the window's size.
pub fn last() -> (Point, Size) {
    *LAST.lock()
}

/// The modifier keys held right now, for shift and ctrl click ranges.
pub fn modifiers() -> keyboard::Modifiers {
    *MODIFIERS.lock()
}

/// True while a text field had focus when the last key went down.
pub fn typing() -> bool {
    TYPING.load(Ordering::Relaxed)
}

struct FindFocus(bool);

impl Operation for FindFocus {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        if !self.0 {
            operate(self);
        }
    }

    fn focusable(&mut self, _id: Option<&iced::widget::Id>, _bounds: Rectangle, state: &mut dyn iced::advanced::widget::operation::Focusable) {
        self.0 |= state.is_focused();
    }
}

pub struct Tracker<'a, M> {
    content: Element<'a, M>,
}

pub fn track<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Tracker { content: content.into() })
}

impl<M> Widget<M, Theme, Renderer> for Tracker<'_, M> {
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
        if let (Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::ButtonPressed(_)), Some(p)) = (event, cursor.position()) {
            *LAST.lock() = (p, layout.bounds().size());
        }
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => *MODIFIERS.lock() = *m,
            Event::Window(iced::window::Event::Unfocused) => *MODIFIERS.lock() = keyboard::Modifiers::empty(),
            Event::Keyboard(keyboard::Event::KeyPressed { .. }) => {
                let mut find = FindFocus(false);
                self.content.as_widget_mut().operate(tree, layout, renderer, &mut find);
                TYPING.store(find.0, Ordering::Relaxed);
            }
            _ => {}
        }
        super::drag::before(event, cursor, &mut || shell.request_redraw());
        self.content.as_widget_mut().update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
        super::drag::after(event, &mut || shell.request_redraw());
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        if let Some(i) = super::drag::interaction() {
            return i;
        }
        self.content.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
        super::drag::draw_ghost(renderer, theme, cursor, layout.bounds());
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(tree, layout, renderer, viewport, translation)
    }
}
