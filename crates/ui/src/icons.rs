//! Icons, painted from the SVG paths on the Components and Patch boards, never typed glyphs: the
//! size and baseline of a symbol character change with the font. Each is drawn centred in a rect,
//! scaled from its board viewBox.
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, epaint::CubicBezierShape};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Icon {
    /// Modulation: an LFO or audio band moves it.
    Wave,
    /// Show in Perform: a slider on the clip.
    Fader,
    /// The picker chevron, 8×5.
    Down,
    /// Brings back what was folded down, 8×5.
    Up,
    /// A submenu, 5×8.
    Right,
    Lock,
    Eye,
    /// The eye shut: a 3D tree row switched off.
    Shut,
    /// A 3D source of a shape or a model file: a cube in outline.
    Cube,
    /// A 3D source of words: a T.
    Text,
    /// A 3D source of an extruded SVG: a star in outline.
    Logo,
    /// Stop: a filled square.
    Stop,
    /// Remove.
    Cross,
    /// Add, on a button too narrow for the word.
    Plus,
    /// An effect that is on (filled) or off (ring).
    Dot(bool),
    /// The ⋮⋮ handle a row is dragged by.
    Grip,
    /// The small "playing" triangle.
    Play,
    /// A layer's transition, in its header.
    Swap,
    /// A patch node bypassed: TouchDesigner's bypass flag, an arrow straight through.
    Bypass,
    /// A vote on a Jam tile: a filled arrowhead up (more like this) or down (less).
    Vote(bool),
    /// A Jam tile made a favourite: a filled five-pointed star.
    Star,
    /// Capture's Record: a dot, always red, the one mark every recorder has.
    Record,
    /// Capture's Still: a camera.
    Camera,
    /// A search or filter field: a magnifier.
    Search,
    /// The current choice in a picker's list.
    Check,
    /// A catch worth knowing (a mapping's key that another control takes first): a triangle with a
    /// bar and a dot, in outline.
    Warn,
    /// Open in a window of its own: a box with an arrow leaving its corner.
    Detach,
    /// Program large under the deck: a window with its lower half filled.
    Large,
    /// The patch pane in the whole window: four corners.
    Expand,
    /// File › Open…: a folder.
    Folder,
    /// File › Save: an arrow down into a tray.
    Save,
    /// File › Media manager…: a picture, a hill and a sun.
    Picture,
    /// File › Package show…: a box with its lid.
    Package,
    /// Settings…: a cog.
    Gear,
}

impl Icon {
    /// The board's viewBox, in points.
    fn size(self) -> Vec2 {
        match self {
            Icon::Wave => Vec2::new(12.0, 8.0),
            Icon::Fader => Vec2::new(12.0, 10.0),
            Icon::Down | Icon::Up => Vec2::new(8.0, 5.0),
            Icon::Right => Vec2::new(5.0, 8.0),
            Icon::Lock => Vec2::new(9.0, 11.0),
            Icon::Eye | Icon::Shut => Vec2::new(12.0, 8.0),
            Icon::Cube | Icon::Text => Vec2::new(12.0, 12.0),
            Icon::Logo => Vec2::new(18.0, 17.0),
            Icon::Stop => Vec2::new(7.0, 7.0),
            Icon::Cross | Icon::Plus => Vec2::new(8.0, 8.0),
            Icon::Dot(_) => Vec2::new(8.0, 8.0),
            Icon::Grip => Vec2::new(6.0, 10.0),
            Icon::Play => Vec2::new(6.0, 7.0),
            Icon::Swap => Vec2::new(9.0, 7.0),
            Icon::Bypass => Vec2::new(12.0, 8.0),
            Icon::Vote(_) => Vec2::new(8.0, 7.0),
            Icon::Star => Vec2::new(9.0, 9.0),
            Icon::Record => Vec2::new(8.0, 8.0),
            Icon::Camera => Vec2::new(12.0, 11.0),
            Icon::Search => Vec2::new(10.0, 10.0),
            Icon::Detach | Icon::Large | Icon::Expand | Icon::Folder | Icon::Save | Icon::Picture | Icon::Package | Icon::Gear => {
                Vec2::new(12.0, 12.0)
            }
            Icon::Check => Vec2::new(9.0, 7.0),
            Icon::Warn => Vec2::new(14.0, 14.0),
        }
    }

    pub fn paint(self, painter: &Painter, rect: Rect, colour: Color32) {
        let size = self.size();
        let origin = rect.center() - size / 2.0;
        let at = |x: f32, y: f32| origin + Vec2::new(x, y);
        let line = |width: f32| Stroke::new(width, colour);
        match self {
            Icon::Record => {
                painter.circle_filled(at(4.0, 4.0), 4.0, crate::style::RED);
            }
            Icon::Camera => {
                // a body, its lens, and the bump on top
                painter.rect_stroke(
                    Rect::from_min_size(at(0.6, 2.6), Vec2::new(10.8, 7.8)),
                    0.0,
                    line(1.2),
                    eframe::egui::StrokeKind::Inside,
                );
                painter.circle_stroke(at(6.0, 6.5), 2.0, line(1.2));
                painter.add(Shape::line(vec![at(3.5, 2.6), at(4.5, 0.6), at(7.5, 0.6), at(8.5, 2.6)], line(1.2)));
            }
            Icon::Check => {
                painter.add(Shape::line(vec![at(1.0, 3.7), at(3.7, 6.3), at(8.3, 1.0)], line(1.4)));
            }
            Icon::Warn => {
                // M7 1.5L13 12.5H1z  M7 5.5v3.2  M7 10.2v.6
                painter.add(Shape::closed_line(vec![at(7.0, 1.5), at(13.0, 12.5), at(1.0, 12.5)], line(1.3)));
                painter.line_segment([at(7.0, 5.5), at(7.0, 8.7)], line(1.3));
                painter.line_segment([at(7.0, 10.2), at(7.0, 10.8)], line(1.3));
            }
            Icon::Detach => {
                // M7 1h4v4  M11 1L6 6  M9 7v4H1V3h4
                painter.add(Shape::line(vec![at(7.0, 1.0), at(11.0, 1.0), at(11.0, 5.0)], line(1.2)));
                painter.line_segment([at(11.0, 1.0), at(6.0, 6.0)], line(1.2));
                painter.add(Shape::line(vec![at(9.0, 7.0), at(9.0, 11.0), at(1.0, 11.0), at(1.0, 3.0), at(5.0, 3.0)], line(1.2)));
            }
            Icon::Large => {
                let window = Rect::from_min_max(at(1.5, 2.0), at(10.5, 10.0));
                painter.rect_stroke(window, 0.0, line(1.2), eframe::egui::StrokeKind::Middle);
                painter.rect_filled(window.with_min_y(at(0.0, 6.0).y), 0.0, colour);
            }
            Icon::Expand => {
                for (x, y) in [(1.0, 1.0), (11.0, 1.0), (11.0, 11.0), (1.0, 11.0)] {
                    let inward = |from: f32| if from < 6.0 { from + 3.0 } else { from - 3.0 };
                    painter.add(Shape::line(vec![at(inward(x), y), at(x, y), at(x, inward(y))], line(1.2)));
                }
            }
            Icon::Folder => {
                let outline = [(1.0, 2.0), (4.5, 2.0), (5.8, 3.6), (11.0, 3.6), (11.0, 10.4), (1.0, 10.4)];
                painter.add(Shape::closed_line(outline.iter().map(|(x, y)| at(*x, *y)).collect(), line(1.2)));
            }
            Icon::Save => {
                painter.line_segment([at(6.0, 1.0), at(6.0, 7.5)], line(1.2));
                painter.add(Shape::line(vec![at(3.3, 4.9), at(6.0, 7.6), at(8.7, 4.9)], line(1.2)));
                painter.add(Shape::line(vec![at(1.0, 7.5), at(1.0, 11.0), at(11.0, 11.0), at(11.0, 7.5)], line(1.2)));
            }
            Icon::Picture => {
                painter.rect_stroke(
                    Rect::from_min_size(at(0.6, 1.6), Vec2::new(10.8, 8.8)),
                    0.0,
                    line(1.2),
                    eframe::egui::StrokeKind::Inside,
                );
                painter.add(Shape::line(vec![at(1.2, 9.0), at(4.5, 5.6), at(7.0, 8.0), at(8.5, 6.6), at(10.8, 8.8)], line(1.2)));
                painter.circle_filled(at(8.3, 4.2), 1.1, colour);
            }
            Icon::Package => {
                painter.rect_stroke(
                    Rect::from_min_size(at(0.6, 1.4), Vec2::new(10.8, 3.0)),
                    0.0,
                    line(1.2),
                    eframe::egui::StrokeKind::Inside,
                );
                painter.add(Shape::line(vec![at(1.6, 4.4), at(1.6, 10.6), at(10.4, 10.6), at(10.4, 4.4)], line(1.2)));
                painter.line_segment([at(4.5, 6.8), at(7.5, 6.8)], line(1.2));
            }
            Icon::Gear => {
                painter.circle_stroke(at(6.0, 6.0), 3.4, line(1.2));
                painter.circle_stroke(at(6.0, 6.0), 1.4, line(1.2));
                for tooth in 0..8 {
                    let angle = std::f32::consts::TAU * tooth as f32 / 8.0;
                    let (sin, cos) = angle.sin_cos();
                    painter.line_segment([at(6.0 + 3.4 * cos, 6.0 + 3.4 * sin), at(6.0 + 5.4 * cos, 6.0 + 5.4 * sin)], line(1.6));
                }
            }
            Icon::Search => {
                painter.circle_stroke(at(4.3, 4.3), 3.2, line(1.1));
                painter.line_segment([at(6.7, 6.7), at(9.2, 9.2)], line(1.1));
            }
            Icon::Wave => {
                // M1 4C2.5 0 4 0 6 4S9.5 8 11 4
                for points in
                    [[at(1.0, 4.0), at(2.5, 0.0), at(4.0, 0.0), at(6.0, 4.0)], [at(6.0, 4.0), at(8.0, 8.0), at(9.5, 8.0), at(11.0, 4.0)]]
                {
                    painter.add(CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, line(1.5)));
                }
            }
            Icon::Fader => {
                painter.line_segment([at(1.0, 5.0), at(11.0, 5.0)], line(1.5));
                painter.rect_filled(Rect::from_min_size(at(6.0, 1.5), Vec2::new(3.0, 7.0)), 0.0, colour);
            }
            Icon::Down => {
                painter.add(Shape::line(vec![at(1.0, 1.0), at(4.0, 4.0), at(7.0, 1.0)], line(1.5)));
            }
            Icon::Up => {
                painter.add(Shape::line(vec![at(1.0, 4.0), at(4.0, 1.0), at(7.0, 4.0)], line(1.5)));
            }
            Icon::Right => {
                painter.add(Shape::line(vec![at(1.0, 1.0), at(4.0, 4.0), at(1.0, 7.0)], line(1.5)));
            }
            Icon::Lock => {
                painter.rect_filled(Rect::from_min_size(at(0.75, 4.75), Vec2::new(7.5, 5.5)), 0.0, colour);
                // the shackle: up from the body, a half circle of radius 2, back down
                let mut shackle = vec![at(2.5, 4.75), at(2.5, 3.0)];
                shackle.extend((0..=8).map(|step| {
                    let angle = std::f32::consts::PI * (1.0 - step as f32 / 8.0);
                    at(4.5 + 2.0 * angle.cos(), 3.0 - 2.0 * angle.sin())
                }));
                shackle.push(at(6.5, 4.75));
                painter.add(Shape::line(shackle, line(1.3)));
            }
            Icon::Eye => {
                // an almond of two curves, and the pupil
                let upper = CubicBezierShape::from_points_stroke(
                    [at(1.0, 4.0), at(2.5, 1.8), at(4.2, 0.8), at(6.0, 0.8)],
                    false,
                    Color32::TRANSPARENT,
                    line(1.2),
                );
                let upper2 = CubicBezierShape::from_points_stroke(
                    [at(6.0, 0.8), at(7.8, 0.8), at(9.5, 1.8), at(11.0, 4.0)],
                    false,
                    Color32::TRANSPARENT,
                    line(1.2),
                );
                let lower = CubicBezierShape::from_points_stroke(
                    [at(11.0, 4.0), at(9.5, 6.2), at(7.8, 7.2), at(6.0, 7.2)],
                    false,
                    Color32::TRANSPARENT,
                    line(1.2),
                );
                let lower2 = CubicBezierShape::from_points_stroke(
                    [at(6.0, 7.2), at(4.2, 7.2), at(2.5, 6.2), at(1.0, 4.0)],
                    false,
                    Color32::TRANSPARENT,
                    line(1.2),
                );
                for curve in [upper, upper2, lower, lower2] {
                    painter.add(curve);
                }
                painter.circle_filled(at(6.0, 4.0), 1.5, colour);
            }
            Icon::Shut => {
                // the lower lid and three lashes
                let lid = CubicBezierShape::from_points_stroke(
                    [at(1.0, 2.5), at(2.5, 4.7), at(4.2, 5.7), at(6.0, 5.7)],
                    false,
                    Color32::TRANSPARENT,
                    line(1.2),
                );
                let lid2 = CubicBezierShape::from_points_stroke(
                    [at(6.0, 5.7), at(7.8, 5.7), at(9.5, 4.7), at(11.0, 2.5)],
                    false,
                    Color32::TRANSPARENT,
                    line(1.2),
                );
                painter.add(lid);
                painter.add(lid2);
                for (from, to) in [((3.0, 5.2), (2.2, 6.8)), ((6.0, 5.7), (6.0, 7.5)), ((9.0, 5.2), (9.8, 6.8))] {
                    painter.line_segment([at(from.0, from.1), at(to.0, to.1)], line(1.2));
                }
            }
            Icon::Cube => {
                // M6 1l5 2.5v5L6 11 1 8.5v-5zM1 3.5L6 6l5-2.5M6 6v5
                let outline = [(6.0, 1.0), (11.0, 3.5), (11.0, 8.5), (6.0, 11.0), (1.0, 8.5), (1.0, 3.5)];
                painter.add(Shape::closed_line(outline.iter().map(|(x, y)| at(*x, *y)).collect(), line(1.2)));
                painter.add(Shape::line(vec![at(1.0, 3.5), at(6.0, 6.0), at(11.0, 3.5)], line(1.2)));
                painter.line_segment([at(6.0, 6.0), at(6.0, 11.0)], line(1.2));
            }
            Icon::Text => {
                painter.add(Shape::line(vec![at(2.0, 3.0), at(2.0, 1.5), at(10.0, 1.5), at(10.0, 3.0)], line(1.5)));
                painter.line_segment([at(6.0, 1.5), at(6.0, 10.5)], line(1.5));
                painter.line_segment([at(4.0, 10.5), at(8.0, 10.5)], line(1.5));
            }
            Icon::Logo => {
                let point = |n: usize| {
                    let angle = std::f32::consts::TAU * n as f32 / 10.0 - std::f32::consts::FRAC_PI_2;
                    let reach = if n.is_multiple_of(2) { 8.5 } else { 3.6 };
                    at(9.0 + reach * angle.cos(), 9.0 + reach * angle.sin())
                };
                painter.add(Shape::closed_line((0..10).map(point).collect(), line(1.2)));
            }
            Icon::Stop => {
                painter.rect_filled(Rect::from_min_size(origin, size), 0.0, colour);
            }
            Icon::Cross => {
                painter.line_segment([at(1.0, 1.0), at(7.0, 7.0)], line(1.5));
                painter.line_segment([at(7.0, 1.0), at(1.0, 7.0)], line(1.5));
            }
            Icon::Plus => {
                painter.line_segment([at(4.0, 0.0), at(4.0, 8.0)], line(1.5));
                painter.line_segment([at(0.0, 4.0), at(8.0, 4.0)], line(1.5));
            }
            Icon::Dot(true) => {
                painter.circle_filled(at(4.0, 4.0), 3.5, colour);
            }
            Icon::Dot(false) => {
                painter.circle_stroke(at(4.0, 4.0), 3.0, line(1.2));
            }
            Icon::Grip => {
                for (x, y) in [(1.0, 1.0), (5.0, 1.0), (1.0, 5.0), (5.0, 5.0), (1.0, 9.0), (5.0, 9.0)] {
                    painter.circle_filled(at(x, y), 0.9, colour);
                }
            }
            Icon::Play => {
                painter.add(Shape::convex_polygon(vec![at(0.5, 0.0), at(6.0, 3.5), at(0.5, 7.0)], colour, Stroke::NONE));
            }
            Icon::Swap => {
                // ⇄: an arrow right over an arrow left (Inter has no glyph for it)
                painter.line_segment([at(0.5, 1.5), at(8.5, 1.5)], line(1.0));
                painter.line_segment([at(6.5, 0.0), at(8.5, 1.5)], line(1.0));
                painter.line_segment([at(0.5, 5.5), at(8.5, 5.5)], line(1.0));
                painter.line_segment([at(2.5, 7.0), at(0.5, 5.5)], line(1.0));
            }
            Icon::Vote(up) => {
                let (tip, foot) = if up { (0.5, 6.5) } else { (6.5, 0.5) };
                painter.add(Shape::convex_polygon(vec![at(4.0, tip), at(8.0, foot), at(0.0, foot)], colour, Stroke::NONE));
            }
            Icon::Star => {
                // a star is not convex: the inner pentagon and a triangle per point
                let point = |turn: f32, reach: f32| {
                    let angle = std::f32::consts::TAU * turn / 10.0 - std::f32::consts::FRAC_PI_2;
                    at(4.5 + reach * angle.cos(), 4.8 + reach * angle.sin())
                };
                let inner: Vec<Pos2> = (0..5).map(|n| point((2 * n + 1) as f32, 1.9)).collect();
                painter.add(Shape::convex_polygon(inner.clone(), colour, Stroke::NONE));
                for n in 0..5 {
                    let tip = point((2 * n) as f32, 4.7);
                    painter.add(Shape::convex_polygon(vec![tip, inner[n], inner[(n + 4) % 5]], colour, Stroke::NONE));
                }
            }
            Icon::Bypass => {
                painter.line_segment([at(0.5, 4.0), at(10.5, 4.0)], line(1.2));
                painter.add(Shape::convex_polygon(vec![at(7.0, 0.5), at(11.5, 4.0), at(7.0, 7.5)], colour, Stroke::NONE));
            }
        }
    }
}

/// The chevron of a picker, its right edge at `right`, vertically centred on `y`.
pub fn chevron(painter: &Painter, right: f32, y: f32, colour: Color32) {
    Icon::Down.paint(painter, Rect::from_center_size(Pos2::new(right - 4.0, y), Vec2::new(8.0, 5.0)), colour);
}
