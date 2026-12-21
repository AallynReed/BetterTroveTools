//! The stage's input, shared by both back ends: MagicaVoxel navigation (right drag turns,
//! middle drag pans, wheel zooms, left uses the tool), with Ctrl and Shift + left as
//! fallbacks. On the processor it also draws the latest picture; on the card a `shader`
//! sits under it. While an animation plays it asks for the next frame, so nothing runs
//! once it leaves the screen.

use std::time::Instant;

use iced::advanced::image::{self as aimage, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{renderer, Clipboard, Shell};
use iced::keyboard::Modifiers;
use iced::widget::image::Handle;
use iced::{mouse, window, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme};

/// A press that moved less than this is a click.
const CLICK_SLOP: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drag {
    Orbit,
    Pan,
    Tool,
}

#[derive(Debug, Clone, Copy)]
pub enum Input {
    Size(Size),
    Hover(Option<Point>),
    Begin(Drag, Point, Modifiers),
    Move(Point),
    End(Point, bool),
    Wheel(f32),
    Tick(Instant),
}

pub struct Stage<'a, M> {
    picture: Option<&'a Handle>,
    playing: bool,
    tool: bool,
    on: Box<dyn Fn(Input) -> M + 'a>,
}

pub fn stage<'a, M>(picture: Option<&'a Handle>, playing: bool, tool: bool, on: impl Fn(Input) -> M + 'a) -> Stage<'a, M> {
    Stage { picture, playing, tool, on: Box::new(on) }
}

#[derive(Default)]
struct State {
    size: Option<Size>,
    mods: Modifiers,
    drag: Option<(Drag, mouse::Button, Point, bool)>,
    hovering: bool,
}

impl<M> Widget<M, Theme, Renderer> for Stage<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, _renderer: &Renderer, _clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, _viewport: &Rectangle) {
        let st = tree.state.downcast_mut::<State>();
        let b = layout.bounds();
        let local = |p: Point| Point::new(p.x - b.x, p.y - b.y);
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                if st.size != Some(b.size()) {
                    st.size = Some(b.size());
                    shell.publish((self.on)(Input::Size(b.size())));
                }
                if self.playing {
                    shell.publish((self.on)(Input::Tick(*now)));
                    shell.request_redraw();
                }
            }
            Event::Keyboard(iced::keyboard::Event::ModifiersChanged(m)) => st.mods = *m,
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some((_, _, start, moved)) = &mut st.drag {
                    if (position.x - start.x).abs() + (position.y - start.y).abs() > CLICK_SLOP {
                        *moved = true;
                    }
                    shell.publish((self.on)(Input::Move(local(*position))));
                } else if cursor.is_over(b) {
                    st.hovering = true;
                    shell.publish((self.on)(Input::Hover(Some(local(*position)))));
                } else if st.hovering {
                    st.hovering = false;
                    shell.publish((self.on)(Input::Hover(None)));
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) if st.hovering && st.drag.is_none() => {
                st.hovering = false;
                shell.publish((self.on)(Input::Hover(None)));
            }
            Event::Mouse(mouse::Event::ButtonPressed(button)) if st.drag.is_none() && !shell.is_event_captured() => {
                let Some(p) = cursor.position_over(b) else { return };
                let mode = match button {
                    mouse::Button::Right => Drag::Orbit,
                    mouse::Button::Middle => Drag::Pan,
                    mouse::Button::Left if st.mods.control() => Drag::Orbit,
                    mouse::Button::Left if st.mods.shift() => Drag::Pan,
                    mouse::Button::Left if self.tool || st.mods.alt() => Drag::Tool,
                    mouse::Button::Left => Drag::Orbit,
                    _ => return,
                };
                st.drag = Some((mode, *button, p, false));
                shell.publish((self.on)(Input::Begin(mode, local(p), st.mods)));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(button)) => {
                if let Some((_, held, _, moved)) = st.drag.filter(|d| d.1 == *button) {
                    let _ = held;
                    st.drag = None;
                    let p = cursor.position().map(local).unwrap_or_default();
                    shell.publish((self.on)(Input::End(p, moved)));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(b) && !shell.is_event_captured() => {
                let lines = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 40.0,
                };
                if lines != 0.0 {
                    shell.publish((self.on)(Input::Wheel(lines)));
                    shell.capture_event();
                }
            }
            Event::Window(window::Event::Unfocused) if st.drag.is_some() => {
                st.drag = None;
                shell.publish((self.on)(Input::End(Point::ORIGIN, true)));
            }
            _ => {}
        }
    }

    fn draw(&self, _tree: &Tree, renderer: &mut Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {
        if let Some(h) = self.picture {
            let b = layout.bounds();
            let img = aimage::Image { handle: h.clone(), filter_method: aimage::FilterMethod::Linear, rotation: iced::Radians(0.0), border_radius: Default::default(), opacity: 1.0, snap: false };
            renderer.draw_image(img, b, b);
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &Renderer) -> mouse::Interaction {
        let st = tree.state.downcast_ref::<State>();
        match st.drag {
            Some((Drag::Orbit, ..)) | Some((Drag::Pan, ..)) => mouse::Interaction::Grabbing,
            _ if cursor.is_over(layout.bounds()) && self.tool => mouse::Interaction::Crosshair,
            _ if cursor.is_over(layout.bounds()) => mouse::Interaction::Grab,
            _ => mouse::Interaction::None,
        }
    }
}

impl<'a, M: 'a> From<Stage<'a, M>> for Element<'a, M> {
    fn from(s: Stage<'a, M>) -> Self {
        Element::new(s)
    }
}
