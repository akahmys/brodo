//! Dilation and erosion of a topology (ARCHITECTURE.md §8.1, ADR-0025), on whole leaves:
//! a leaf holds no per-voxel mask, so every voxel of a leaf or tile is active.
//!
//! The space is cut into leaf-sized cells, each wholly a leaf, part of a tile, or the
//! background. From a voxel of one cell to the nearest voxel of another, d cells away along
//! an axis, are (|d| − 1)·8 + 1 steps along it: the steps of a 26-connected walk are the
//! largest over the axes, of a 6-connected walk their sum. Dilating by k adds a leaf at
//! every background cell within k steps of an active one; eroding by k removes every leaf
//! within k steps of a background cell, splitting a larger tile where its cells must go.
//! Both decide on the topology given, and return the edited one with its `Remap`.
//!
//! Values are dilated and eroded on a fixed topology (`values`): each leaf voxel takes the largest,
//! or smallest, value of itself and its 6 or 26 neighbours, k times over, by a total order
//! (ADR-0025's amendment of 2026-12-13), so that the result does not depend on the order
//! the neighbours are read in. The 26 neighbours' cube is taken along x, then y, then z,
//! 3 voxels each; the 6 neighbours' cross, not a product along the axes, is folded whole.
//! Tiles and the background are read, never written.

use std::collections::BTreeSet;

use brodo::error::{NodeKind, TreeError};
use brodo::topology::{Location, Path, Remap, Topology};
use brodo::tree::Coord;

use crate::analysis::Connectivity;
use crate::coords::{LEAF_EDGE, coord};

/// Voxels along a cell's edge: a leaf's.
const CELL: i64 = LEAF_EDGE;

/// The steps from a voxel of a cell to the nearest voxel of a cell `d` cells away.
fn steps(d: [i64; 3], conn: Connectivity) -> i64 {
    let along = d.map(|c| if c == 0 { 0 } else { (c.abs() - 1) * CELL + 1 });
    match conn {
        Connectivity::Six => along.iter().sum(),
        Connectivity::TwentySix => along.into_iter().max().unwrap_or(0),
    }
}

/// The furthest a cell within k steps can lie, in cells along one axis.
fn reach(k: u32) -> i64 {
    if k == 0 { 0 } else { (i64::from(k) - 1) / CELL + 1 }
}

/// Whether `visit` holds for an offset, in cells, of another cell within k steps of a
/// cell: the offsets are taken shell by shell outwards, each shell the cells `rho` from the
/// cell along their farthest axis, so that the first offset `visit` holds for ends it, and
/// no list of them is made.
fn any_within(k: u32, conn: Connectivity, mut visit: impl FnMut([i64; 3]) -> bool) -> bool {
    for rho in 1..=reach(k) {
        for z in -rho..=rho {
            for y in -rho..=rho {
                let on_shell = z.abs() == rho || y.abs() == rho;
                let xs: Vec<i64> = if on_shell { (-rho..=rho).collect() } else { vec![-rho, rho] };
                for x in xs {
                    if steps([x, y, z], conn) <= i64::from(k) && visit([x, y, z]) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// A cell's origin from its index, or nothing beyond the `i32` range.
fn origin(cell: [i64; 3]) -> Option<Coord> {
    let [x, y, z] = cell.map(|c| c.checked_mul(CELL));
    coord([x?, y?, z?])
}

fn index(v: Coord) -> [i64; 3] {
    v.map(|c| i64::from(c).div_euclid(CELL))
}

fn add(a: [i64; 3], b: [i64; 3]) -> [i64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// The cells of the active regions, by index range: a leaf's one cell, a tile's box of them.
fn regions(t: &Topology) -> Result<Vec<([i64; 3], i64)>, TreeError> {
    let mut out: Vec<([i64; 3], i64)> = t
        .leaf_numbers()
        .map(|n| t.leaf_origin(n).map(|o| (index(o), 1)))
        .collect::<Result<_, _>>()?;
    for n in t.tile_numbers() {
        let (level, o) = t.tile(n)?;
        out.push((index(o), i64::from(level.edge()) / CELL));
    }
    Ok(out)
}

/// Each cell outside the box of `side` cells at `lo` and within k steps of it, visiting only
/// the shell around it, never its inside.
fn around(lo: [i64; 3], side: i64, k: u32, conn: Connectivity, mut visit: impl FnMut([i64; 3])) {
    let r = reach(k);
    let hi = lo.map(|c| c + side);
    // The cells' distance in cells from the box along each axis, zero within it.
    let gap = |c: i64, axis: usize| {
        if c < lo[axis] {
            c - lo[axis]
        } else if c >= hi[axis] {
            c - hi[axis] + 1
        } else {
            0
        }
    };
    for z in lo[2] - r..hi[2] + r {
        for y in lo[1] - r..hi[1] + r {
            let inside = gap(y, 1) == 0 && gap(z, 2) == 0;
            let xs: Vec<i64> = if inside {
                (lo[0] - r..lo[0]).chain(hi[0]..hi[0] + r).collect()
            } else {
                (lo[0] - r..hi[0] + r).collect()
            };
            for x in xs {
                if steps([gap(x, 0), gap(y, 1), gap(z, 2)], conn) <= i64::from(k) {
                    visit([x, y, z]);
                }
            }
        }
    }
}

/// How far, and by which neighbours, a morphology reaches (ADR-0035): taken by `dilate`,
/// `erode`, `dilate_values` and `erode_values`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Morphology {
    /// The neighbours one step reaches.
    pub connectivity: Connectivity,
    /// The steps taken, k.
    pub steps: u32,
}

impl Morphology {
    /// `steps` steps, each to the neighbours `connectivity` names.
    pub const fn new(connectivity: Connectivity, steps: u32) -> Morphology {
        Morphology { connectivity, steps }
    }

    /// The same morphology, by `connectivity`.
    #[must_use]
    pub const fn with_connectivity(self, connectivity: Connectivity) -> Morphology {
        Morphology { connectivity, ..self }
    }

    /// The same morphology, `steps` steps.
    #[must_use]
    pub const fn with_steps(self, steps: u32) -> Morphology {
        Morphology { steps, ..self }
    }
}

/// The topology with a leaf at every background cell within k = `m.steps` steps, by
/// `m.connectivity`, of a leaf or tile, none
/// beyond the `i32` range. It makes as many leaves as k asks, and holds them while it does,
/// about a k³/512th of a region's shell for each region. A dilation whose new leaves a
/// `u32` could not number is refused as `TreeError::ArenaFull(NodeKind::Leaf)` before any is
/// made, the count bounded by the cells of every region's shell, overlaps counted twice, or
/// by those of the box holding the regions grown by k's reach and kept to the range,
/// whichever is fewer: one whose leaves would fit may be refused when that bound does not.
/// One that merely needs more memory than there is is not refused.
pub fn dilate(t: &Topology, m: &Morphology) -> Result<(Topology, Remap), TreeError> {
    let (conn, k) = (m.connectivity, m.steps);
    within_count(&regions(t)?, k)?;
    let mut e = t.edit();
    for o in grown(t, conn, k)? {
        e.activate(o)?;
    }
    e.commit()
}

/// The cells of the box holding `regions`, its least and its greatest bound, excluded;
/// nothing for none.
fn bounds(regions: &[([i64; 3], i64)]) -> Option<([i64; 3], [i64; 3])> {
    let mut it = regions.iter();
    let (lo, side) = it.next()?;
    let mut b = (*lo, lo.map(|c| c + side));
    for (lo, side) in it {
        b.0 = [0, 1, 2].map(|k| b.0[k].min(lo[k]));
        b.1 = [0, 1, 2].map(|k| b.1[k].max(lo[k] + side));
    }
    Some(b)
}

/// Refuses, before any is made, a dilation by k whose new leaves could be more than a
/// `u32` numbers: at most the cells of every region's shell, and at most those of the box
/// holding them grown by k's reach and kept to the `i32` range.
fn within_count(regions: &[([i64; 3], i64)], k: u32) -> Result<(), TreeError> {
    let r = reach(k);
    let wide = |n: i64| u128::try_from(n).unwrap_or(0);
    let cube = |n: i64| wide(n).saturating_mul(wide(n)).saturating_mul(wide(n));
    let shells = regions.iter().fold(0_u128, |sum, (_, side)| {
        sum.saturating_add(cube(side + 2 * r).saturating_sub(cube(*side)))
    });
    let (first, last) = (i64::from(i32::MIN) / CELL, i64::from(i32::MAX) / CELL + 1);
    let grown = bounds(regions).map_or(0, |(lo, hi)| {
        (0..3).fold(1_u128, |v, k| {
            let side = (hi[k] + r).min(last) - (lo[k] - r).max(first);
            v.saturating_mul(wide(side))
        })
    });
    if shells.min(grown) > u128::from(u32::MAX) {
        return Err(TreeError::ArenaFull(NodeKind::Leaf));
    }
    Ok(())
}

/// The origins of the background cells dilating by k makes leaves. The cells are looked up
/// in order, each from the regions of the last (ARCHITECTURE.md §4.4).
fn grown(t: &Topology, conn: Connectivity, k: u32) -> Result<BTreeSet<Coord>, TreeError> {
    let mut cells = BTreeSet::new();
    let mut path = Path::default();
    for (lo, side) in regions(t)? {
        around(lo, side, k, conn, |c| {
            if let Some(o) =
                origin(c).filter(|o| t.locate_on(&mut path, *o) == Location::Background)
            {
                cells.insert(o);
            }
        });
    }
    Ok(cells)
}

/// Whether a background cell, or the space beyond the `i32` range, lies within k steps;
/// the nearest are looked at first, so a cell by the background is found at once, each from
/// the regions `path` last visited.
fn near_background(
    t: &Topology,
    path: &mut Path,
    cell: [i64; 3],
    k: u32,
    conn: Connectivity,
) -> bool {
    any_within(k, conn, |d| {
        origin(add(cell, d)).is_none_or(|o| t.locate_on(path, o) == Location::Background)
    })
}

/// The topology without every leaf within k = `m.steps` steps, by `m.connectivity`, of a
/// background cell, the space beyond
/// the `i32` range counted as background; a larger tile is split where its cells within
/// reach must go.
pub fn erode(t: &Topology, m: &Morphology) -> Result<(Topology, Remap), TreeError> {
    let (conn, k) = (m.connectivity, m.steps);
    // Every cell of the box holding the regions lies within its widest side's steps of the
    // background beyond it: a larger k removes no more.
    let widest =
        bounds(&regions(t)?).map_or(0, |(lo, hi)| (0..3).map(|a| hi[a] - lo[a]).max().unwrap_or(0));
    let k = u32::try_from(widest.saturating_mul(CELL)).map_or(k, |w| k.min(w));
    let (leaves, split) = removed(t, conn, k)?;
    let mut e = t.edit();
    for o in &split {
        e.split_tile(*o)?;
    }
    for o in leaves.iter().chain(&split) {
        e.deactivate(*o)?;
    }
    e.commit()
}

/// The origins of the leaves eroding by k removes, and of the tile cells it splits off and
/// removes.
fn removed(
    t: &Topology,
    conn: Connectivity,
    k: u32,
) -> Result<(Vec<Coord>, BTreeSet<Coord>), TreeError> {
    let mut leaves = Vec::new();
    let mut path = Path::default();
    for n in t.leaf_numbers() {
        let o = t.leaf_origin(n)?;
        if near_background(t, &mut path, index(o), k, conn) {
            leaves.push(o);
        }
    }
    // A tile's cells that can lie within reach of the background: those within reach of
    // its faces, the inside shell of its box.
    let r = reach(k);
    let mut split = BTreeSet::new();
    for n in t.tile_numbers() {
        let (level, o) = t.tile(n)?;
        let (lo, side) = (index(o), i64::from(level.edge()) / CELL);
        let edge = |c: i64| c < r || c >= side - r;
        for z in 0..side {
            for y in 0..side {
                let xs: Vec<i64> = if edge(y) || edge(z) {
                    (0..side).collect()
                } else {
                    (0..r).chain(side - r..side).collect()
                };
                for x in xs {
                    let cell = add(lo, [x, y, z]);
                    if near_background(t, &mut path, cell, k, conn) {
                        split.extend(origin(cell));
                    }
                }
            }
        }
    }
    Ok((leaves, split))
}

mod values;

pub use values::{Ordered, dilate_values, erode_values};

#[cfg(test)]
mod tests;
