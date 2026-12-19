// Renderer-neutral experiment. One store per stable series output.
// A revision identifies data. Placement and view changes never advance it.
use std::ops::Range;
pub type Point = [f64; 2];

pub enum Update<'a> {
    Replace {
        revision: u64,
        samples: Vec<Point>,
    },
    Patch {
        base: u64,
        revision: u64,
        start: usize,
        samples: &'a [Point],
    },
}
#[derive(Default)]
pub struct Series {
    pub samples: Vec<Point>,
    pub revision: u64,
}
impl Series {
    // A rejected delta requires a current snapshot from the producer.
    pub fn apply(&mut self, update: Update<'_>) -> Option<Range<usize>> {
        match update {
            Update::Replace { revision, samples } if revision > self.revision => {
                self.samples = samples;
                self.revision = revision;
                Some(0..self.samples.len())
            }
            Update::Patch {
                base,
                revision,
                start,
                samples,
            } if base == self.revision && revision > base => {
                let end = start.checked_add(samples.len())?;
                self.samples.get_mut(start..end)?.copy_from_slice(samples);
                self.revision = revision;
                Some(start..end)
            }
            _ => None,
        }
    }
}
#[derive(Clone, Copy)]
pub struct ViewDemand {
    pub zoom: f64,
}
impl ViewDemand {
    pub fn level(self) -> usize {
        assert!(self.zoom > 0. && self.zoom <= 16.);
        (0..=4).find(|&i| self.zoom <= (1 << i) as f64).unwrap()
    }
}
// Private cache metadata. Absent levels own no pairs or offsets.
#[derive(Default)]
pub struct Validity {
    built: bool,
    dirty: [u64; 4],
}
impl Validity {
    pub fn invalidate(&mut self, r: Range<usize>) {
        if self.built && !r.is_empty() {
            for block in r.start.saturating_sub(1) / 256..r.end.div_ceil(256).min(256) {
                self.dirty[block / 64] |= 1 << (block % 64);
            }
        }
    }
    pub fn current(&self) -> bool {
        self.built && self.dirty == [0; 4]
    }
    pub fn repair(&mut self, mut write: impl FnMut(Option<usize>)) {
        if !self.built {
            write(None);
        } else {
            for (i, mut bits) in self.dirty.into_iter().enumerate() {
                while bits != 0 {
                    write(Some(i * 64 + bits.trailing_zeros() as usize));
                    bits &= bits - 1;
                }
            }
        }
        self.built = true;
        self.dirty = [0; 4];
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revisions() {
        let mut s = Series::default();
        assert_eq!(
            s.apply(Update::Replace {
                revision: 3,
                samples: vec![[0., 1.]; 4]
            }),
            Some(0..4)
        );
        for (base, revision, start) in [(1, 4, 1), (3, 3, 1), (3, 4, 4), (3, 4, usize::MAX)] {
            assert!(
                s.apply(Update::Patch {
                    base,
                    revision,
                    start,
                    samples: &[[1., 2.]]
                })
                .is_none()
            );
        }
        assert_eq!(s.revision, 3);
        assert_eq!(
            s.apply(Update::Patch {
                base: 3,
                revision: 5,
                start: 1,
                samples: &[[1., 2.]]
            }),
            Some(1..2)
        );
        assert_eq!(s.samples[1], [1., 2.]);
    }
    #[test]
    fn deferred_repairs() {
        let mut v = Validity::default();
        v.invalidate(0..65536);
        assert!(!v.current());
        v.repair(|b| assert!(b.is_none()));
        for r in [0..1, 256..257, 256..257, 16384..16385, 65535..65536] {
            v.invalidate(r);
        }
        assert!(!v.current());
        let mut blocks = vec![];
        v.repair(|b| blocks.push(b.unwrap()));
        assert_eq!(blocks, [0, 1, 63, 64, 255]);
        assert!(v.current());
        v.repair(|_| panic!());
    }
    #[test]
    fn levels() {
        assert_eq!(
            [1., 1.01, 2., 2.01, 4., 4.01, 8., 8.01, 16.].map(|zoom| ViewDemand { zoom }.level()),
            [0, 1, 1, 2, 2, 3, 3, 4, 4]
        );
    }
}
