//! What changed on a page: a few boxes, in the page's own units. They say
//! nothing of any view, so each view, and any cache of the page's pixels at any
//! scale, finds its own stale part from the same boxes.
use kurbo::{Affine, Rect};

/// More boxes than this are joined.
const MOST: usize = 8;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Damage {
    /// Nothing drawn before is good.
    all: bool,
    boxes: Vec<Rect>,
}

fn grown(a: Rect, b: Rect) -> f64 {
    a.union(b).area() - a.area() - b.area()
}

impl Damage {
    pub fn all() -> Self {
        Self { all: true, boxes: vec![] }
    }
    pub fn is_empty(&self) -> bool {
        !self.all && self.boxes.is_empty()
    }
    pub fn add(&mut self, mut r: Rect) {
        if self.all || r == Rect::ZERO {
            return;
        }
        if !r.is_finite() {
            *self = Self::all();
            return;
        }
        // Take in every box that costs little to join, which may bring others
        // within reach.
        while let Some(i) = self.boxes.iter().position(|&b| grown(b, r) <= 0.2 * (b.area() + r.area())) {
            r = r.union(self.boxes.swap_remove(i));
        }
        self.boxes.push(r);
        if self.boxes.len() > MOST {
            let pairs = (0..self.boxes.len()).flat_map(|j| (0..j).map(move |i| (i, j)));
            let cost = |&(i, j): &(usize, usize)| grown(self.boxes[i], self.boxes[j]);
            let (i, j) = pairs.min_by(|a, b| cost(a).total_cmp(&cost(b))).unwrap();
            let r = self.boxes.swap_remove(j).union(self.boxes[i]);
            self.boxes[i] = r;
        }
    }
    pub fn join(&mut self, other: &Damage) {
        if other.all {
            *self = Self::all();
        }
        other.boxes.iter().for_each(|&r| self.add(r));
    }
    pub fn touches(&self, r: Rect) -> bool {
        self.all || self.boxes.iter().any(|b| b.overlaps(r))
    }
    /// The pixels to draw again in a view `size` large that shows the page
    /// through `m`: corners and sizes. None when that is all of them. `bare` is
    /// what the view has no picture of yet, in its pixels.
    pub fn pixels(&self, m: Affine, size: [u32; 2], bare: &[Rect]) -> Option<Vec<[u32; 4]>> {
        if self.all {
            return None;
        }
        let view = Rect::new(0., 0., size[0] as f64, size[1] as f64);
        let mut seen = Damage::default();
        // An edge shades the pixel beside it, and a blur its last step.
        let stale = self.boxes.iter().map(|r| m.transform_rect_bbox(*r).inflate(2., 2.).expand());
        for r in stale.chain(bare.iter().copied()) {
            let r = r.intersect(view);
            if r.area() > 0. {
                seen.add(r);
            }
        }
        let whole = |r: Rect| [r.x0, r.y0, r.width(), r.height()].map(|v| v as u32);
        Some(seen.boxes.into_iter().map(whole).collect())
    }
}

/// What a view shows that it did not before its picture moved by `by`, and as
/// far from there as a blur may have missed what was out of view.
pub fn bared(size: [u32; 2], by: [i32; 2], reach: f64) -> Vec<Rect> {
    let [w, h] = size.map(f64::from);
    let side = |by: i32, long: f64| match by {
        0 => (0., 0.),
        1.. => (0., by as f64 + reach.ceil()),
        _ => (long + by as f64 - reach.ceil(), long),
    };
    let ((x0, x1), (y0, y1)) = (side(by[0], w), side(by[1], h));
    let all = [Rect::new(x0, 0., x1, h), Rect::new(0., y0, w, y1)];
    all.into_iter().filter(|r| r.area() > 0.).collect()
}

/// How many times larger to draw these boxes in a view: as finely as costs no
/// more pixels than drawing the view once. None to draw it all instead.
pub fn fineness(boxes: &[[u32; 4]], size: [u32; 2], most: u32) -> Option<u32> {
    let area: u64 = boxes.iter().map(|[_, _, w, h]| *w as u64 * *h as u64).sum();
    let view = size[0] as u64 * size[1] as u64;
    let n = (1..=most).rev().find(|n| area * (n * n) as u64 <= view)?;
    (area * 2 <= view).then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect::new(x, y, x + w, y + h)
    }

    #[test]
    fn boxes_apart_stay_apart_and_near_ones_join() {
        let mut d = Damage::default();
        d.add(at(0., 0., 10., 10.));
        d.add(at(500., 500., 10., 10.));
        assert_eq!(d.boxes.len(), 2);
        d.add(at(5., 0., 10., 10.));
        assert_eq!(d.boxes.len(), 2);
        assert!(d.boxes.contains(&at(0., 0., 15., 10.)));
        assert!(d.touches(at(14., 5., 1., 1.)) && !d.touches(at(100., 100., 50., 50.)));
    }

    #[test]
    fn however_many_are_added_all_are_covered_by_few() {
        let mut d = Damage::default();
        let all: Vec<_> = (0..500).map(|i| at((i * 7919 % 1000) as f64, (i * 104729 % 1000) as f64, 3., 3.)).collect();
        all.iter().for_each(|r| d.add(*r));
        assert!(d.boxes.len() <= MOST);
        assert!(all.iter().all(|r| d.boxes.iter().any(|b| b.union(*r) == *b)));
    }

    #[test]
    fn pixels_cover_a_box_in_any_view_and_nothing_outside_it() {
        let mut d = Damage::default();
        d.add(at(10.2, 20., 5., 5.));
        assert_eq!(d.pixels(Affine::IDENTITY, [100, 100], &[]), Some(vec![[8, 18, 10, 9]]));
        assert_eq!(d.pixels(Affine::scale(20.), [100, 100], &[]), Some(vec![]));
        assert_eq!(d.pixels(Affine::translate((-12., -22.)), [100, 100], &[]), Some(vec![[0, 0, 6, 5]]));
        d.add(Rect::new(0., 0., f64::NAN, 1.));
        assert_eq!(d.pixels(Affine::IDENTITY, [100, 100], &[]), None);
    }

    #[test]
    fn a_view_that_moved_bares_two_strips() {
        assert_eq!(bared([100, 80], [0, 0], 9.), vec![]);
        assert_eq!(bared([100, 80], [5, 0], 0.), vec![at(0., 0., 5., 80.)]);
        assert_eq!(bared([100, 80], [-5, 3], 2.), vec![at(93., 0., 7., 80.), at(0., 0., 100., 5.)]);
        let d = Damage::default();
        let strips = d.pixels(Affine::IDENTITY, [100, 80], &bared([100, 80], [-5, 3], 0.)).unwrap();
        assert_eq!(strips, [[95, 0, 5, 80], [0, 0, 100, 3]]);
    }

    #[test]
    fn a_small_box_is_drawn_finely_and_a_large_one_is_not_worth_it() {
        let f = |w, h| fineness(&[[0, 0, w, h]], [900, 900], 3);
        assert_eq!((f(300, 300), f(400, 400), f(600, 600), f(900, 600)), (Some(3), Some(2), Some(1), None));
        assert_eq!(fineness(&[], [900, 900], 3), Some(3));
    }
}
