//! A pan and zoom surface for large drawings such as the Star Chart.
//!
//! The drawing is cached; it is redrawn only when the view moves or the scene's `revision`
//! changes, so an idle chart costs nothing. Wheel zooms at the pointer, a left drag pans,
//! and a click that did not drag reports the world point under it. Hover reports the
//! scene's `target` under the pointer when it changes, and a `Zoom` command moves the view
//! from outside.

use std::cell::Cell;
use std::time::{Duration, Instant};

use iced::mouse::{self, Cursor};
use iced::widget::canvas::{self, Action, Cache, Event, Frame, Geometry, Program};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

/// What a pan and zoom surface draws, in its own world units.
pub trait Scene<M> {
    /// Draws the whole scene; the view transform is already applied to `frame`.
    fn draw(&self, frame: &mut Frame, theme: &Theme);
    /// Changes whenever `draw` would draw something different.
    fn revision(&self) -> u64;
    /// The part of the world to fit into view at first.
    fn bounds(&self) -> Rectangle;
    fn click(&self, _world: Point) -> Option<M> {
        None
    }
    fn right_click(&self, _world: Point) -> Option<M> {
        None
    }
    /// A second click on the same spot within the double-click time, after `click`.
    fn double_click(&self, _world: Point) -> Option<M> {
        None
    }
    /// What lies under `world`, for hover.
    fn target(&self, _world: Point) -> Option<usize> {
        None
    }
    /// The hovered target changed; `at` is the pointer inside the surface.
    fn hover(&self, _target: Option<usize>, _at: Point) -> Option<M> {
        None
    }
}

/// Moves the view from outside: a new `seq` applies `kind` once.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Zoom {
    pub seq: u64,
    pub kind: ZoomKind,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum ZoomKind {
    /// Multiplies the zoom about the centre.
    By(f32),
    /// Fits `bounds` again.
    #[default]
    Reset,
}

impl Zoom {
    pub fn next(self, kind: ZoomKind) -> Zoom {
        Zoom { seq: self.seq + 1, kind }
    }
}

const DOUBLE_CLICK: Duration = Duration::from_millis(400);

pub struct PanZoom<S> {
    scene: S,
    min_zoom: f32,
    max_zoom: f32,
    zoom: Zoom,
}

pub struct View {
    offset: Cell<Vector>,
    zoom: Cell<f32>,
    fitted: Cell<bool>,
    drag: Option<(Point, Vector)>,
    moved: bool,
    cache: Cache,
    drawn: Cell<Option<(u64, Vector, f32)>>,
    applied: Cell<Option<u64>>,
    hovered: Option<usize>,
    last_click: Option<(Instant, Point)>,
}

impl Default for View {
    fn default() -> Self {
        View { offset: Cell::new(Vector::ZERO), zoom: Cell::new(1.0), fitted: Cell::new(false), drag: None, moved: false, cache: Cache::new(), drawn: Cell::new(None), applied: Cell::new(None), hovered: None, last_click: None }
    }
}

impl View {
    fn to_world(&self, p: Point) -> Point {
        let (o, z) = (self.offset.get(), self.zoom.get());
        Point::new((p.x - o.x) / z, (p.y - o.y) / z)
    }

    fn fit(&self, world: Rectangle, size: Size, min: f32, max: f32) {
        if self.fitted.get() || size.width <= 0.0 || world.width <= 0.0 || world.height <= 0.0 {
            return;
        }
        let z = (size.width / world.width).min(size.height / world.height).clamp(min, max) * 0.95;
        self.zoom.set(z);
        self.offset.set(Vector::new((size.width - world.width * z) / 2.0 - world.x * z, (size.height - world.height * z) / 2.0 - world.y * z));
        self.fitted.set(true);
    }

    fn apply(&self, cmd: Zoom, world: Rectangle, size: Size, min: f32, max: f32) {
        let last = self.applied.replace(Some(cmd.seq));
        if last.is_none_or(|l| l == cmd.seq) {
            return;
        }
        match cmd.kind {
            ZoomKind::Reset => self.fitted.set(false),
            ZoomKind::By(factor) => {
                let zoom = self.zoom.get();
                let new_zoom = (zoom * factor).clamp(min, max);
                let centre = Point::new(size.width / 2.0, size.height / 2.0);
                self.offset.set(zoom_about(self.offset.get(), zoom, centre, new_zoom));
                self.zoom.set(new_zoom);
            }
        }
        self.fit(world, size, min, max);
    }

    fn prepare<M, S: Scene<M>>(&self, p: &PanZoom<S>, size: Size) {
        self.fit(p.scene.bounds(), size, p.min_zoom, p.max_zoom);
        self.apply(p.zoom, p.scene.bounds(), size, p.min_zoom, p.max_zoom);
    }
}

/// Zooming by `factor` about `at` keeps the world point under `at` still.
pub fn zoom_about(offset: Vector, zoom: f32, at: Point, new_zoom: f32) -> Vector {
    let world = Point::new((at.x - offset.x) / zoom, (at.y - offset.y) / zoom);
    Vector::new(at.x - world.x * new_zoom, at.y - world.y * new_zoom)
}

impl<M, S: Scene<M>> Program<M> for PanZoom<S> {
    type State = View;

    fn update(&self, view: &mut View, event: &Event, bounds: Rectangle, cursor: Cursor) -> Option<Action<M>> {
        view.prepare(self, bounds.size());
        let at = cursor.position_in(bounds);
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let at = at?;
                let lines = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 60.0,
                };
                let zoom = view.zoom.get();
                let new_zoom = (zoom * 1.15f32.powf(lines)).clamp(self.min_zoom, self.max_zoom);
                view.offset.set(zoom_about(view.offset.get(), zoom, at, new_zoom));
                view.zoom.set(new_zoom);
                Some(Action::request_redraw().and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = at?;
                view.drag = Some((at, view.offset.get()));
                view.moved = false;
                Some(Action::capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) if view.drag.is_none() => {
                let target = at.and_then(|p| self.scene.target(view.to_world(p)));
                if target == view.hovered {
                    return None;
                }
                view.hovered = target;
                self.scene.hover(target, at.unwrap_or(Point::ORIGIN)).map(Action::publish)
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (start, origin) = view.drag?;
                let now = cursor.position_in(bounds).or_else(|| cursor.position().map(|p| Point::new(p.x - bounds.x, p.y - bounds.y)))?;
                let moved = now - start;
                if moved.x.abs() + moved.y.abs() > 3.0 {
                    view.moved = true;
                }
                view.offset.set(origin + moved);
                if view.moved && view.hovered.take().is_some() {
                    if let Some(m) = self.scene.hover(None, now) {
                        return Some(Action::publish(m).and_capture());
                    }
                }
                Some(Action::request_redraw().and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let (start, _) = view.drag.take()?;
                if view.moved {
                    view.last_click = None;
                    return Some(Action::capture());
                }
                let now = Instant::now();
                let double = view.last_click.is_some_and(|(t, p)| now.duration_since(t) <= DOUBLE_CLICK && (p.x - start.x).abs() + (p.y - start.y).abs() <= 6.0);
                view.last_click = if double { None } else { Some((now, start)) };
                if double {
                    if let Some(m) = self.scene.double_click(view.to_world(start)) {
                        return Some(Action::publish(m).and_capture());
                    }
                }
                match self.scene.click(view.to_world(start)) {
                    Some(m) => Some(Action::publish(m).and_capture()),
                    None => Some(Action::capture()),
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let m = self.scene.right_click(view.to_world(at?))?;
                Some(Action::publish(m).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, view: &View, renderer: &Renderer, theme: &Theme, bounds: Rectangle, _cursor: Cursor) -> Vec<Geometry> {
        view.prepare(self, bounds.size());
        let key = (self.scene.revision(), view.offset.get(), view.zoom.get());
        if view.drawn.get() != Some(key) {
            view.cache.clear();
            view.drawn.set(Some(key));
        }
        let geometry = view.cache.draw(renderer, bounds.size(), |frame| {
            frame.translate(key.1);
            frame.scale(key.2);
            self.scene.draw(frame, theme);
        });
        vec![geometry]
    }

    fn mouse_interaction(&self, view: &View, bounds: Rectangle, cursor: Cursor) -> mouse::Interaction {
        if view.drag.is_some() && view.moved {
            mouse::Interaction::Grabbing
        } else if view.hovered.is_some() && cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}

/// A surface that fills its space and shows `scene`, zoomable between `min_zoom` and `max_zoom`.
pub fn pan_zoom<'a, M: 'a, S: Scene<M> + 'a>(scene: S, min_zoom: f32, max_zoom: f32) -> Element<'a, M> {
    pan_zoom_with(scene, min_zoom, max_zoom, Zoom::default())
}

/// `pan_zoom` that also follows `zoom` commands.
pub fn pan_zoom_with<'a, M: 'a, S: Scene<M> + 'a>(scene: S, min_zoom: f32, max_zoom: f32, zoom: Zoom) -> Element<'a, M> {
    canvas::Canvas::new(PanZoom { scene, min_zoom, max_zoom, zoom }).width(Length::Fill).height(Length::Fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_keeps_the_point_under_the_pointer() {
        let (offset, zoom, at) = (Vector::new(40.0, -10.0), 1.5, Point::new(300.0, 200.0));
        let before = Point::new((at.x - offset.x) / zoom, (at.y - offset.y) / zoom);
        let new = zoom_about(offset, zoom, at, 3.0);
        let after = Point::new((at.x - new.x) / 3.0, (at.y - new.y) / 3.0);
        assert!((before.x - after.x).abs() < 1e-4 && (before.y - after.y).abs() < 1e-4);
    }
}
