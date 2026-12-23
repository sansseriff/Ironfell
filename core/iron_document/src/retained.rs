//! Immutable source columns and their placement. A new view can share both
//! columns. Replacing either Arc publishes a complete new sample revision.
use crate::{Value, geometry::Geometry};
use kurbo::{Affine, BezPath, Point, Rect};
use std::sync::{Arc, OnceLock};

#[derive(Debug)]
pub struct Series {
    pub x: Arc<[f64]>,
    pub y: Arc<[f64]>,
    pub dots: bool,
    pub placement: Affine,
    pub bounds: Rect,
    source: Summary,
    fallback: OnceLock<Geometry>,
}

#[derive(Clone, Copy, Debug)]
struct Summary {
    origin: Option<[f64; 2]>,
    bounds: Rect,
    ordered: bool,
}

impl Summary {
    fn new(x: &[f64], y: &[f64]) -> Self {
        let mut origin = None;
        let mut bounds = Rect::ZERO;
        let mut ordered = true;
        for (i, (&a, &b)) in x.iter().zip(y.iter()).enumerate() {
            ordered &= a.is_finite() && (i == 0 || x[i - 1] <= a);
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
        Self {
            origin,
            bounds,
            ordered,
        }
    }
}

impl PartialEq for Series {
    fn eq(&self, other: &Self) -> bool {
        self.dots == other.dots
            && self.placement == other.placement
            && [(&self.x, &other.x), (&self.y, &other.y)].iter().all(|(a, b)| Arc::ptr_eq(a, b) || crate::value::same_floats(a, b))
    }
}

impl Series {
    pub(crate) fn resolve(v: &Value, previous: Option<&Self>) -> Option<Self> {
        let num = |key| v.field(key)?.as_f64().filter(|n| n.is_finite());
        let x = v.field("xs")?.as_series()?.0.clone();
        let y = v.field("ys")?.as_series()?.0.clone();
        let dots = v.field("dots").and_then(Value::as_bool) == Some(true);
        let placement = if dots {
            Affine::IDENTITY
        } else {
            let (x0, y0) = (num("x0")?, num("y0")?);
            let (w, h) = (num("w")?.max(1.), num("h")?.max(1.));
            let sx = w / (num("x1")? - x0);
            let sy = -h / (num("y1")? - y0);
            Affine::new([sx, 0., 0., sy, -sx * x0, h - sy * y0])
        };
        if !placement.is_finite() {
            return None;
        }
        let source = previous
            .filter(|s| Arc::ptr_eq(&x, &s.x) && Arc::ptr_eq(&y, &s.y))
            .map_or_else(|| Summary::new(&x, &y), |s| s.source);
        let bounds = placement
            .transform_rect_bbox(source.bounds)
            .inflate(0.01, 0.);
        if !bounds.is_finite() {
            return None;
        }
        Some(Self {
            x,
            y,
            dots,
            placement,
            source,
            bounds,
            fallback: OnceLock::new(),
        })
    }

    pub fn origin(&self) -> Option<[f64; 2]> {
        self.source.origin
    }

    pub fn sample(&self, i: usize) -> Option<Point> {
        let p = self.placement * Point::new(*self.x.get(i)?, *self.y.get(i)?);
        p.is_finite().then_some(p)
    }

    /// Each finite run emits consecutive edges. Isolated samples keep the
    /// same short stroke as the plot kernel. Indices always address the input.
    pub fn edges(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.edges_in(0..self.x.len().min(self.y.len()))
    }

    fn edges_in(&self, range: std::ops::Range<usize>) -> impl Iterator<Item = (usize, usize)> + '_ {
        let n = self.x.len().min(self.y.len());
        let valid = move |i: usize| i < n && self.x[i].is_finite() && self.y[i].is_finite();
        range.filter_map(move |i| {
            if !valid(i) {
                None
            } else if self.dots {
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
        let n = self.x.len().min(self.y.len());
        let range = if self.source.ordered {
            let xs = &self.x[..n];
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
fn points_have_no_connecting_stroke() {
    let column = |v: Vec<f64>| Value::series(v, crate::Dim::NONE);
    let value = Value::record("record", [
        ("xs", column(vec![0., 10.])),
        ("ys", column(vec![0., 0.])),
        ("dots", Value::Bool(true)),
    ]);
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
