//! The small discrete variation layer (plans/specs/patches.md §3, `EN-15`):
//! patches over a finite unordered axis. A patch names a region of the
//! axis (some of its values, or all of them) and sets some fields there.
//! At a point, a field takes its value from the narrowest patch that covers
//! the point and sets the field; among patches no narrower than each other,
//! the later one. Domains are a handful of names, so everything here walks
//! finite sets directly.
//!
//! Machine states are the one axis today (machine.rs). Ordered axes
//! (slides, takes) come with `EN-16`, respecified from
//! plans/notes/setups-lines-and-runs.md.

use crate::id::NodeId;
use std::collections::BTreeSet;

/// Where a patch applies: some of the axis's values, or every one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Region {
    All,
    Of(BTreeSet<String>),
}

impl Region {
    /// `*`, or names separated by spaces.
    pub fn parse(text: &str) -> Region {
        if text.trim() == "*" {
            return Region::All;
        }
        Region::Of(text.split_whitespace().map(str::to_owned).collect())
    }

    pub fn print(&self) -> String {
        match self {
            Region::All => "*".into(),
            Region::Of(s) => s.iter().cloned().collect::<Vec<_>>().join(" "),
        }
    }

    pub fn only(value: &str) -> Region {
        Region::Of([value.to_owned()].into())
    }

    pub fn contains(&self, value: &str) -> bool {
        match self {
            Region::All => true,
            Region::Of(s) => s.contains(value),
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Region::Of(s) if s.is_empty())
    }

    /// The values it covers, of `domain`.
    pub fn values(&self, domain: &[String]) -> BTreeSet<String> {
        domain.iter().filter(|v| self.contains(v)).cloned().collect()
    }

    /// Whether it covers fewer of `domain` than `other` does, all of them
    /// in `other` (nested and narrower).
    pub fn narrower(&self, other: &Region, domain: &[String]) -> bool {
        let (a, b) = (self.values(domain), other.values(domain));
        a.len() < b.len() && a.is_subset(&b)
    }

    /// The same values of `domain`.
    pub fn same(&self, other: &Region, domain: &[String]) -> bool {
        self.values(domain) == other.values(domain)
    }

    pub fn with(&self, value: &str) -> Region {
        match self {
            Region::All => Region::All,
            Region::Of(s) => Region::Of(s.iter().cloned().chain([value.to_owned()]).collect()),
        }
    }

    /// Without `value`: `*` becomes the rest of `domain`.
    pub fn without(&self, value: &str, domain: &[String]) -> Region {
        Region::Of(self.values(domain).into_iter().filter(|v| v != value).collect())
    }

    /// The same region with `old` renamed `new`.
    pub fn renamed(&self, old: &str, new: &str) -> Region {
        match self {
            Region::All => Region::All,
            Region::Of(s) => Region::Of(s.iter().map(|v| if v == old { new.to_owned() } else { v.clone() }).collect()),
        }
    }
}

/// One patch: its node, region and the fields it sets, in authored order.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub id: NodeId,
    pub region: Region,
    pub fields: BTreeSet<String>,
}

/// The patch `field` takes its value from at `at`: of those covering `at`
/// and setting `field`, the narrowest; among those none is narrower than,
/// the last. `None`: the field's base value.
pub fn winner<'a>(patches: &'a [Patch], domain: &[String], at: &str, field: &str) -> Option<&'a Patch> {
    let cover: Vec<&Patch> = patches.iter().filter(|p| p.region.contains(at) && p.fields.contains(field)).collect();
    cover.iter().copied().filter(|p| !cover.iter().any(|q| q.region.narrower(&p.region, domain))).last()
}

/// Patches covering `at` and setting `field` that neither wins nor is
/// narrower or wider than the winner: an overlap that only patch order
/// settles (the inspector flags it).
pub fn ties<'a>(patches: &'a [Patch], domain: &[String], at: &str, field: &str) -> Vec<&'a Patch> {
    let Some(w) = winner(patches, domain, at, field) else { return Vec::new() };
    patches
        .iter()
        .filter(|p| p.id != w.id && p.region.contains(at) && p.fields.contains(field))
        .filter(|p| !p.region.narrower(&w.region, domain) && !w.region.narrower(&p.region, domain))
        .collect()
}

/// An arrow `x → y`'s patches: those that start applying (cover `y`, not
/// `x`) and those that stop (cover `x`, not `y`). Which fields differ is
/// the caller's, from the values both ends resolve to.
pub fn arrow(patches: &[Patch], x: &str, y: &str) -> (Vec<NodeId>, Vec<NodeId>) {
    let ids = |a: &str, b: &str| patches.iter().filter(|p| p.region.contains(a) && !p.region.contains(b)).map(|p| p.id).collect();
    (ids(y, x), ids(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: u64, region: &str, fields: &[&str]) -> Patch {
        Patch { id: NodeId::from_raw(id), region: Region::parse(region), fields: fields.iter().map(|f| f.to_string()).collect() }
    }

    #[test]
    fn the_narrowest_patch_wins_and_order_breaks_ties() {
        let domain: Vec<String> = ["ice", "water", "steam"].map(String::from).to_vec();
        let ps = [p(1, "*", &["colour"]), p(2, "ice water", &["colour"]), p(3, "water steam", &["colour", "motion"]), p(4, "water", &["motion"])];
        let w = |at, f| winner(&ps, &domain, at, f).map(|p| p.id.raw());
        assert_eq!(w("ice", "colour"), Some(2));
        // {ice, water} and {water, steam} overlap at water: the later wins.
        assert_eq!(w("water", "colour"), Some(3));
        assert_eq!(ties(&ps, &domain, "water", "colour").iter().map(|p| p.id.raw()).collect::<Vec<_>>(), vec![2]);
        assert_eq!(w("steam", "colour"), Some(3));
        assert_eq!(w("water", "motion"), Some(4));
        assert_eq!(w("ice", "motion"), None);
        // `*` names every state, so {ice, water} is narrower.
        assert!(Region::parse("ice water").narrower(&Region::All, &domain));
        assert_eq!(arrow(&ps, "ice", "steam"), (vec![NodeId::from_raw(3)], vec![NodeId::from_raw(2)]));
    }
}
