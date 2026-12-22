// Data-anchored intervals. A translation changes only the submitted range.
// Stable slots let a Y edit rewrite only the intersecting intervals.
type Point = [f64; 2];
use std::ops::Range;
#[derive(Default)]
pub struct Level {
    bins: Vec<(Range<usize>, usize)>,
    pub indices: Vec<usize>,
    density: f64,
}
pub fn gap(p: Point) -> bool {
    p[1] > 1e20
}
impl Level {
    pub fn invalidate(&mut self) {
        self.bins.clear();
    }
    pub fn update(&mut self, points: &[Point], density: f64, dirty: Range<usize>) -> Range<usize> {
        if self.bins.is_empty() || self.density != density {
            self.density = density;
            self.bins.clear();
            self.indices.clear();
            let mut i = 0;
            while i < points.len() {
                let start = i;
                let col = (points[i][0] * density).floor();
                i += 1;
                while i < points.len()
                    && gap(points[i]) == gap(points[start])
                    && (points[i][0] * density).floor() == col
                {
                    i += 1;
                }
                let offset = self.indices.len();
                self.bins.push((start..i, offset));
                self.indices.resize(offset + (i - start).min(4), 0);
            }
        }
        let first = self.bins.partition_point(|(r, _)| r.end <= dirty.start);
        let end = self.bins.partition_point(|(r, _)| r.start < dirty.end);
        for (r, offset) in &self.bins[first..end] {
            let out = &mut self.indices[*offset..*offset + r.len().min(4)];
            if r.len() <= 4 {
                for (dst, i) in out.iter_mut().zip(r.clone()) {
                    *dst = i;
                }
            } else {
                // Include the inner extrema even for a monotone run. This
                // keeps indices distinct and the slot count independent of Y.
                let mut lo = r.start + 1;
                let mut hi = lo;
                for j in r.start + 2..r.end - 1 {
                    if points[j][1] < points[lo][1] {
                        lo = j;
                    }
                    if points[j][1] >= points[hi][1] {
                        hi = j;
                    }
                }
                out.copy_from_slice(&[r.start, lo.min(hi), lo.max(hi), r.end - 1]);
            }
        }
        self.bins[first].1..self.bins.get(end).map_or(self.indices.len(), |b| b.1)
    }
    pub fn visible(&self, points: &[Point], left: f64, right: f64) -> Range<usize> {
        let start = self
            .indices
            .partition_point(|&i| points[i][0] < left)
            .saturating_sub(1);
        let end = self
            .indices
            .partition_point(|&i| points[i][0] <= right)
            .min(self.indices.len() - 1);
        start..end
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordered_extrema_gaps_and_repairs() {
        let mut points: Vec<_> = (0..4096)
            .map(|i| [(i / 2) as f64 / 64., ((i * 97) % 101) as f64])
            .collect();
        points[50][1] = 1e30;
        points[201][1] = 250.;
        points[208][1] = -150.;
        for density in [1., 2., 4., 16., 256.] {
            let mut level = Level::default();
            level.update(&points, density, 0..points.len());
            assert!(level.indices.windows(2).all(|w| w[0] < w[1]));
            for i in [49, 50, 51, 201, 208] {
                assert!(level.indices.contains(&i));
            }
            for (r, start) in &level.bins {
                let ids = &level.indices[*start..*start + r.len().min(4)];
                for sign in [-1., 1.] {
                    let max = |i: usize| points[i][1] * sign;
                    assert_eq!(
                        r.clone().map(max).fold(f64::NEG_INFINITY, f64::max),
                        ids.iter()
                            .copied()
                            .map(max)
                            .fold(f64::NEG_INFINITY, f64::max)
                    );
                }
            }
            points[451][1] += 1000.;
            level.update(&points, density, 451..452);
            let mut fresh = Level::default();
            fresh.update(&points, density, 0..points.len());
            assert_eq!(fresh.indices, level.indices);
            for (a, b) in [(-2., -1.), (1.23, 7.1), (30., 40.), (35., 36.)] {
                let selected = level.visible(&points, a, b);
                for (i, w) in level.indices.windows(2).enumerate() {
                    assert_eq!(
                        selected.contains(&i),
                        points[w[1]][0] >= a && points[w[0]][0] <= b
                    );
                }
            }
        }
    }

    #[test]
    fn logarithmic_x_and_gap_invalidation() {
        let mut samples: Vec<_> = (1..=65536)
            .map(|i| [(i as f64).log10() * 120., 1.])
            .collect();
        let mut level = Level::default();
        samples[61020][1] = 100.;
        samples[61021][1] = -100.;
        level.update(&samples, 1., 0..samples.len());
        assert!(level.indices.len() < 4 * 580);
        for i in [0, 61020, 61021, 65535] {
            assert!(level.indices.contains(&i));
        }
        samples[61022][1] = 1e30;
        level.invalidate();
        level.update(&samples, 1., 0..samples.len());
        assert!(level.indices.windows(3).any(|w| w == [61021, 61022, 61023]));
        let mut fresh = Level::default();
        fresh.update(&samples, 2., 0..samples.len());
        level.update(&samples, 2., 0..samples.len());
        assert_eq!(fresh.indices, level.indices);
    }
}
