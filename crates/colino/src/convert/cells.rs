//! The leaf-sized cells of a region converted alone (ARCHITECTURE.md §5.1, ADR-0068).

use std::collections::BTreeSet;

use brodo::tree::Coord;

use super::CELL;

/// Cells, each by its place in cells along the axes, and the box that holds them.
#[derive(Debug)]
pub(crate) struct Cells {
    held: BTreeSet<[i64; 3]>,
    first: [i64; 3],
    last: [i64; 3],
}

impl Cells {
    /// The cells holding `voxels`, and those one further along any of the axes, whose points
    /// lie on the upper faces of the first.
    pub(crate) fn of(voxels: &[Coord]) -> Cells {
        let mut held = BTreeSet::new();
        for v in voxels {
            let c = v.map(|x| i64::from(x).div_euclid(CELL));
            held.extend((0..8).map(|k| [0, 1, 2].map(|a| c[a] + (k >> a & 1))));
        }
        let over = |start: i64, pick: fn(i64, i64) -> i64| {
            [0, 1, 2].map(|a| held.iter().map(|c| c[a]).fold(start, pick))
        };
        let (first, last) = (over(i64::MAX, i64::min), over(i64::MIN, i64::max));
        Cells { held, first, last }
    }

    pub(crate) fn holds(&self, cell: [i64; 3]) -> bool {
        self.held.contains(&cell)
    }

    /// The part of the box `first` to `last`, in cells, that may hold one of these; empty, its
    /// last before its first, where there is none.
    pub(super) fn clamped(&self, first: [i64; 3], last: [i64; 3]) -> ([i64; 3], [i64; 3]) {
        let at = [0, 1, 2];
        (at.map(|a| first[a].max(self.first[a])), at.map(|a| last[a].min(self.last[a])))
    }
}
