// Fixed source blocks share one endpoint. Each level starts packed. A changed
// block has a private repair slot so a longer answer never moves its neighbors.
use std::ops::Range;
pub type Point = [f64; 2];
pub const CAP: usize = 65536;
pub const BLOCK: usize = 256;
pub const STRIDE: usize = 2 * CAP;
const ERROR: f64 = 1. / 32.; // physical pixels
fn gap(p: Point) -> bool {
    p[1] > 1e20
}
fn error2(p: Point, a: Point, b: Point, z: f64) -> f64 {
    let (x, y) = ((p[0] - a[0]) * z, p[1] - a[1]);
    let (u, v) = ((b[0] - a[0]) * z, b[1] - a[1]);
    let t = ((x * u + y * v) / (u * u + v * v).max(f64::MIN_POSITIVE)).clamp(0., 1.);
    (x - t * u).powi(2) + (y - t * v).powi(2)
}
// Midpoint subdivision bounds recursion depth even for oscillatory input.
// Preserve every strict turn, plateau shoulder and gap, regardless of error.
fn emit(p: &[Point], a: usize, b: usize, z: f64, dpr: f64, out: &mut Vec<u32>) {
    if b > a + 1 && (a + 1..b).any(|i| error2(p[i], p[a], p[b], z) * dpr * dpr > ERROR * ERROR) {
        let m = (a + b) / 2;
        emit(p, a, m, z, dpr, out);
        emit(p, m, b, z, dpr, out);
    } else {
        out.push(a as u32 | (b as u32) << 16);
    }
}
fn encode(p: &[Point], block: usize, z: f64, dpr: f64, out: &mut Vec<u32>) {
    let mut a = block * BLOCK;
    let end = (a + BLOCK).min(p.len() - 1);
    for i in a + 1..=end {
        if gap(p[i - 1]) || gap(p[i]) {
            a = i;
            continue;
        }
        if i == end
            || gap(p[i + 1])
            || (p[i][1] - p[i - 1][1]).total_cmp(&0.) != (p[i + 1][1] - p[i][1]).total_cmp(&0.)
        {
            emit(p, a, i, z, dpr, out);
            a = i;
        }
    }
}
#[derive(Default)]
pub struct Tree {
    // Per level, each block stores just its GPU offset and segment count.
    pub levels: Vec<Vec<Range<u32>>>,
    pub packed: Vec<usize>,
}
impl Tree {
    pub fn update(
        &mut self,
        p: &[Point],
        r: Range<usize>,
        dpr: f64,
        fixed: bool,
        mut write: impl FnMut(usize, &[u32]),
    ) -> usize {
        assert!((2..=CAP).contains(&p.len()));
        let blocks = (p.len() - 1).div_ceil(BLOCK);
        let count = if fixed { 1 } else { 5 };
        let full = r == (0..p.len()) || self.levels.len() != count;
        let mut words = Vec::new();
        let mut work = 0;
        if full {
            self.levels.clear();
            self.packed.clear();
        }
        for k in 0..count {
            let z = if fixed { 16. } else { (1 << k) as f64 };
            let base = k * STRIDE;
            words.clear();
            if full {
                let mut ranges = Vec::with_capacity(blocks);
                for j in 0..blocks {
                    let start = words.len();
                    encode(p, j, z, dpr, &mut words);
                    ranges.push((base + start) as u32..(base + words.len()) as u32);
                }
                write(base, &words);
                self.packed.push(words.len());
                self.levels.push(ranges);
                work += blocks;
            } else {
                for j in r.start.saturating_sub(1) / BLOCK..r.end.div_ceil(BLOCK).min(blocks) {
                    words.clear();
                    encode(p, j, z, dpr, &mut words);
                    let dest = base + CAP + j * BLOCK;
                    self.levels[k][j] = dest as u32..(dest + words.len()) as u32;
                    write(dest, &words);
                    work += 1;
                }
            }
        }
        work
    }
    pub fn select(&self, z: f32) -> usize {
        assert!(z > 0. && z <= 16.);
        (0..self.levels.len())
            .find(|&k| z <= (1 << k) as f32)
            .unwrap_or(self.levels.len() - 1)
    }
    pub fn draws(&self, p: &[Point], z: f32, dx: f32, mut draw: impl FnMut(Range<u32>)) {
        let cols = &self.levels[self.select(z)];
        let x = |v: f64| (v - 408. - dx as f64) / z as f64 + 408.;
        let first = p.partition_point(|v| v[0] < x(-2.)).saturating_sub(1) / BLOCK;
        let end = p
            .partition_point(|v| v[0] <= x(962.))
            .div_ceil(BLOCK)
            .min(cols.len());
        let mut run = 0..0;
        for range in &cols[first..end] {
            if range.is_empty() {
                continue;
            }
            if range.start != run.end {
                if !run.is_empty() {
                    draw(run);
                }
                run = range.clone();
            } else {
                run.end = range.end;
            }
        }
        if !run.is_empty() {
            draw(run);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn build(points: &[Point], fixed: bool, dpr: f64) -> (Tree, Vec<u32>) {
        let mut t = Tree::default();
        let mut buf = vec![0; 5 * STRIDE];
        t.update(points, 0..points.len(), dpr, fixed, |o, w| {
            buf[o..o + w.len()].copy_from_slice(w)
        });
        (t, buf)
    }
    fn indices(t: &Tree, buf: &[u32], z: f32) -> Vec<u32> {
        t.levels[t.select(z)]
            .iter()
            .flat_map(|r| buf[r.start as usize..r.end as usize].iter().copied())
            .collect()
    }
    #[test]
    fn projected_error_and_visibility() {
        let mut points: Vec<Point> = (0..CAP)
            .map(|i| {
                let x = ((1 + i / 2) as f64).ln() * 78.;
                [x, 60. + 20. * (i as f64 * 0.013).sin()]
            })
            .collect();
        points[510][1] = 200.;
        points[511][1] = -100.;
        points[512][1] = 1e30;
        for fixed in [false, true] {
            for dpr in [1., 2.] {
                let (t, buf) = build(&points, fixed, dpr);
                for z in [1., 1.001, 2., 2.01, 4., 4.5, 8., 8.01, 16.] {
                    let mut covered = vec![false; CAP - 1];
                    let mut turns = vec![false; CAP];
                    for word in indices(&t, &buf, z) {
                        let (a, b) = ((word & 65535) as usize, (word >> 16) as usize);
                        assert!(a < b);
                        turns[a] = true;
                        turns[b] = true;
                        for i in a..b {
                            assert!(!covered[i]);
                            covered[i] = true;
                            assert!(
                                error2(points[i], points[a], points[b], z as f64) * dpr * dpr
                                    <= ERROR * ERROR + 1e-12
                            );
                        }
                    }
                    for i in 0..CAP - 1 {
                        assert_eq!(covered[i], !gap(points[i]) && !gap(points[i + 1]));
                    }
                    assert!(turns[510] && turns[511] && turns[513]);
                    for dx in [-999., -20., 0., 82., 1200.] {
                        let mut drawn = vec![false; CAP - 1];
                        t.draws(&points, z, dx, |r| {
                            for &pair in &buf[r.start as usize..r.end as usize] {
                                drawn[pair as usize & 65535..(pair >> 16) as usize].fill(true);
                            }
                        });
                        let x = |i: usize| (points[i][0] - 408.) * z as f64 + 408. + dx as f64;
                        for i in 0..CAP - 1 {
                            if covered[i] && x(i + 1) >= 0. && x(i) <= 960. {
                                assert!(drawn[i]);
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn repaired_levels_match_fresh_build() {
        let mut p: Vec<_> = (0..1050)
            .map(|i| [i as f64 / 2., (i % 47) as f64])
            .collect();
        for fixed in [false, true] {
            let (mut t, mut buf) = build(&p, fixed, 2.);
            for r in [0..1, 256..257, 250..260, 1049..1050, 512..1024, 512..513] {
                for point in &mut p[r.clone()] {
                    point[1] = if gap(*point) { 4. } else { 1e30 };
                }
                let work = t.update(&p, r.clone(), 2., fixed, |o, w| {
                    buf[o..o + w.len()].copy_from_slice(w)
                });
                if r == (256..257) {
                    assert_eq!(work, if fixed { 2 } else { 10 });
                }
                let (fresh, other) = build(&p, fixed, 2.);
                for z in [1., 2., 4., 8., 16.] {
                    assert_eq!(indices(&t, &buf, z), indices(&fresh, &other, z));
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn scattered_repairs_measure_draw_fragmentation() {
    let mut points: Vec<_> = (0..CAP)
        .map(|i| [816. * i as f64 / CAP as f64, 91.])
        .collect();
    let mut tree = Tree::default();
    tree.update(&points, 0..CAP, 1., false, |_, _| {});
    let calls = |t: &Tree, p: &[Point]| {
        let mut n = 0;
        t.draws(p, 1., 72., |_| n += 1);
        n
    };
    assert_eq!(calls(&tree, &points), 1);
    for block in (0..256).step_by(2) {
        let k = block * BLOCK + 10;
        points[k][1] = 44.;
        assert_eq!(tree.update(&points, k..k + 1, 1., false, |_, _| {}), 5);
        if [0, 14, 62, 254].contains(&block) {
            println!(
                "{} scattered edits: {} draws",
                1 + block / 2,
                calls(&tree, &points)
            );
        }
    }
    assert_eq!(calls(&tree, &points), 256);
    tree.update(&points, 0..CAP, 1., false, |_, _| {});
    assert_eq!(calls(&tree, &points), 1);
}
