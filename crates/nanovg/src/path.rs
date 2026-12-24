// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! Paths, and the triangles that fill or stroke them with smooth edges.

use alloc::vec::Vec;
use core::f32::consts::PI;
use core::ops::Range;

use bytemuck::{Pod, Zeroable};
use libm::{acosf, atan2f, ceilf, cosf, fabsf, sinf, sqrtf};

/// Points that are farther out than this many times the width of the line get no pointed corner,
/// when shapes are filled.
const FILL_MITER_LIMIT: f32 = 2.4;

/// A corner of a triangle.
#[doc(alias = "NVGvertex")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
#[repr(C)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    /// For shapes, how far the vertex is from one side of the line to the other. The middle is 0.5.
    pub u: f32,
    /// For shapes, how far the vertex is from the end of the line, up to 1.
    pub v: f32,
}

impl Vertex {
    pub(crate) const fn new(x: f32, y: f32, u: f32, v: f32) -> Self {
        Self { x, y, u, v }
    }
}

/// The vertices of one line of a path.
#[doc(alias("NVGpath", "DKNVGpath"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contour {
    /// A triangle fan. Empty for strokes.
    pub fill: Range<u32>,
    /// A triangle strip: the smooth edge around the fan, or the stroke.
    pub stroke: Range<u32>,
}

/// The direction of a closed line.
#[doc(alias("NVGwinding", "NVGsolidity"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Winding {
    /// Counterclockwise, for solid shapes.
    #[default]
    #[doc(alias = "NVG_CCW")]
    Ccw = 1,
    /// Clockwise, for holes.
    #[doc(alias = "NVG_CW")]
    Cw = 2,
}

impl Winding {
    #[doc(alias = "NVG_SOLID")]
    pub const SOLID: Self = Self::Ccw;
    #[doc(alias = "NVG_HOLE")]
    pub const HOLE: Self = Self::Cw;
}

/// The ends of a stroke.
#[doc(alias = "NVGlineCap")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineCap {
    /// The stroke ends at the last point.
    #[default]
    #[doc(alias = "NVG_BUTT")]
    Butt = 0,
    #[doc(alias = "NVG_ROUND")]
    Round = 1,
    /// The stroke goes on for half of its width.
    #[doc(alias = "NVG_SQUARE")]
    Square = 2,
}

/// The corners of a stroke.
#[doc(alias = "NVGlineCap")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineJoin {
    #[doc(alias = "NVG_ROUND")]
    Round = 1,
    /// The corner is cut off.
    #[doc(alias = "NVG_BEVEL")]
    Bevel = 3,
    /// The corner is pointed, up to the miter limit.
    #[default]
    #[doc(alias = "NVG_MITER")]
    Miter = 4,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Command {
    MoveTo([f32; 2]),
    LineTo([f32; 2]),
    BezierTo([[f32; 2]; 3]),
    Close,
    Winding(Winding),
}

#[derive(Clone, Copy, Debug, Default)]
struct Point {
    x: f32,
    y: f32,
    /// The direction to the next point.
    dx: f32,
    dy: f32,
    /// The distance to the next point.
    length: f32,
    /// Where the edge moves to when the line gets thicker.
    dmx: f32,
    dmy: f32,
    is_corner: bool,
    is_left_turn: bool,
    is_beveled: bool,
    is_inner_bevel: bool,
}

#[derive(Clone, Debug, Default)]
struct Line {
    points: Range<usize>,
    is_closed: bool,
    winding: Winding,
    is_convex: bool,
}

/// Where the triangles go.
pub(crate) struct Output<'a> {
    pub vertices: &'a mut Vec<Vertex>,
    pub contours: &'a mut Vec<Contour>,
}

/// How to draw a stroke. `width` is half of the whole width.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StrokeStyle {
    pub width: f32,
    pub cap: LineCap,
    pub join: LineJoin,
    pub miter_limit: f32,
}

/// How exact the lines are, in pixels of the drawing.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Precision {
    /// Between a curve and the lines that stand for it.
    pub tessellation: f32,
    /// Points that are closer are the same.
    pub distance: f32,
    /// The width of the smooth edge.
    pub fringe: f32,
}

impl Precision {
    pub fn new(pixel_ratio: f32) -> Self {
        Self {
            tessellation: 0.25 / pixel_ratio,
            distance: 0.01 / pixel_ratio,
            fringe: 1.0 / pixel_ratio,
        }
    }
}

/// A path as lines between points. It keeps its memory from one path to the next.
#[derive(Clone, Debug)]
pub(crate) struct PathCache {
    pub precision: Precision,
    points: Vec<Point>,
    lines: Vec<Line>,
    /// Left, top, right and bottom.
    bounds: [f32; 4],
}

impl PathCache {
    pub fn new() -> Self {
        Self {
            precision: Precision::new(1.0),
            points: Vec::new(),
            lines: Vec::new(),
            bounds: [0.0; 4],
        }
    }

    pub fn clear(&mut self) {
        self.points.clear();
        self.lines.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn bounds(&self) -> [f32; 4] {
        self.bounds
    }

    fn add_point(&mut self, [x, y]: [f32; 2], is_corner: bool) {
        let Some(line) = self.lines.last_mut() else {
            return;
        };
        if let Some(last) = self.points[line.points.start..].last_mut()
            && are_equal([last.x, last.y], [x, y], self.precision.distance)
        {
            last.is_corner |= is_corner;
            return;
        }
        self.points.push(Point {
            x,
            y,
            is_corner,
            ..Point::default()
        });
        line.points.end = self.points.len();
    }

    /// Turns a path into lines, if that was not done before.
    pub fn flatten(&mut self, commands: &[Command]) {
        if !self.lines.is_empty() {
            return;
        }
        for command in commands {
            match *command {
                Command::MoveTo(to) => {
                    let start = self.points.len();
                    self.lines.push(Line {
                        points: start..start,
                        ..Line::default()
                    });
                    self.add_point(to, true);
                }
                Command::LineTo(to) => self.add_point(to, true),
                Command::BezierTo([control1, control2, to]) => {
                    if let Some(&Point { x, y, .. }) = self.points.last() {
                        self.add_bezier([[x, y], control1, control2, to], 0, true);
                    }
                }
                Command::Close => {
                    if let Some(line) = self.lines.last_mut() {
                        line.is_closed = true;
                    }
                }
                Command::Winding(winding) => {
                    if let Some(line) = self.lines.last_mut() {
                        line.winding = winding;
                    }
                }
            }
        }
        self.measure();
    }

    fn add_bezier(&mut self, curve: [[f32; 2]; 4], level: u32, is_corner: bool) {
        if level > 10 {
            return;
        }
        let [[x1, y1], [x2, y2], [x3, y3], [x4, y4]] = curve;
        let (dx, dy) = (x4 - x1, y4 - y1);
        let d2 = fabsf((x2 - x4) * dy - (y2 - y4) * dx);
        let d3 = fabsf((x3 - x4) * dy - (y3 - y4) * dx);
        if (d2 + d3) * (d2 + d3) < self.precision.tessellation * (dx * dx + dy * dy) {
            self.add_point([x4, y4], is_corner);
            return;
        }

        let middle = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let [p1, p2, p3, p4] = curve;
        let (p12, p23, p34) = (middle(p1, p2), middle(p2, p3), middle(p3, p4));
        let (p123, p234) = (middle(p12, p23), middle(p23, p34));
        let p1234 = middle(p123, p234);
        self.add_bezier([p1, p12, p123, p1234], level + 1, false);
        self.add_bezier([p1234, p234, p34, p4], level + 1, is_corner);
    }

    /// Calculates the directions between the points, and the area that all lines cover.
    fn measure(&mut self) {
        let mut bounds = [1e6f32, 1e6, -1e6, -1e6];
        for line in &mut self.lines {
            let points = &self.points[line.points.clone()];
            if let (Some(first), Some(last)) = (points.first(), points.last())
                && are_equal(
                    [last.x, last.y],
                    [first.x, first.y],
                    self.precision.distance,
                )
            {
                line.points.end -= 1;
                line.is_closed = true;
            }
            let points = &mut self.points[line.points.clone()];
            if points.len() > 2 {
                let area = area(points);
                let is_wrong = match line.winding {
                    Winding::Ccw => area < 0.0,
                    Winding::Cw => area > 0.0,
                };
                if is_wrong {
                    points.reverse();
                }
            }
            for index in 0..points.len() {
                let next = points[(index + 1) % points.len()];
                let point = &mut points[index];
                point.dx = next.x - point.x;
                point.dy = next.y - point.y;
                point.length = normalize(&mut point.dx, &mut point.dy);
                bounds = [
                    bounds[0].min(point.x),
                    bounds[1].min(point.y),
                    bounds[2].max(point.x),
                    bounds[3].max(point.y),
                ];
            }
        }
        self.bounds = bounds;
    }

    /// Calculates how the edges turn at every point.
    fn calculate_joins(&mut self, width: f32, join: LineJoin, miter_limit: f32) {
        let inverse_width = if width > 0.0 { 1.0 / width } else { 0.0 };
        for line in &mut self.lines {
            let points = &mut self.points[line.points.clone()];
            let mut previous = points.last().copied().unwrap_or_default();
            let mut left_turns = 0;
            for point in points.iter_mut() {
                point.dmx = (previous.dy + point.dy) * 0.5;
                point.dmy = (-previous.dx + -point.dx) * 0.5;
                let square = point.dmx * point.dmx + point.dmy * point.dmy;
                if square > 0.000_001 {
                    let scale = (1.0 / square).min(600.0);
                    point.dmx *= scale;
                    point.dmy *= scale;
                }
                point.is_left_turn = point.dx * previous.dy - previous.dx * point.dy > 0.0;
                left_turns += usize::from(point.is_left_turn);

                let limit = (previous.length.min(point.length) * inverse_width).max(1.01);
                point.is_inner_bevel = square * limit * limit < 1.0;
                point.is_beveled = point.is_corner
                    && (square * miter_limit * miter_limit < 1.0 || join != LineJoin::Miter);
                previous = *point;
            }
            line.is_convex = left_turns == points.len();
        }
    }

    /// Fills the path. Without `is_smooth`, the edge has no triangles of its own.
    ///
    /// Returns whether the path is one convex line, which can be drawn without a stencil.
    pub fn fill(&mut self, is_smooth: bool, output: &mut Output<'_>) -> bool {
        let fringe = self.precision.fringe;
        let width = if is_smooth { fringe } else { 0.0 };
        self.calculate_joins(width, LineJoin::Miter, FILL_MITER_LIMIT);
        let is_convex = matches!(self.lines.as_slice(), [line] if line.is_convex);
        for line in &self.lines {
            let points = &self.points[line.points.clone()];
            let start = output.vertices.len() as u32;
            if is_smooth {
                add_inside(points, 0.5 * fringe, output.vertices);
                let middle = output.vertices.len() as u32;
                add_fringe(points, fringe, is_convex, output.vertices);
                output.contours.push(Contour {
                    fill: start..middle,
                    stroke: middle..output.vertices.len() as u32,
                });
            } else {
                let vertices = points.iter().map(|at| Vertex::new(at.x, at.y, 0.5, 1.0));
                output.vertices.extend(vertices);
                let end = output.vertices.len() as u32;
                output.contours.push(Contour {
                    fill: start..end,
                    stroke: end..end,
                });
            }
        }
        is_convex
    }

    /// Strokes the path. Without `is_smooth`, the edges are sharp.
    pub fn stroke(&mut self, style: &StrokeStyle, is_smooth: bool, output: &mut Output<'_>) {
        // One gradient from the left to the right side. Its middle is opaque.
        let (fringe, sides) = if is_smooth {
            (self.precision.fringe, [0.0, 1.0])
        } else {
            (0.0, [0.5, 0.5])
        };
        let pen = Pen {
            width: style.width + fringe * 0.5,
            fringe,
            sides,
            divisions: curve_divisions(style.width, PI, self.precision.tessellation),
        };
        self.calculate_joins(pen.width, style.join, style.miter_limit);
        for line in &self.lines {
            let points = &self.points[line.points.clone()];
            let start = output.vertices.len() as u32;
            match points {
                [first, second, ..] if !line.is_closed => {
                    pen.start(first, second, style.cap, output.vertices);
                    for pair in points[..points.len() - 1].windows(2) {
                        pen.join(&pair[0], &pair[1], style.join, output.vertices);
                    }
                    let [.., previous, last] = points else {
                        unreachable!("there are two points or more");
                    };
                    pen.end(previous, last, style.cap, output.vertices);
                }
                _ => {
                    for (previous, point) in pairs(points) {
                        pen.join(previous, point, style.join, output.vertices);
                    }
                    close_strip(start, sides, output.vertices);
                }
            }
            let end = output.vertices.len() as u32;
            output.contours.push(Contour {
                fill: start..start,
                stroke: start..end,
            });
        }
    }
}

pub(crate) fn are_equal([x1, y1]: [f32; 2], [x2, y2]: [f32; 2], tolerance: f32) -> bool {
    let (dx, dy) = (x2 - x1, y2 - y1);
    dx * dx + dy * dy < tolerance * tolerance
}

pub(crate) fn normalize(x: &mut f32, y: &mut f32) -> f32 {
    let length = sqrtf(*x * *x + *y * *y);
    if length > 1e-6 {
        let inverse = 1.0 / length;
        *x *= inverse;
        *y *= inverse;
    }
    length
}

fn area(points: &[Point]) -> f32 {
    let first = points[0];
    let triangles = points[1..].windows(2).map(|pair| {
        let (abx, aby) = (pair[0].x - first.x, pair[0].y - first.y);
        let (acx, acy) = (pair[1].x - first.x, pair[1].y - first.y);
        acx * aby - abx * acy
    });
    triangles.fold(0.0, |sum, triangle| sum + triangle) * 0.5
}

/// Into how many lines a part of a circle has to be split.
fn curve_divisions(radius: f32, arc: f32, tolerance: f32) -> u32 {
    let angle = acosf(radius / (radius + tolerance)) * 2.0;
    (ceilf(arc / angle) as u32).max(2)
}

/// Every point of a closed line with the one before.
fn pairs(points: &[Point]) -> impl Iterator<Item = (&Point, &Point)> {
    points.last().into_iter().chain(points).zip(points)
}

/// Ends the strip of a closed line where it started.
fn close_strip(start: u32, [left, right]: [f32; 2], vertices: &mut Vec<Vertex>) {
    if let &[first, second, ..] = &vertices[start as usize..] {
        vertices.extend([
            Vertex::new(first.x, first.y, left, 1.0),
            Vertex::new(second.x, second.y, right, 1.0),
        ]);
    }
}

/// The area inside of a line, up to the opaque side of the smooth edge.
fn add_inside(points: &[Point], inset: f32, vertices: &mut Vec<Vertex>) {
    for (previous, point) in pairs(points) {
        let mut add = |dx: f32, dy: f32| {
            let (x, y) = (point.x + dx * inset, point.y + dy * inset);
            vertices.push(Vertex::new(x, y, 0.5, 1.0));
        };
        if point.is_beveled && !point.is_left_turn {
            add(previous.dy, -previous.dx);
            add(point.dy, -point.dx);
        } else {
            add(point.dmx, point.dmy);
        }
    }
}

/// The smooth edge around a filled line.
fn add_fringe(points: &[Point], fringe: f32, is_convex: bool, vertices: &mut Vec<Vertex>) {
    let half = 0.5 * fringe;
    // Half of the edge is enough around convex shapes, which need no stencil: it starts at the
    // vertices of the inside, where the shape is opaque.
    let left = if is_convex {
        Side {
            width: half,
            u: 0.5,
        }
    } else {
        Side {
            width: fringe + half,
            u: 0.0,
        }
    };
    let right = Side {
        width: fringe - half,
        u: 1.0,
    };
    let start = vertices.len() as u32;
    for (previous, point) in pairs(points) {
        if point.is_beveled || point.is_inner_bevel {
            bevel_join(previous, point, left, right, vertices);
        } else {
            miter_join(point, left, right, vertices);
        }
    }
    close_strip(start, [left.u, right.u], vertices);
}

/// One side of a strip: its distance from the line, and the first texture coordinate there.
#[derive(Clone, Copy, Debug)]
struct Side {
    width: f32,
    u: f32,
}

fn miter_join(point: &Point, left: Side, right: Side, vertices: &mut Vec<Vertex>) {
    let (dx, dy) = (point.dmx, point.dmy);
    vertices.extend([
        Vertex::new(
            point.x + dx * left.width,
            point.y + dy * left.width,
            left.u,
            1.0,
        ),
        Vertex::new(
            point.x - dx * right.width,
            point.y - dy * right.width,
            right.u,
            1.0,
        ),
    ]);
}

/// The inner side of a corner: one point, or one for each of the lines.
fn choose_bevel(previous: &Point, point: &Point, width: f32) -> [[f32; 2]; 2] {
    if point.is_inner_bevel {
        [
            [point.x + previous.dy * width, point.y - previous.dx * width],
            [point.x + point.dy * width, point.y - point.dx * width],
        ]
    } else {
        [[point.x + point.dmx * width, point.y + point.dmy * width]; 2]
    }
}

fn bevel_join(
    previous: &Point,
    point: &Point,
    left: Side,
    right: Side,
    vertices: &mut Vec<Vertex>,
) {
    let (dlx0, dly0) = (previous.dy, -previous.dx);
    let (dlx1, dly1) = (point.dy, -point.dx);
    let at = |[x, y]: [f32; 2], u: f32| Vertex::new(x, y, u, 1.0);
    let center = at([point.x, point.y], 0.5);

    if point.is_left_turn {
        let [inner0, inner1] =
            choose_bevel(previous, point, left.width).map(|inner| at(inner, left.u));
        let outer = |x: f32, y: f32| {
            let (x, y) = (point.x - x * right.width, point.y - y * right.width);
            at([x, y], right.u)
        };
        let (outer0, outer1) = (outer(dlx0, dly0), outer(dlx1, dly1));
        vertices.extend([inner0, outer0]);
        if point.is_beveled {
            vertices.extend([inner0, outer0, inner1, outer1]);
        } else {
            let miter = outer(point.dmx, point.dmy);
            vertices.extend([center, outer0, miter, miter, center, outer1]);
        }
        vertices.extend([inner1, outer1]);
    } else {
        let [inner0, inner1] =
            choose_bevel(previous, point, -right.width).map(|inner| at(inner, right.u));
        let outer = |x: f32, y: f32| {
            let (x, y) = (point.x + x * left.width, point.y + y * left.width);
            at([x, y], left.u)
        };
        let (outer0, outer1) = (outer(dlx0, dly0), outer(dlx1, dly1));
        vertices.extend([outer0, inner0]);
        if point.is_beveled {
            vertices.extend([outer0, inner0, outer1, inner1]);
        } else {
            let miter = outer(point.dmx, point.dmy);
            vertices.extend([outer0, center, miter, miter, outer1, center]);
        }
        vertices.extend([outer1, inner1]);
    }
}

/// Draws strokes.
#[derive(Clone, Copy, Debug)]
struct Pen {
    /// Half of the width, with half of the smooth edge.
    width: f32,
    fringe: f32,
    /// The first texture coordinate at the left and at the right side.
    sides: [f32; 2],
    /// Of half of a circle.
    divisions: u32,
}

impl Pen {
    fn join(&self, previous: &Point, point: &Point, join: LineJoin, vertices: &mut Vec<Vertex>) {
        let [left, right] = self.sides.map(|u| Side {
            width: self.width,
            u,
        });
        if !point.is_beveled && !point.is_inner_bevel {
            miter_join(point, left, right, vertices);
        } else if join == LineJoin::Round {
            self.round_join(previous, point, vertices);
        } else {
            bevel_join(previous, point, left, right, vertices);
        }
    }

    fn round_join(&self, previous: &Point, point: &Point, vertices: &mut Vec<Vertex>) {
        let [left, right] = self.sides;
        let width = self.width;
        let (dlx0, dly0) = (previous.dy, -previous.dx);
        let (dlx1, dly1) = (point.dy, -point.dx);
        let at = |[x, y]: [f32; 2], u: f32| Vertex::new(x, y, u, 1.0);
        let center = at([point.x, point.y], 0.5);
        let steps = |angle: f32| {
            let steps = ceilf(angle / PI * self.divisions as f32) as i32;
            steps.clamp(2, self.divisions as i32)
        };
        let on_circle = |step: i32, steps: i32, from: f32, to: f32| {
            let part = step as f32 / (steps - 1) as f32;
            let angle = from + part * (to - from);
            [point.x + cosf(angle) * width, point.y + sinf(angle) * width]
        };

        if point.is_left_turn {
            let [inner0, inner1] = choose_bevel(previous, point, width);
            let from = atan2f(-dly0, -dlx0);
            let mut to = atan2f(-dly1, -dlx1);
            if to > from {
                to -= PI * 2.0;
            }
            vertices.extend([
                at(inner0, left),
                at([point.x - dlx0 * width, point.y - dly0 * width], right),
            ]);
            let steps = steps(from - to);
            vertices.extend(
                (0..steps).flat_map(|step| [center, at(on_circle(step, steps, from, to), right)]),
            );
            vertices.extend([
                at(inner1, left),
                at([point.x - dlx1 * width, point.y - dly1 * width], right),
            ]);
        } else {
            let [inner0, inner1] = choose_bevel(previous, point, -width);
            let from = atan2f(dly0, dlx0);
            let mut to = atan2f(dly1, dlx1);
            if to < from {
                to += PI * 2.0;
            }
            vertices.extend([
                at([point.x + dlx0 * width, point.y + dly0 * width], left),
                at(inner0, right),
            ]);
            let steps = steps(to - from);
            vertices.extend(
                (0..steps).flat_map(|step| [at(on_circle(step, steps, from, to), left), center]),
            );
            vertices.extend([
                at([point.x + dlx1 * width, point.y + dly1 * width], left),
                at(inner1, right),
            ]);
        }
    }

    /// The two sides of the line at a point, and the fade out if `v` is 0.
    fn edge(&self, [x, y]: [f32; 2], [dx, dy]: [f32; 2], v: f32) -> [Vertex; 2] {
        let (dlx, dly) = (dy * self.width, -dx * self.width);
        let [left, right] = self.sides;
        [
            Vertex::new(x + dlx, y + dly, left, v),
            Vertex::new(x - dlx, y - dly, right, v),
        ]
    }

    /// How far the line goes on after its last point. A round end is made in another way.
    fn extension(&self, cap: LineCap) -> Option<f32> {
        match cap {
            LineCap::Butt => Some(-self.fringe * 0.5),
            LineCap::Square => Some(self.width - self.fringe),
            LineCap::Round => None,
        }
    }

    /// Half of a circle. `sign` is the direction in which it goes on.
    fn half_circle(
        &self,
        point: &Point,
        [dx, dy]: [f32; 2],
        sign: f32,
    ) -> impl Iterator<Item = [Vertex; 2]> {
        let (x, y, width) = (point.x, point.y, self.width);
        let (dlx, dly) = (dy, -dx);
        let (left, divisions) = (self.sides[0], self.divisions);
        (0..divisions).map(move |step| {
            let angle = step as f32 / (divisions - 1) as f32 * PI;
            let (ax, ay) = (cosf(angle) * width, sinf(angle) * width * sign);
            [
                Vertex::new(x - dlx * ax + dx * ay, y - dly * ax + dy * ay, left, 1.0),
                Vertex::new(x, y, 0.5, 1.0),
            ]
        })
    }

    fn start(&self, point: &Point, next: &Point, cap: LineCap, vertices: &mut Vec<Vertex>) {
        let (mut dx, mut dy) = (next.x - point.x, next.y - point.y);
        normalize(&mut dx, &mut dy);
        let direction = [dx, dy];
        if let Some(extension) = self.extension(cap) {
            let (x, y) = (point.x - dx * extension, point.y - dy * extension);
            let outer = self
                .edge([x, y], direction, 0.0)
                .map(|vertex| self.fade(vertex, direction, -1.0));
            vertices.extend(outer);
            vertices.extend(self.edge([x, y], direction, 1.0));
        } else {
            vertices.extend(self.half_circle(point, direction, -1.0).flatten());
            vertices.extend(self.edge([point.x, point.y], direction, 1.0));
        }
    }

    fn end(&self, previous: &Point, point: &Point, cap: LineCap, vertices: &mut Vec<Vertex>) {
        let (mut dx, mut dy) = (point.x - previous.x, point.y - previous.y);
        normalize(&mut dx, &mut dy);
        let direction = [dx, dy];
        if let Some(extension) = self.extension(cap) {
            let (x, y) = (point.x + dx * extension, point.y + dy * extension);
            vertices.extend(self.edge([x, y], direction, 1.0));
            let outer = self
                .edge([x, y], direction, 0.0)
                .map(|vertex| self.fade(vertex, direction, 1.0));
            vertices.extend(outer);
        } else {
            vertices.extend(self.edge([point.x, point.y], direction, 1.0));
            let half_circle = self.half_circle(point, direction, 1.0);
            vertices.extend(half_circle.flat_map(|[outer, center]| [center, outer]));
        }
    }

    /// Moves a vertex to the outer side of the smooth edge.
    fn fade(&self, vertex: Vertex, [dx, dy]: [f32; 2], sign: f32) -> Vertex {
        Vertex {
            x: vertex.x + dx * self.fringe * sign,
            y: vertex.y + dy * self.fringe * sign,
            ..vertex
        }
    }
}
