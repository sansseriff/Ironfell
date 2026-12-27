//! Strokes of straight pieces as triangles, made along the line. The general
//! way outlines the stroke and then solves that outline again.
use kurbo::{BezPath, Cap, Join, PathEl, Point, Stroke, Vec2};

/// Points and triangles, by index.
#[derive(Default)]
pub(super) struct Strip {
    pub points: Vec<Point>,
    pub indices: Vec<u32>,
}

/// How a piece ends: the points on its left and right, and the one between if
/// a neighbour has it.
#[derive(Clone, Copy)]
struct End {
    left: u32,
    right: u32,
    middle: Option<u32>,
}

/// The stroke of `path`, following round parts to within `tol`. With `once`,
/// no place is covered twice. None if it has curves, or that cannot be told.
pub(super) fn stroke(path: &BezPath, style: &Stroke, tol: f64, once: bool) -> Option<Strip> {
    let half = style.width / 2.;
    if !half.is_finite() || half <= 0. || !path.is_finite() || !path.iter().all(|e| matches!(e, PathEl::MoveTo(_) | PathEl::LineTo(_) | PathEl::ClosePath)) {
        return None;
    }
    let mut s = Maker { out: Strip::default(), half, tol, style, once };
    let mut line: Vec<Point> = Vec::new();
    let mut lines = 0;
    let mut end = |s: &mut Maker, line: &mut Vec<Point>, closed: bool| {
        if closed && line.first() == line.last() {
            line.pop();
        }
        lines += usize::from(line.len() > 1);
        // Two lines may cross.
        let ok = !once || lines < 2 || !style.dash_pattern.is_empty();
        // There and back again has joins at its ends, and is rare.
        let done = ok && !(closed && line.len() == 2) && s.line(line, closed).is_some();
        let start = line.first().copied();
        line.clear();
        line.extend(start.filter(|_| closed));
        done
    };
    let mut each = |e: PathEl| -> bool {
        match e {
            PathEl::MoveTo(p) => {
                let done = end(&mut s, &mut line, false);
                line.clear();
                line.push(p);
                done
            }
            PathEl::LineTo(p) => {
                if line.last() != Some(&p) {
                    line.push(p);
                }
                true
            }
            _ => end(&mut s, &mut line, true),
        }
    };
    // Dashes may overlap: at a turn, or by their caps.
    if once && !style.dash_pattern.is_empty() && (path.elements().len() != 2 || style.end_cap != Cap::Butt || style.start_cap != Cap::Butt) {
        return None;
    }
    let done = if style.dash_pattern.is_empty() {
        path.iter().all(&mut each)
    } else {
        kurbo::dash(path.iter(), style.dash_offset, &style.dash_pattern).all(&mut each)
    };
    (done && end(&mut s, &mut line, false)).then_some(s.out)
}

struct Maker<'a> {
    out: Strip,
    half: f64,
    tol: f64,
    style: &'a Stroke,
    once: bool,
}

impl Maker<'_> {
    fn point(&mut self, p: Point) -> u32 {
        self.out.points.push(p);
        self.out.points.len() as u32 - 1
    }

    /// The arc from `a` to `b` about `centre`, by `angle` from `from`, in
    /// triangles that share the point `hub`.
    fn arc(&mut self, hub: u32, a: u32, b: u32, centre: Point, from: Vec2, angle: f64) {
        let step = 2. * (1. - (self.tol / self.half).min(1.)).acos();
        let n = (angle.abs() / step.max(1e-3)).ceil().max(1.) as usize;
        let mut last = a;
        for i in 1..n {
            let (sin, cos) = (angle * i as f64 / n as f64).sin_cos();
            let next = self.point(centre + Vec2::new(from.x * cos - from.y * sin, from.x * sin + from.y * cos));
            self.out.indices.extend([hub, last, next]);
            last = next;
        }
        self.out.indices.extend([hub, last, b]);
    }

    /// A piece between two ends.
    fn piece(&mut self, a: End, b: End) {
        // From a point between, if there is one, so that every triangle that
        // meets another there has it as a corner.
        let round = [a.middle, Some(a.right), Some(b.right), b.middle, Some(b.left), Some(a.left)];
        let turn = if a.middle.is_none() && b.middle.is_some() { 3 } else { 0 };
        let mut hub = (0..6).filter_map(|i| round[(turn + i) % 6]);
        let (first, mut last) = (hub.next().expect("four corners"), hub.next().expect("four corners"));
        for next in hub {
            self.out.indices.extend([first, last, next]);
            last = next;
        }
    }

    /// A free end at `p`, the line going on along `along`.
    fn cap(&mut self, p: Point, along: Vec2, cap: Cap, start: bool) -> End {
        let side = Vec2::new(-along.y, along.x) * self.half;
        let back = if start { -along } else { along } * self.half;
        let p = if cap == Cap::Square { p + back } else { p };
        let (left, right) = (self.point(p + side), self.point(p - side));
        let middle = (cap == Cap::Round).then(|| self.point(p));
        if let Some(m) = middle {
            let pi = std::f64::consts::PI;
            self.arc(m, left, right, p, side, if start { pi } else { -pi });
        }
        End { left, right, middle }
    }

    /// The turn at `p` from direction `u` to `v`: how the piece before ends and
    /// the one after begins. `room` is how far along both the inner corner may
    /// lie.
    fn join(&mut self, p: Point, u: Vec2, v: Vec2, room: f64) -> Option<(End, End)> {
        let (cross, dot) = (u.cross(v), u.dot(v));
        let (su, sv) = (Vec2::new(-u.y, u.x) * self.half, Vec2::new(-v.y, v.x) * self.half);
        // The corners of the two edges, left and right of the line.
        let corner = (su + sv) / (1. + dot);
        if dot > 0. && corner.hypot() - self.half <= self.tol.min(self.half * 0.1) && self.half * cross.abs() / (1. + dot) <= room {
            let e = End { left: self.point(p + corner), right: self.point(p - corner), middle: None };
            return Some((e, e));
        }
        // The line turns towards the inner side.
        let left_in = cross > 0.;
        let out = if left_in { -1. } else { 1. };
        let (a, b) = (self.point(p + su * out), self.point(p + sv * out));
        let fits = dot > -0.999 && self.half * cross.abs() / (1. + dot) <= room;
        if self.once && !fits {
            return None;
        }
        let end = |outer, inner, middle| if left_in { End { left: inner, right: outer, middle } } else { End { left: outer, right: inner, middle } };
        let (before, after, hub) = if fits {
            let inner = self.point(p - corner * out);
            (end(a, inner, None), end(b, inner, None), inner)
        } else {
            // Too sharp or too short: the two pieces overlap.
            let (hub, x, y) = (self.point(p), self.point(p - su * out), self.point(p - sv * out));
            (end(a, x, Some(hub)), end(b, y, Some(hub)), hub)
        };
        match self.style.join {
            Join::Round => self.arc(hub, a, b, p, su * out, cross.atan2(dot)),
            Join::Miter if 2. < (1. + dot) * self.style.miter_limit.powi(2) => {
                let tip = self.point(p + corner * out);
                self.out.indices.extend([hub, a, tip, hub, tip, b]);
            }
            _ => self.out.indices.extend([hub, a, b]),
        }
        Some((before, after))
    }

    fn line(&mut self, points: &[Point], closed: bool) -> Option<()> {
        let n = points.len();
        if n < 2 {
            return Some(());
        }
        self.out.points.reserve(4 * n);
        self.out.indices.reserve(9 * n);
        let pieces = if closed { n } else { n - 1 };
        let along = |i: usize| points[(i + 1) % n] - points[i % n];
        if self.once {
            // It never turns back, so it cannot cross itself.
            let whole = points[n - 1] - points[0];
            if closed || (0..pieces).any(|i| along(i).dot(whole) <= 0.) {
                return None;
            }
        }
        let unit = |i: usize| along(i).normalize();
        // An inner corner takes at most half of a piece.
        let room = |i: usize| (along(i - 1).hypot().min(along(i).hypot())) / 2.;
        let (mut begin, last) = if closed {
            let i = pieces;
            let (before, after) = self.join(points[0], unit(i - 1), unit(0), room(i))?;
            (after, Some(before))
        } else {
            (self.cap(points[0], unit(0), self.style.start_cap, true), None)
        };
        for i in 1..pieces {
            let (before, after) = self.join(points[i], unit(i - 1), unit(i), room(i))?;
            self.piece(begin, before);
            begin = after;
        }
        let end = last.unwrap_or_else(|| self.cap(points[n - 1], unit(pieces - 1), self.style.end_cap, false));
        self.piece(begin, end);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn to(&mut self, n: f64) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64 * n
        }
        fn one(&mut self, n: usize) -> usize {
            self.to(n as f64) as usize
        }
    }

    /// The definition: every piece as a rectangle, and its joins and caps.
    fn covered(path: &BezPath, style: &Stroke, q: Point) -> bool {
        let half = style.width / 2.;
        let mut lines: Vec<(Vec<Point>, bool)> = vec![];
        let dashed: Vec<PathEl> = if style.dash_pattern.is_empty() { path.iter().collect() } else { kurbo::dash(path.iter(), style.dash_offset, &style.dash_pattern).collect() };
        for e in dashed {
            match e {
                PathEl::MoveTo(p) => lines.push((vec![p], false)),
                PathEl::LineTo(p) => lines.last_mut().unwrap().0.push(p),
                _ => lines.last_mut().unwrap().1 = true,
            }
        }
        let inside = |poly: &[Point]| {
            let d: Vec<f64> = (0..poly.len()).map(|i| (poly[(i + 1) % poly.len()] - poly[i]).cross(q - poly[i])).collect();
            d.iter().all(|d| *d > 0.) || d.iter().all(|d| *d < 0.)
        };
        lines.iter_mut().any(|(line, closed)| {
            line.dedup();
            if *closed && line.first() == line.last() {
                line.pop();
            }
            let n = line.len();
            if n < 2 {
                return false;
            }
            let closed = *closed && n > 2;
            let pieces = if closed { n } else { n - 1 };
            let dir = |i: usize| (line[(i + 1) % n] - line[i % n]).normalize();
            let side = |u: Vec2| Vec2::new(-u.y, u.x) * half;
            let rect = |a: Point, b: Point, u: Vec2| inside(&[a + side(u), a - side(u), b - side(u), b + side(u)]);
            let cap = |p: Point, u: Vec2, cap: Cap| match cap {
                Cap::Butt => false,
                Cap::Square => rect(p, p + u * half, u),
                Cap::Round => (q - p).hypot() < half && (q - p).dot(u) > 0.,
            };
            let join = |p: Point, u: Vec2, v: Vec2| {
                let out = if u.cross(v) > 0. { -1. } else { 1. };
                let (a, b, d) = (side(u) * out, side(v) * out, u.dot(v));
                let tip = (a + b) / (1. + d);
                match style.join {
                    Join::Round => (q - p).hypot() < half && a.cross(q - p) * u.cross(v) > 0. && (q - p).cross(b) * u.cross(v) > 0.,
                    Join::Miter if 2. < (1. + d) * style.miter_limit.powi(2) => inside(&[p, p + a, p + tip]) || inside(&[p, p + tip, p + b]),
                    _ => inside(&[p, p + a, p + b]),
                }
            };
            (0..pieces).any(|i| rect(line[i], line[(i + 1) % n], dir(i)))
                || (if closed { 0 } else { 1 }..pieces).any(|i| join(line[i], dir((i + pieces - 1) % pieces), dir(i)))
                || !closed && (cap(line[0], -dir(0), style.start_cap) || cap(line[n - 1], dir(pieces - 1), style.end_cap))
        })
    }

    /// How many triangles hold `p`.
    fn over(s: &Strip, p: Point) -> usize {
        s.indices.chunks(3).filter(|t| {
            let [a, b, c] = [0, 1, 2].map(|i| s.points[t[i] as usize]);
            let side = |a: Point, b: Point| (b - a).cross(p - a);
            let d = [side(a, b), side(b, c), side(c, a)];
            d.iter().all(|d| *d > 0.) || d.iter().all(|d| *d < 0.)
        }).count()
    }

    #[test]
    fn a_strip_covers_what_the_stroke_covers_and_once_if_asked() {
        let mut r = Rng(0x9E3779B97F4A7C15);
        let (mut made, mut tried) = ([0, 0], 0);
        for case in 0..6000 {
            let n = 2 + r.one(7);
            let closed = n > 2 && r.one(5) == 0;
            // Plots and rays go one way; others wander.
            let one_way = case % 2 == 0;
            let mut p = BezPath::new();
            let mut at = Point::new(r.to(40.), 20. + r.to(60.));
            p.move_to(at);
            for _ in 1..n {
                at = if one_way { at + (0.3 + r.to(16.), r.to(24.) - 12.) } else { Point::new(r.to(100.), r.to(100.)) };
                p.line_to(at);
            }
            if closed {
                p.close_path();
            }
            let join = [Join::Round, Join::Miter, Join::Bevel][r.one(3)];
            let cap = [Cap::Round, Cap::Butt, Cap::Square][r.one(3)];
            let mut style = Stroke::new(0.5 + r.to(7.)).with_join(join).with_caps(cap);
            if r.one(4) == 0 {
                style = style.with_dashes(r.to(5.), [2. + r.to(9.), 1. + r.to(6.)]);
            }
            for once in [false, true] {
                tried += 1;
                let Some(s) = stroke(&p, &style, 1e-3, once) else {
                    assert!(once, "{case}: a line that may overlap is always made");
                    continue;
                };
                made[once as usize] += 1;
                for _ in 0..60 {
                    let near = p.segments().nth(r.one(p.segments().count())).unwrap();
                    let q = kurbo::ParamCurve::eval(&near, r.to(1.)) + (r.to(14.) - 7., r.to(14.) - 7.);
                    let want = covered(&p, &style, q);
                    // Not at an edge, where either is right.
                    if [(3e-3, 1e-3), (-3e-3, -1e-3), (1e-3, -3e-3), (-1e-3, 3e-3)].iter().any(|d| covered(&p, &style, q + *d) != want) {
                        continue;
                    }
                    let n = over(&s, q);
                    assert!((n > 0) == want, "case {case} once {once}: {n} over {q:?}, wanted {want}\n{} {style:?}", p.to_svg());
                    assert!(!once || n <= 1, "case {case}: {n} over {q:?}\n{} {style:?}", p.to_svg());
                }
            }
        }
        eprintln!("made {made:?} of {tried}");
        assert!(made[0] == 6000 && made[1] > 800, "{made:?}");
    }
}
