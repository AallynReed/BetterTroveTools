//! The stage's input, shared by both back ends: the navigation preset decides which presses
//! turn, pan and dolly the view (voxel_scene.js's NAV_SCHEMES), and the left button belongs
//! to the tool: a stroke, a marquee or a move drag. On the processor it also draws the
//! latest picture; on the card a `shader` sits under it. While an animation plays it asks
//! for the next frame, so nothing runs once it leaves the screen.

use std::time::Instant;

use iced::advanced::image::{self as aimage, Renderer as _};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::Renderer as _;
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{renderer, Clipboard, Shell};
use iced::keyboard::Modifiers;
use iced::widget::image::Handle;
use iced::{mouse, window, Background, Border, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme};

/// A press that moved less than this is a click.
const CLICK_SLOP: f32 = 4.0;
const DOUBLE_MS: u128 = 450;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drag {
    Orbit,
    Pan,
    Dolly,
    Tool,
    Marquee,
    Move,
}

/// What a plain left drag does: turn the view, run the tool, draw a box, or move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Left {
    #[default]
    Orbit,
    Stroke,
    Marquee,
    Move,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Nav {
    #[default]
    MagicaVoxel,
    Blender,
    Maya,
}

impl Nav {
    pub const ALL: [Nav; 3] = [Nav::MagicaVoxel, Nav::Blender, Nav::Maya];
    pub fn key(self) -> &'static str {
        match self {
            Nav::MagicaVoxel => "magicavoxel",
            Nav::Blender => "blender",
            Nav::Maya => "maya",
        }
    }
    pub fn from_key(k: &str) -> Nav {
        Nav::ALL.into_iter().find(|n| n.key() == k).unwrap_or_default()
    }
}

/// `navFor`: what a press does to the camera, or `None` when the tool has it.
pub fn nav_for(scheme: Nav, button: mouse::Button, m: Modifiers, marquee: bool) -> Option<Drag> {
    use mouse::Button::{Left as L, Middle as M, Right as R};
    let own = match scheme {
        Nav::MagicaVoxel => match button {
            R => Some(Drag::Orbit),
            M => Some(Drag::Pan),
            _ => None,
        },
        Nav::Blender => match button {
            M if m.shift() => Some(Drag::Pan),
            M if m.control() => Some(Drag::Dolly),
            M => Some(Drag::Orbit),
            _ => None,
        },
        Nav::Maya if m.alt() => match button {
            L => Some(Drag::Orbit),
            M => Some(Drag::Pan),
            R => Some(Drag::Dolly),
            _ => None,
        },
        Nav::Maya => None,
    };
    own.or(match button {
        L if !marquee && m.control() => Some(Drag::Orbit),
        L if !marquee && m.shift() => Some(Drag::Pan),
        R => Some(Drag::Pan),
        _ => None,
    })
}

#[derive(Debug, Clone, Copy)]
pub enum Input {
    Size(Size),
    Hover(Option<Point>),
    Begin(Drag, Point, Modifiers),
    Move(Point),
    End(Point, bool),
    /// A left press that never travelled, unless a stroke or a move already used it.
    Click(Point, Modifiers),
    Middle(Point),
    Double(Point),
    Rect(Point, Point, Modifiers),
    Wheel(f32),
    Tick(Instant),
}

pub struct Stage<'a, M> {
    picture: Option<&'a Handle>,
    playing: bool,
    left: Left,
    nav: Nav,
    on: Box<dyn Fn(Input) -> M + 'a>,
}

pub fn stage<'a, M>(picture: Option<&'a Handle>, playing: bool, left: Left, nav: Nav, on: impl Fn(Input) -> M + 'a) -> Stage<'a, M> {
    Stage { picture, playing, left, nav, on: Box::new(on) }
}

#[derive(Default)]
struct State {
    size: Option<Size>,
    mods: Modifiers,
    drag: Option<(Drag, mouse::Button, Point, bool)>,
    /// A middle press waiting to learn whether it was a click.
    middle: Option<(Point, bool)>,
    cursor: Point,
    hovering: bool,
    last_click: Option<(Instant, Point)>,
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
                st.cursor = *position;
                if let Some((start, moved)) = &mut st.middle {
                    if (position.x - start.x).abs() + (position.y - start.y).abs() > CLICK_SLOP {
                        *moved = true;
                    }
                }
                if let Some((mode, _, start, moved)) = &mut st.drag {
                    if (position.x - start.x).abs() + (position.y - start.y).abs() > CLICK_SLOP {
                        *moved = true;
                    }
                    if *mode == Drag::Marquee {
                        shell.request_redraw();
                    } else {
                        shell.publish((self.on)(Input::Move(local(*position))));
                    }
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
                let mode = match nav_for(self.nav, *button, st.mods, self.left == Left::Marquee) {
                    Some(m) => m,
                    None if *button == mouse::Button::Middle => {
                        st.middle = Some((p, false));
                        shell.capture_event();
                        return;
                    }
                    None if *button != mouse::Button::Left => return,
                    None => match self.left {
                        Left::Marquee => Drag::Marquee,
                        Left::Stroke => Drag::Tool,
                        Left::Move => Drag::Move,
                        Left::Orbit if st.mods.alt() => Drag::Tool,
                        Left::Orbit => Drag::Orbit,
                    },
                };
                if *button == mouse::Button::Middle {
                    st.middle = Some((p, false));
                }
                st.drag = Some((mode, *button, p, false));
                shell.publish((self.on)(Input::Begin(mode, local(p), st.mods)));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(button)) => {
                let p = cursor.position().map(local).unwrap_or_default();
                if *button == mouse::Button::Middle {
                    if let Some((_, false)) = st.middle.take() {
                        shell.publish((self.on)(Input::Middle(p)));
                    }
                }
                if let Some((mode, held, start, moved)) = st.drag.filter(|d| d.1 == *button) {
                    st.drag = None;
                    shell.publish((self.on)(Input::End(p, moved)));
                    if mode == Drag::Marquee && moved {
                        shell.publish((self.on)(Input::Rect(local(start), p, st.mods)));
                    } else if held == mouse::Button::Left && !moved && !matches!(mode, Drag::Tool | Drag::Move) {
                        shell.publish((self.on)(Input::Click(p, st.mods)));
                    }
                    if held == mouse::Button::Left && !moved {
                        let now = Instant::now();
                        if st.last_click.is_some_and(|(t, q)| now.duration_since(t).as_millis() < DOUBLE_MS && (q.x - p.x).abs() + (q.y - p.y).abs() <= CLICK_SLOP) {
                            st.last_click = None;
                            shell.publish((self.on)(Input::Double(p)));
                        } else {
                            st.last_click = Some((now, p));
                        }
                    }
                    shell.capture_event();
                    shell.request_redraw();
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
                st.middle = None;
                shell.publish((self.on)(Input::End(Point::ORIGIN, true)));
            }
            _ => {}
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {
        let b = layout.bounds();
        if let Some(h) = self.picture {
            let img = aimage::Image { handle: h.clone(), filter_method: aimage::FilterMethod::Linear, rotation: iced::Radians(0.0), border_radius: Default::default(), opacity: 1.0, snap: false };
            renderer.draw_image(img, b, b);
        }
        let st = tree.state.downcast_ref::<State>();
        if let Some((Drag::Marquee, _, start, true)) = st.drag {
            let (x0, y0) = (start.x.min(st.cursor.x).max(b.x), start.y.min(st.cursor.y).max(b.y));
            let (x1, y1) = (start.x.max(st.cursor.x).min(b.x + b.width), start.y.max(st.cursor.y).min(b.y + b.height));
            let a = crate::ui::theme::accent(theme);
            let band = Rectangle { x: x0, y: y0, width: (x1 - x0).max(0.0), height: (y1 - y0).max(0.0) };
            renderer.with_layer(b, |r| {
                r.fill_quad(
                    renderer::Quad { bounds: band, border: Border { color: a, width: 1.0, radius: 0.0.into() }, ..Default::default() },
                    Background::Color(Color { a: 0.12, ..a }),
                );
            });
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &Renderer) -> mouse::Interaction {
        let st = tree.state.downcast_ref::<State>();
        match st.drag {
            Some((Drag::Orbit | Drag::Pan | Drag::Dolly | Drag::Move, ..)) => mouse::Interaction::Grabbing,
            _ if cursor.is_over(layout.bounds()) && self.left != Left::Orbit => mouse::Interaction::Crosshair,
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

#[cfg(test)]
mod tests {
    use super::*;
    use mouse::Button::{Left as L, Middle as M, Right as R};

    #[test]
    fn presets_bind_the_view_as_the_web_does() {
        let none = Modifiers::empty();
        assert_eq!(nav_for(Nav::MagicaVoxel, R, none, false), Some(Drag::Orbit));
        assert_eq!(nav_for(Nav::MagicaVoxel, M, none, false), Some(Drag::Pan));
        assert_eq!(nav_for(Nav::MagicaVoxel, L, none, false), None);
        assert_eq!(nav_for(Nav::MagicaVoxel, L, Modifiers::CTRL, false), Some(Drag::Orbit));
        // a marquee keeps Shift and Ctrl for adding and taking away
        assert_eq!(nav_for(Nav::MagicaVoxel, L, Modifiers::SHIFT, true), None);
        assert_eq!(nav_for(Nav::Blender, M, Modifiers::CTRL, false), Some(Drag::Dolly));
        assert_eq!(nav_for(Nav::Blender, R, none, false), Some(Drag::Pan));
        assert_eq!(nav_for(Nav::Maya, L, Modifiers::ALT, true), Some(Drag::Orbit));
        assert_eq!(nav_for(Nav::Maya, R, Modifiers::ALT, false), Some(Drag::Dolly));
        assert_eq!(Nav::from_key("blender"), Nav::Blender);
        assert_eq!(Nav::from_key("x"), Nav::MagicaVoxel);
    }
}
