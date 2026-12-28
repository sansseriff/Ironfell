//! Many samples and where they are drawn. A curve has a column for each axis,
//! which a new view can share; replacing either Arc publishes a complete new
//! revision. A cloud of points has its pairs as the program gave them, for the
//! graphics card to take as they are.
use crate::{Value, array::Array, geometry::Geometry};
use kurbo::{Affine, BezPath, Point, Rect};
use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

#[derive(Debug)]
pub struct Series {
    samples: Samples,
    pub placement: Affine,
    pub bounds: Rect,
    source: Summary,
    fallback: OnceLock<Geometry>,
}

#[derive(Clone, Debug)]
enum Samples {
    Curve(Arc<[f64]>, Arc<[f64]>),
    /// A `Float32Array` of x, y after each other.
    Dots(Arc<Array>),
}
impl Samples {
    fn len(&self) -> usize {
        match self {
            Samples::Curve(x, y) => x.len().min(y.len()),
            Samples::Dots(a) => a.len() / 2,
        }
    }
    /// The same objects, whose contents need no look.
    fn is(&self, o: &Samples) -> bool {
        match (self, o) {
            (Samples::Curve(a, b), Samples::Curve(x, y)) => Arc::ptr_eq(a, x) && Arc::ptr_eq(b, y),
            (Samples::Dots(a), Samples::Dots(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}
impl PartialEq for Samples {
    fn eq(&self, o: &Samples) -> bool {
        self.is(o) || match (self, o) {
            (Samples::Curve(a, b), Samples::Curve(x, y)) => crate::value::same_floats(a, x) && crate::value::same_floats(b, y),
            (Samples::Dots(a), Samples::Dots(b)) => a == b,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Summary {
    origin: Option<[f64; 2]>,
    bounds: Rect,
    ordered: bool,
    /// Whether some of a cloud are nowhere: they are left out.
    gaps: bool,
}

/// Whether a point of a cloud is anywhere.
fn there(p: &[f32; 2]) -> bool {
    p[0].is_finite() && p[1].is_finite()
}

impl Summary {
    fn new(samples: &Samples) -> Self {
        match samples {
            Samples::Curve(x, y) => Self::of(x.iter().copied().zip(y.iter().copied())),
            Samples::Dots(a) => Self::dots(&a.f32s()),
        }
    }
    fn of(all: impl Iterator<Item = (f64, f64)>) -> Self {
        let mut origin = None;
        let mut bounds = Rect::ZERO;
        let (mut ordered, mut last) = (true, f64::NEG_INFINITY);
        for (a, b) in all {
            ordered &= a.is_finite() && last <= a;
            last = a;
            let p = Point::new(a, b);
            if p.is_finite() {
                if origin.is_none() {
                    origin = Some([a, b]);
                    bounds = Rect::from_points(p, p);
                } else {
                    bounds = bounds.union_pt(p);
                }
            }
        }
        Self { origin, bounds, ordered, gaps: false }
    }
    /// The same of a cloud. A point that is nowhere (a simulation that blew
    /// up) counts for nothing.
    fn dots(all: &[f32]) -> Self {
        let pairs = all.as_chunks::<2>().0;
        let gaps = all.iter().fold(false, |g, x| g | !x.is_finite());
        let Some(&first) = pairs.iter().find(|p| there(p)) else { return Self { origin: None, bounds: Rect::ZERO, ordered: true, gaps } };
        let (mut lo, mut hi) = (first, first);
        for p in pairs {
            if gaps && !there(p) {
                continue;
            }
            for i in 0..2 {
                lo[i] = if p[i] < lo[i] { p[i] } else { lo[i] };
                hi[i] = if p[i] > hi[i] { p[i] } else { hi[i] };
            }
        }
        let point = |p: [f32; 2]| Point::new(p[0] as f64, p[1] as f64);
        Self { origin: Some(first.map(f64::from)), bounds: Rect::from_points(point(lo), point(hi)), ordered: false, gaps }
    }
}

impl PartialEq for Series {
    fn eq(&self, other: &Self) -> bool {
        self.placement == other.placement && self.samples == other.samples
    }
}

/// The most dots in one shape (`DOTS` in `drawn.ts`).
const DOTS: usize = 1_000_000;

impl Series {
    /// A `path.d` that is no outline: `{ series: { xs, ys, … } }` or `{ dots }`.
    pub(crate) fn resolve(v: &Value, previous: Option<&Self>) -> Option<Self> {
        if let Some(dots) = v.field("dots") {
            let Value::Array(a) = dots else { return None };
            return (a.kind() == 0 && a.len() % 2 == 0 && a.len() <= 2 * DOTS).then(|| Self::new(Samples::Dots(a.clone()), Affine::IDENTITY, previous))?;
        }
        let v = v.field("series")?;
        let num = |key| v.field(key)?.as_f64().filter(|n| n.is_finite());
        let samples = Samples::Curve(v.field("xs")?.numbers()?.clone(), v.field("ys")?.numbers()?.clone());
        let (x0, y0) = (num("x0")?, num("y0")?);
        let (w, h) = (num("w")?.max(1.), num("h")?.max(1.));
        let sx = w / (num("x1")? - x0);
        let sy = -h / (num("y1")? - y0);
        Self::new(samples, Affine::new([sx, 0., 0., sy, -sx * x0, h - sy * y0]), previous)
    }

    fn new(samples: Samples, placement: Affine, previous: Option<&Self>) -> Option<Self> {
        if !placement.is_finite() {
            return None;
        }
        let source = previous.filter(|s| s.samples.is(&samples)).map_or_else(|| Summary::new(&samples), |s| s.source);
        let bounds = placement
            .transform_rect_bbox(source.bounds)
            .inflate(0.01, 0.);
        bounds.is_finite().then(|| Self { samples, placement, source, bounds, fallback: OnceLock::new() })
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// The columns of a curve.
    pub fn columns(&self) -> Option<[&Arc<[f64]>; 2]> {
        match &self.samples {
            Samples::Curve(x, y) => Some([x, y]),
            Samples::Dots(_) => None,
        }
    }
    /// Whether it is points, and no line.
    pub fn is_cloud(&self) -> bool {
        matches!(self.samples, Samples::Dots(_))
    }
    /// The points of a cloud that are drawn, x and y after each other.
    pub fn dots(&self) -> Option<Cow<'_, [f32]>> {
        match &self.samples {
            Samples::Dots(a) if self.source.gaps => Some(a.f32s().as_chunks().0.iter().filter(|p| there(p)).flatten().copied().collect()),
            Samples::Dots(a) => Some(a.f32s()),
            Samples::Curve(..) => None,
        }
    }
    fn at(&self, i: usize) -> Point {
        match &self.samples {
            Samples::Curve(x, y) => Point::new(x[i], y[i]),
            Samples::Dots(a) => { let p = a.f32s(); Point::new(p[2 * i] as f64, p[2 * i + 1] as f64) }
        }
    }

    pub fn origin(&self) -> Option<[f64; 2]> {
        self.source.origin
    }

    pub fn sample(&self, i: usize) -> Option<Point> {
        let p = self.placement * (i < self.len()).then(|| self.at(i))?;
        p.is_finite().then_some(p)
    }

    /// Each finite run emits consecutive edges. Isolated samples keep the
    /// same short stroke as the plot kernel. Indices always address the input.
    pub fn edges(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.edges_in(0..self.len())
    }

    fn edges_in(&self, range: std::ops::Range<usize>) -> impl Iterator<Item = (usize, usize)> + '_ {
        let (n, dots) = (self.len(), matches!(self.samples, Samples::Dots(_)));
        let valid = move |i: usize| i < n && self.at(i).is_finite();
        range.filter_map(move |i| {
            if !valid(i) {
                None
            } else if dots {
                Some((i, i))
            } else if valid(i + 1) {
                Some((i, i + 1))
            } else if i == 0 || !valid(i - 1) {
                Some((i, i))
            } else {
                None
            }
        })
    }

    fn segment(&self, a: usize, b: usize) -> Option<kurbo::Line> {
        let p = self.sample(a)?;
        Some(kurbo::Line::new(
            p,
            if a == b {
                p + (0.01, 0.)
            } else {
                self.sample(b)?
            },
        ))
    }

    fn hits(&self, point: Point, radius: f64) -> impl Iterator<Item = (f64, usize)> + '_ {
        use kurbo::ParamCurveNearest;
        let n = self.len();
        let range = if let (true, Samples::Curve(xs, _)) = (self.source.ordered, &self.samples) {
            let xs = &xs[..n];
            let window = self.placement.inverse().transform_rect_bbox(
                Rect::from_points(point, point).inflate(radius + 0.01, radius),
            );
            xs.partition_point(|&x| x < window.x0).saturating_sub(1)
                ..xs.partition_point(|&x| x <= window.x1)
        } else {
            0..n
        };
        self.edges_in(range)
            .filter_map(move |(a, b)| {
                let hit = self.segment(a, b)?.nearest(point, 0.01);
                (hit.distance_sq <= radius * radius)
                    .then_some((hit.distance_sq, if hit.t <= 0.5 { a } else { b }))
            })
    }

    /// A pointer hit needs only the first match. Nearest-sample queries
    /// still compare every candidate in the relevant window.
    pub fn contains(&self, point: Point, radius: f64) -> bool {
        self.hits(point, radius).next().is_some()
    }

    pub fn pick(&self, point: Point, radius: f64) -> Option<usize> {
        self.hits(point, radius)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| i)
    }

    pub fn fallback(&self) -> &Geometry {
        self.fallback.get_or_init(|| {
            let mut path = BezPath::new();
            let mut end = None;
            for (a, b) in self.edges() {
                if let Some(line) = self.segment(a, b) {
                    if end != Some(a) {
                        path.move_to(line.p0);
                    }
                    path.line_to(line.p1);
                    end = Some(b);
                }
            }
            Geometry::from_bez(&path)
        })
    }
}

#[test]
fn a_point_that_is_nowhere_takes_no_other_with_it() {
    let cloud = |all: &[f32]| {
        let raw: Vec<u8> = all.iter().flat_map(|x| x.to_le_bytes()).collect();
        Series::resolve(&Value::record("record", [("dots", Value::Array(Arc::new(Array::new(0, &raw, None).unwrap())))]), None).unwrap()
    };
    let (n, inf) = (f32::NAN, f32::INFINITY);
    for (all, want) in [(&[n, 0., 10., 5., 3., inf, -10., 2.][..], &[10., 5., -10., 2.][..]), (&[1., 2., n, n, 4., 1.], &[1., 2., 4., 1.]), (&[n, n], &[]), (&[1., 2., 3., 4.], &[1., 2., 3., 4.])] {
        let s = cloud(all);
        assert_eq!(s.dots().unwrap(), want);
        let xs = want.iter().step_by(2).map(|x| *x as f64);
        if !want.is_empty() {
            assert_eq!((s.bounds.x0 + 0.01, s.bounds.x1 - 0.01), (xs.clone().fold(f64::MAX, f64::min), xs.fold(f64::MIN, f64::max)));
        }
        assert_eq!(s.edges().count() * 2, want.len());
    }
}

#[test]
fn points_have_no_connecting_stroke() {
    let raw: Vec<u8> = [0f32, 0., 10., 0.].iter().flat_map(|x| x.to_le_bytes()).collect();
    let value = Value::record("record", [("dots", Value::Array(Arc::new(Array::new(0, &raw, None).unwrap())))]);
    let series = Series::resolve(&value, None).unwrap();
    assert_eq!(series.edges().collect::<Vec<_>>(), [(0, 0), (1, 1)]);
    assert_eq!(series.pick(Point::new(5., 0.), 1.), None);
    assert_eq!(series.pick(Point::new(10., 0.), 1.), Some(1));
    assert!(!series.contains(Point::new(5., 0.), 1.));
    assert!(series.contains(Point::new(9., 0.), 10.));
    assert_eq!(series.pick(Point::new(9., 0.), 10.), Some(1));
    let geometry = Geometry::from_series(series);
    assert_eq!(geometry.to_string(), "2 points");
    assert!(geometry.series().unwrap().fallback.get().is_none());
}
