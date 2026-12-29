//! Filled shapes on a mask, pixel for pixel as Pillow's ImageDraw (ImageDraw.py, Draw.c).
//! Everything here is drawn 4 times too large and then shrunk, which makes the edges smooth.

use super::image::Mask;
use crate::num::py_round;

/// Fill x0..=x1 of row y.
fn row(m: &mut Mask, x0: i32, y: i32, x1: i32) {
    let (x0, x1) = (x0.max(0), x1.min(m.w as i32 - 1));
    if (0..m.h as i32).contains(&y) && x0 <= x1 {
        let at = y as usize * m.w;
        m.data[at + x0 as usize..=at + x1 as usize].fill(255);
    }
}

fn rectangle(m: &mut Mask, [x0, y0, x1, y1]: [i32; 4]) {
    for y in y0.max(0)..=y1.min(m.h as i32 - 1) {
        row(m, x0, y, x1);
    }
}

/// The points of a quarter ellipse with half axes a and b on a grid of step 2 (Bresenham).
struct Quarter {
    a2: i64,
    b2: i64,
    next: Option<(i32, i32)>,
    end: (i32, i32),
}

impl Quarter {
    fn new(a: i32, b: i32) -> Quarter {
        let (a2, b2) = (a as i64 * a as i64, b as i64 * b as i64);
        Quarter { a2, b2, next: (a >= 0 && b >= 0).then_some((a, b % 2)), end: (a % 2, b) }
    }

    /// How far a point is off the curve.
    fn miss(&self, (x, y): (i32, i32)) -> i64 {
        let (x, y) = (x as i64, y as i64);
        (self.a2 * y * y + self.b2 * x * x - self.a2 * self.b2).abs()
    }
}

impl Iterator for Quarter {
    type Item = (i32, i32);

    fn next(&mut self) -> Option<(i32, i32)> {
        let at = self.next?;
        let (x, y) = at;
        self.next = (at != self.end).then(|| {
            let mut best = (x, y + 2);
            if x > 1 {
                for other in [(x - 2, y + 2), (x - 2, y)] {
                    if self.miss(other) < self.miss(best) {
                        best = other;
                    }
                }
            }
            best
        });
        Some(at)
    }
}

/// Rows (x0, y, x1) of a filled ellipse around (0, 0), on the grid of step 2.
fn ellipse_rows(a: i32, b: i32, mut each: impl FnMut(i32, i32, i32)) {
    let width = a + b; // of the outline: all of it, except in ellipses of a pixel or two
    if width < 1 {
        return;
    }
    let mut outer = Quarter::new(a, b);
    let mut inner = Quarter::new(a - 2 * (width - 1), b - 2 * (width - 1));
    let middle = a % 2;
    let mut left = middle;
    let mut start = outer.next();
    while let Some((right, y)) = start {
        start = outer.find(|p| p.1 > y);
        let mut l = left;
        left = middle;
        for (x, inner_y) in inner.by_ref() {
            if inner_y > y {
                left = x;
                break;
            }
            l = x;
        }
        for y in if y > 0 { vec![-y, y] } else { vec![-y] } {
            each(-right, y, -l);
            if l > 0 || l < right {
                each(if l == 0 { 2 } else { l }, y, right);
            }
        }
    }
}

fn ellipse_px(m: &mut Mask, [x0, y0, x1, y1]: [i32; 4]) {
    let (a, b) = (x1 - x0, y1 - y0);
    if a >= 0 && b >= 0 {
        ellipse_rows(a, b, |l, y, r| row(m, x0 + (l + a) / 2, y0 + (y + b) / 2, x0 + (r + a) / 2));
    }
}

/// The side of a line a*x + b*y >= 0.
#[derive(Clone, Copy)]
struct HalfPlane(f64, f64);

impl HalfPlane {
    /// The part of a row on this side.
    fn clip(self, (mut x0, y, mut x1): (i32, i32, i32)) -> (i32, i32) {
        const EPS: f64 = 1e-9;
        let HalfPlane(a, b) = self;
        let by = b * y as f64;
        if a.abs() < EPS {
            return if by < -EPS { (1, 0) } else { (x0, x1) };
        }
        let cross = -by / a;
        if a * x0 as f64 + by < EPS {
            x0 = (x0 as f64).max(cross).round() as i32;
        }
        if a * x1 as f64 + by < EPS {
            x1 = (x1 as f64).min(cross).round() as i32;
        }
        (x0, x1)
    }
}

/// Angles in degrees, clockwise from the right.
fn pie_slice(m: &mut Mask, [x0, y0, x1, y1]: [i32; 4], start: f64, end: f64) {
    let (mut start, mut end) = (start as f32, end as f32);
    let turn = |v: f64| if v < 0.0 { 360.0 - (-v) % 360.0 } else { v };
    if end - start >= 360.0 {
        (start, end) = (0.0, 360.0);
    } else {
        start = (turn(start as f64) % 360.0) as f32;
        end = (start as f64 + turn((end - start) as f64) % 360.0) as f32;
    }
    if start + 360.0 == end {
        return ellipse_px(m, [x0, y0, x1, y1]);
    }
    let (a, b) = (x1 - x0, y1 - y0);
    if start == end || a < 0 || b < 0 {
        return;
    }
    let point = |angle: f32| {
        let t = angle as f64 * std::f64::consts::PI / 180.0;
        (a as f64 * t.cos(), b as f64 * t.sin())
    };
    let ((xl, yl), (xr, yr)) = (point(start), point(end));
    let (from, to) = (HalfPlane(-yl, xl), HalfPlane(yr, -xr));
    // a narrow slice needs a third side, or its tip would show on the other side of the centre
    let tip = (end - start < 90.0).then_some(HalfPlane((xl + xr) / 2.0, (yl + yr) / 2.0));
    ellipse_rows(a, b, |l, y, r| {
        let mut fill = |(l, r): (i32, i32)| {
            if l <= r {
                row(m, x0 + (l + a) / 2, y0 + (y + b) / 2, x0 + (r + a) / 2);
            }
        };
        let (p, q) = (from.clip((l, y, r)), to.clip((l, y, r)));
        if end - start < 180.0 {
            let t = tip.map_or((l, r), |t| t.clip((l, y, r)));
            fill((p.0.max(q.0).max(t.0), p.1.min(q.1).min(t.1)));
        } else {
            fill(p);
            fill(q);
        }
    });
}

fn ordered([x0, y0, x1, y1]: [f64; 4]) -> bool {
    x1 >= x0 && y1 >= y0
}

pub fn ellipse(m: &mut Mask, b: [f64; 4]) {
    if ordered(b) {
        ellipse_px(m, b.map(|v| v as i32));
    }
}

pub fn rounded_rectangle(m: &mut Mask, b: [f64; 4], radius: f64) {
    if !ordered(b) {
        return;
    }
    let mut d = (b[2] - b[0]).min(b[3] - b[1]).min(radius * 2.0);
    let [x0, y0, x1, y1] = b.map(py_round);
    // the two corners of a side touch: one half circle
    let full_x = d >= x1 - x0 - 1.0;
    if full_x {
        d = x1 - x0;
    }
    let full_y = d >= y1 - y0 - 1.0;
    if full_y {
        d = y1 - y0;
    }
    if full_x && full_y {
        return ellipse(m, b);
    }
    if d == 0.0 {
        return rectangle(m, b.map(|v| v as i32));
    }
    let r = (d / 2.0).floor();
    let mut slice = |b: [f64; 4], from, to| pie_slice(m, b.map(|v| v as i32), from, to);
    if full_x {
        slice([x0, y0, x0 + d, y0 + d], 180.0, 360.0);
        slice([x0, y1 - d, x0 + d, y1], 0.0, 180.0);
    } else if full_y {
        slice([x0, y0, x0 + d, y0 + d], 90.0, 270.0);
        slice([x1 - d, y0, x1, y0 + d], 270.0, 90.0);
    } else {
        slice([x0, y0, x0 + d, y0 + d], 180.0, 270.0);
        slice([x1 - d, y0, x1, y0 + d], 270.0, 360.0);
        slice([x1 - d, y1 - d, x1, y1], 0.0, 90.0);
        slice([x0, y1 - d, x0 + d, y1], 90.0, 180.0);
    }
    let mut block = |b: [f64; 4]| rectangle(m, b.map(|v| v as i32));
    if full_x {
        block([x0, y0 + r + 1.0, x1, y1 - r - 1.0]);
    } else if x1 - r - 1.0 >= x0 + r + 1.0 {
        block([x0 + r + 1.0, y0, x1 - r - 1.0, y1]);
    }
    if !full_x && !full_y {
        block([x0, y0 + r + 1.0, x0 + r, y1 - r - 1.0]);
        block([x1 - r, y0 + r + 1.0, x1, y1 - r - 1.0]);
    }
}

/// Rounds halves away from zero.
fn round_up(v: f64) -> i32 {
    v.signum() as i32 * (v.abs() + 0.5).floor() as i32
}

/// Rounds halves towards zero.
fn round_down(v: f64) -> i32 {
    v.signum() as i32 * (v.abs() - 0.5).ceil() as i32
}

struct Edge {
    x0: i32,
    y0: i32,
    x: (i32, i32),
    y: (i32, i32),
    dx: f32,
}

impl Edge {
    fn new((x0, y0): (i32, i32), (x1, y1): (i32, i32)) -> Edge {
        let dx = if y0 == y1 { 0.0 } else { (x1 - x0) as f32 / (y1 - y0) as f32 };
        Edge { x0, y0, x: (x0.min(x1), x0.max(x1)), y: (y0.min(y1), y0.max(y1)), dx }
    }

    fn at(&self, y: i32) -> f32 {
        (y - self.y0) as f32 * self.dx + self.x0 as f32
    }

    fn ends_at(&self, y: i32) -> bool {
        y == self.y.0 || y == self.y.1
    }
}

fn polygon(m: &mut Mask, edges: &[Edge]) {
    let (mut top, mut bottom) = (m.h as i32 - 1, 0);
    for e in edges {
        (top, bottom) = (top.min(e.y.0), bottom.max(e.y.1));
        if e.y.0 == e.y.1 {
            row(m, e.x.0, e.y.0, e.x.1);
        }
    }
    let edges: Vec<&Edge> = edges.iter().filter(|e| e.y.0 != e.y.1).collect();
    let bottom = bottom.min(m.h as i32);
    for y in top.max(0)..=bottom {
        let mut xs: Vec<f32> = Vec::new();
        for (i, e) in edges.iter().enumerate().filter(|(_, e)| (e.y.0..=e.y.1).contains(&y)) {
            let mut x = e.at(y);
            if y == e.y.1 && y < bottom {
                xs.push(x); // twice, or the next edge would start inside the polygon
            } else if e.ends_at(y) && e.dx != 0.0 {
                // where two edges meet in a corner, don't let it stick out further than the row next to it
                let next = if y == e.y.1 { y - 1 } else { y + 1 };
                let corner = edges[..i].iter().find(|o| {
                    o.ends_at(y) && o.dx != 0.0 && x.round() == o.at(y).round() && (o.y.0..=o.y.1).contains(&next)
                });
                if let Some(o) = corner {
                    let (p, q) = (e.at(next), o.at(next));
                    if x > p + 1.0 && x > q + 1.0 {
                        x = p.max(q).round() + 1.0;
                    } else if x < p - 1.0 && x < q - 1.0 {
                        x = p.min(q).round() - 1.0;
                    }
                }
            }
            xs.push(x);
        }
        xs.sort_by(f32::total_cmp);
        for pair in xs.as_chunks::<2>().0 {
            // Pillow adds the half in single precision
            let from = pair[0].signum() as i32 * (pair[0].abs() + 0.5).floor() as i32;
            let to = pair[1].signum() as i32 * (pair[1].abs() - 0.5).ceil() as i32;
            row(m, from, y, to);
        }
    }
}

fn wide_line(m: &mut Mask, p0: (f64, f64), p1: (f64, f64), width: i32) {
    let [(x0, y0), (x1, y1)] = [p0, p1].map(|(x, y)| (x as i32, y as i32));
    let (dx, dy) = ((x1 - x0) as f64, (y1 - y0) as f64);
    if dx == 0.0 && dy == 0.0 {
        return row(m, x0, y0, x0);
    }
    let half = (width - 1) as f64 / 2.0;
    let (more, less) = (round_up(half) as f64 / dx.hypot(dy), round_down(half) as f64 / dx.hypot(dy));
    let (dx0, dx1) = (round_down(less * dy), round_down(more * dy));
    let (dy0, dy1) = (round_down(less * dx), round_down(more * dx));
    let c = [(x0 - dx0, y0 + dy1), (x1 - dx0, y1 + dy1), (x1 + dx1, y1 - dy0), (x0 + dx1, y0 - dy0)];
    polygon(m, &[0, 1, 2, 3].map(|i| Edge::new(c[i], c[(i + 1) % 4])));
}

/// A line through the points with rounded joints: ImageDraw.line(..., joint="curve").
pub fn curve_line(m: &mut Mask, points: &[(f64, f64)], width: i32) {
    for p in points.windows(2) {
        wide_line(m, p[0], p[1], width);
    }
    if width <= 4 {
        return;
    }
    let half = width as f64 / 2.0;
    for p in points.windows(3) {
        let angle = |a: (f64, f64), b: (f64, f64)| (b.0 - a.0).atan2(a.1 - b.1).to_degrees().rem_euclid(360.0);
        let (at, a, b) = (p[1], angle(p[0], p[1]), angle(p[1], p[2]));
        if a == b {
            continue; // straight on: no joint
        }
        let flipped = (b > a && b - 180.0 > a) || (b < a && b + 180.0 > a);
        let (start, end) = if flipped { (b + 90.0, a + 90.0) } else { (a - 90.0, b - 90.0) };
        let around = [at.0 - half + 1.0, at.1 - half + 1.0, at.0 + half - 1.0, at.1 + half - 1.0];
        pie_slice(m, around.map(|v| v as i32), start - 90.0, end - 90.0);
        if width > 8 {
            // cover gaps between the line and the joint
            let corner = |angle: f64| {
                let t = (angle - 90.0).to_radians();
                let step = |v: f64| if v > 0.0 { v.floor() } else { v.ceil() };
                (at.0 + step((half - 1.0) * t.cos()), at.1 + step((half - 1.0) * t.sin()))
            };
            let side = if flipped { 90.0 } else { -90.0 };
            wide_line(m, corner(a + side), at, 3);
            wide_line(m, at, corner(b + side), 3);
        }
    }
}
