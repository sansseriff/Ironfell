//! A set that stays a sorted vector while small (EN-18b).
//!
//! Most of the graph's per-entry sets hold one to three entries, and a
//! `BTreeSet` allocates a whole node (eleven slots) for even one, so these
//! sets cost several times their contents and are copied that way into every
//! edit plan's scratch. A sorted vector sized to its contents holds the
//! common case; a set past `SPILL` entries moves to a `BTreeSet`, so a leaf
//! read by thousands of cells still inserts in `O(log n)`.

use std::collections::BTreeSet;

/// Past this many entries, the set is a `BTreeSet`.
const SPILL: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SmallSet<T: Ord> {
    /// Sorted, no repeats, capacity sized to the contents.
    Small(Vec<T>),
    Large(BTreeSet<T>),
}

impl<T: Ord> Default for SmallSet<T> {
    fn default() -> Self {
        SmallSet::Small(Vec::new())
    }
}

impl<T: Ord> SmallSet<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `v`; whether it was absent.
    pub fn insert(&mut self, v: T) -> bool {
        match self {
            SmallSet::Small(vec) => match vec.binary_search(&v) {
                Ok(_) => false,
                Err(i) if vec.len() < SPILL => {
                    vec.reserve_exact(1);
                    vec.insert(i, v);
                    true
                }
                Err(_) => {
                    let mut set: BTreeSet<T> = std::mem::take(vec).into_iter().collect();
                    set.insert(v);
                    *self = SmallSet::Large(set);
                    true
                }
            },
            SmallSet::Large(set) => set.insert(v),
        }
    }

    /// Removes `v`; whether it was present.
    pub fn remove(&mut self, v: &T) -> bool {
        match self {
            SmallSet::Small(vec) => match vec.binary_search(v) {
                Ok(i) => {
                    vec.remove(i);
                    if vec.capacity() > 2 * vec.len() + 2 {
                        vec.shrink_to_fit();
                    }
                    true
                }
                Err(_) => false,
            },
            SmallSet::Large(set) => {
                let gone = set.remove(v);
                if gone && set.len() <= SPILL / 2 {
                    let mut vec = Vec::with_capacity(set.len());
                    vec.extend(std::mem::take(set));
                    *self = SmallSet::Small(vec);
                }
                gone
            }
        }
    }

    pub fn contains(&self, v: &T) -> bool {
        match self {
            SmallSet::Small(vec) => vec.binary_search(v).is_ok(),
            SmallSet::Large(set) => set.contains(v),
        }
    }

    pub fn len(&self) -> usize {
        match self {
            SmallSet::Small(vec) => vec.len(),
            SmallSet::Large(set) => set.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&mut self) {
        *self = SmallSet::default();
    }

    /// The entries of `self` not in `other`, in order.
    pub fn difference<'a>(&'a self, other: &'a SmallSet<T>) -> impl Iterator<Item = &'a T> + 'a {
        self.iter().filter(move |v| !other.contains(v))
    }

    /// In order.
    pub fn iter(&self) -> Iter<'_, T> {
        match self {
            SmallSet::Small(vec) => Iter::Small(vec.iter()),
            SmallSet::Large(set) => Iter::Large(set.iter()),
        }
    }
}

impl<T: Ord> FromIterator<T> for SmallSet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut vec: Vec<T> = iter.into_iter().collect();
        vec.sort();
        vec.dedup();
        if vec.len() > SPILL {
            SmallSet::Large(vec.into_iter().collect())
        } else {
            vec.shrink_to_fit();
            SmallSet::Small(vec)
        }
    }
}

impl<T: Ord> Extend<T> for SmallSet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        for v in iter {
            self.insert(v);
        }
    }
}

#[derive(Clone)]
pub enum Iter<'a, T> {
    Small(std::slice::Iter<'a, T>),
    Large(std::collections::btree_set::Iter<'a, T>),
}

impl<'a, T> Iterator for Iter<'a, T> {
    type Item = &'a T;
    fn next(&mut self) -> Option<&'a T> {
        match self {
            Iter::Small(it) => it.next(),
            Iter::Large(it) => it.next(),
        }
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Iter::Small(it) => it.size_hint(),
            Iter::Large(it) => it.size_hint(),
        }
    }
}

impl<'a, T: Ord> IntoIterator for &'a SmallSet<T> {
    type Item = &'a T;
    type IntoIter = Iter<'a, T>;
    fn into_iter(self) -> Iter<'a, T> {
        self.iter()
    }
}

impl<T: Ord> IntoIterator for SmallSet<T> {
    type Item = T;
    type IntoIter = IntoIter<T>;
    fn into_iter(self) -> IntoIter<T> {
        match self {
            SmallSet::Small(vec) => IntoIter::Small(vec.into_iter()),
            SmallSet::Large(set) => IntoIter::Large(set.into_iter()),
        }
    }
}

pub enum IntoIter<T> {
    Small(std::vec::IntoIter<T>),
    Large(std::collections::btree_set::IntoIter<T>),
}

impl<T> Iterator for IntoIter<T> {
    type Item = T;
    fn next(&mut self) -> Option<T> {
        match self {
            IntoIter::Small(it) => it.next(),
            IntoIter::Large(it) => it.next(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spills_and_returns_in_order() {
        let mut s = SmallSet::new();
        for i in (0..100).rev() {
            assert!(s.insert(i));
            assert!(!s.insert(i));
        }
        assert!(matches!(s, SmallSet::Large(_)));
        assert!(s.iter().copied().eq(0..100));
        for i in 0..90 {
            assert!(s.remove(&i));
            assert!(!s.remove(&i));
        }
        assert!(matches!(s, SmallSet::Small(_)));
        assert!(s.iter().copied().eq(90..100));
        assert!(s.contains(&95) && !s.contains(&5));
    }
}
