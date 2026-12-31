//! Topology analysis (ARCHITECTURE.md §8.1, ADR-0013): connected components of the voxels
//! whose value meets a condition, tiles and the background included, flood fill, and the
//! Euler characteristic (`euler`, ADR-0024).
//!
//! The units joined are the components of each leaf's voxels, tiles, the empty places of
//! lower nodes (8³) and upper nodes (128³), the empty regions at the root, as runs between
//! the root's keys within their bounding box, and the unbounded outside. Two units are
//! joined when both meet the condition and they touch: across a face (6-connectivity), or
//! across a face, an edge or a corner (26-connectivity). Touching regions are found by
//! descending the levels with an explicit stack: a pair of regions of one size, or a region
//! against a uniform unit. A leaf's components are found first, every leaf in parallel on a
//! mask of its voxels.

use std::collections::BTreeMap;

use brodo::error::FieldError;
use brodo::field::{Field, Value, leaf_place};
use brodo::topology::{LeafNumber, Location, TileNumber, Topology};
use brodo::tree::{Coord, TileLevel};
use brodo::tree::{LEAF_LOG2, LOWER_SPAN_LOG2, UPPER_SPAN_LOG2};

use crate::error::AnalysisError;

mod euler;
mod leaves;
mod root;
mod units;
mod walk;

pub use euler::euler;
use leaves::Leaves;
use root::{RootRegion, RootRegions};
use units::Units;
use walk::{Runs, Walk, local};

/// Which neighbours touch; another may be added, such as 18 neighbours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Connectivity {
    /// Across a face: 6 neighbours.
    Six,
    /// Across a face, an edge or a corner: 26 neighbours.
    TwentySix,
}

impl Connectivity {
    fn offsets(self) -> Vec<[i32; 3]> {
        let all =
            (-1..=1_i32).flat_map(|z| (-1..=1).flat_map(move |y| (-1..=1).map(move |x| [x, y, z])));
        all.filter(|d| {
            let n: i32 = d.iter().map(|c: &i32| c.abs()).sum();
            n > 0 && (self == Connectivity::TwentySix || n == 1)
        })
        .collect()
    }

    /// How many coordinates two touching regions may differ in.
    fn reach(self) -> i64 {
        match self {
            Connectivity::Six => 1,
            Connectivity::TwentySix => 3,
        }
    }
}

/// A voxel's label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Label {
    /// The component, numbered in the order of its first unit: the outside, then each
    /// leaf's voxels by leaf number, x fastest, then the tiles by tile number, then the
    /// empty regions. A component holding the outside is component 0.
    Component(u32),
    /// The voxel's value does not meet the condition.
    Excluded,
}

/// log2 of a region's edge at each level: a root region, a lower node's, a leaf's, a voxel.
const LOG: [u32; 4] = [UPPER_SPAN_LOG2, LOWER_SPAN_LOG2, LEAF_LOG2, 0];

/// A root region's coordinates: a voxel's shifted by a root region's log2 edge.
type Region = [i64; 3];

fn region_of(v: Coord) -> Region {
    v.map(|c| i64::from(c >> LOG[0]))
}

/// Whether an offset's first non-zero component is positive: each touching pair once.
fn is_forward(e: &[i32; 3]) -> bool {
    e.iter().find(|x| **x != 0).is_some_and(|x| *x > 0)
}

/// The offsets that are forward (`is_forward`).
fn forward(offsets: &[[i32; 3]]) -> impl Iterator<Item = &[i32; 3]> {
    offsets.iter().filter(|e| is_forward(e))
}

/// The components of a topology and field under a condition.
#[derive(Debug, Clone)]
pub struct Labels {
    stamp: u64,
    /// Each leaf voxel's label, `EXCLUDED` or its component's number, by leaf number and
    /// then x fastest: 4 bytes a voxel.
    voxels: Vec<u32>,
    /// Each unit's label.
    labels: Vec<u32>,
    tile_base: u32,
    /// Each node's empty places, by level and the node's origin.
    empty: BTreeMap<(usize, Coord), Runs>,
    root: RootRegions,
    outside: u32,
    count: u32,
}

/// Refuses a topology whose units, the outside, each leaf voxel and each tile, a `u32` does
/// not number, before any is made. The units made are fewer: a leaf's components, no two
/// of them touching, are at most half its voxels, and one unit stands for every voxel not
/// meeting the condition.
fn fits_units(leaves: usize, tiles: usize) -> Result<(), AnalysisError> {
    let wide = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
    let units = wide(leaves).saturating_mul(512).saturating_add(wide(tiles)).saturating_add(1);
    if units > u64::from(u32::MAX) { Err(AnalysisError::TooLarge) } else { Ok(()) }
}

/// Labels the voxels of `f` whose value meets `meets`, with the given connectivity.
/// `meets` is `Sync`, as `euler`'s is, so that it may be asked from several threads
/// (ADR-0035).
///
/// Refused as `TooLarge`, before any label is made, when the outside, 512 units for each
/// leaf and one for each tile are more than a `u32` numbers, about 8.4 million leaves, or
/// when the empty regions found as it walks bring them past it. The labels hold four bytes
/// per leaf voxel.
pub fn label<T: Value>(
    t: &Topology,
    f: &Field<T>,
    meets: impl Fn(T) -> bool + Sync,
    conn: Connectivity,
) -> Result<Labels, AnalysisError> {
    f.belongs_to(t)?;
    fits_units(t.leaf_count(), t.tile_count())?;
    let background = meets(f.background());
    let offsets = conn.offsets();
    let mut units = Units::default();
    let outside = units.add(background);
    let leaves = Leaves::new(f.leaves(t)?, &meets, &offsets, &mut units);
    let tile_base = units.len();
    for n in t.tile_numbers() {
        units.add(meets(f.tile(t, n)?));
    }
    let mut walk = Walk {
        t,
        units,
        leaves: &leaves,
        tile_base,
        empty: BTreeMap::new(),
        reach: i32::try_from(conn.reach()).unwrap_or(3),
        background,
        offsets,
        stack: Vec::new(),
    };
    let root = RootRegions::new(t, &mut walk.units, background, outside, conn.reach());
    walk.root(&root, outside);
    walk.run();
    if walk.units.overflow {
        return Err(AnalysisError::TooLarge);
    }
    let Walk { units, empty, .. } = walk;
    let (labels, count) = number(units)?;
    Ok(Labels {
        stamp: t.stamp(),
        voxels: leaves.labels(&labels),
        labels,
        tile_base,
        empty,
        root,
        outside,
        count,
    })
}

/// A unit's stored label when it does not meet the condition; a component's is its number.
const EXCLUDED: u32 = u32::MAX;

/// Numbers the components in the order of their first unit, writing each unit's label over
/// its parent: a unit's parent is never a later unit, since a join links the larger root
/// under the smaller and `find` only shortens paths, so the parent is numbered first and
/// its label is the unit's. A component's root is its smallest unit, so it is met first.
fn number(units: Units) -> Result<(Vec<u32>, u32), AnalysisError> {
    let Units { parent: mut labels, meets, .. } = units;
    let mut count = 0;
    for (id, meets) in meets.into_iter().enumerate() {
        let parent = labels[id] as usize;
        labels[id] = if !meets {
            EXCLUDED
        } else if parent == id {
            if count == EXCLUDED {
                return Err(AnalysisError::TooLarge);
            }
            count += 1;
            count - 1
        } else {
            labels[parent]
        };
    }
    Ok((labels, count))
}

/// A stored label as a `Label`.
fn decode(stored: u32) -> Label {
    if stored == EXCLUDED { Label::Excluded } else { Label::Component(stored) }
}

impl Labels {
    /// The number of components.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// The unit of a voxel outside every leaf.
    fn unit_at(&self, t: &Topology, v: Coord) -> Option<u32> {
        match t.locate(v) {
            Location::Leaf(_) => None,
            Location::Tile(n, _) => Some(self.tile_base + n.get()),
            Location::Background if t.has_lower_node(v) => {
                self.empty.get(&(2, TileLevel::Upper.origin(v))).and_then(|r| r.unit(local(v, 2)))
            }
            Location::Background if t.has_upper_node(v) => {
                self.empty.get(&(1, TileLevel::Root.origin(v))).and_then(|r| r.unit(local(v, 1)))
            }
            Location::Background => match self.root.locate(region_of(v)) {
                RootRegion::Outside => Some(self.outside),
                RootRegion::Empty(u) => Some(u),
                RootRegion::Key(_) => None,
            },
        }
    }

    /// Each region of the background in the tree the walk met, as the least and greatest
    /// voxel of its box and its label: a leaf-sized place of a lower node, a lower-node-sized
    /// place of an upper node, and the root's empty runs. The unbounded background beyond
    /// them is the outside's.
    pub(crate) fn empty_regions(&self) -> impl Iterator<Item = ([i64; 3], [i64; 3], Label)> + '_ {
        let label = |u: u32| self.labels.get(u as usize).map_or(Label::Excluded, |x| decode(*x));
        let places = self.empty.iter().flat_map(move |(&(level, node), runs)| {
            let log = LOG.get(level).copied().unwrap_or(0);
            let at = move |c: [i32; 3], end: i64| {
                [0, 1, 2].map(|k| i64::from(node[k]) + ((i64::from(c[k]) + end) << log) - end)
            };
            runs.each().map(move |(first, last, u)| (at(first, 0), at(last, 1), label(u)))
        });
        let shift = |r: [i64; 3], end: i64| r.map(|c| ((c + end) << LOG[0]) - end);
        let runs = self.root.runs().map(move |(lo, hi, u)| (shift(lo, 0), shift(hi, 1), label(u)));
        places.chain(runs)
    }

    /// Refuses a topology other than the one labelled.
    fn check(&self, t: &Topology) -> Result<(), AnalysisError> {
        if t.stamp() == self.stamp { Ok(()) } else { Err(FieldError::StaleField.into()) }
    }

    /// The label of a voxel; `t` must be the topology labelled.
    pub fn label_at(&self, t: &Topology, v: Coord) -> Result<Label, AnalysisError> {
        self.check(t)?;
        let stored = match t.locate(v) {
            Location::Leaf(n) => self.voxels.get(n.get() as usize * 512 + leaf_place(v) as usize),
            Location::Tile(..) | Location::Background => {
                self.unit_at(t, v).and_then(|u| self.labels.get(u as usize))
            }
        };
        stored.map(|x| decode(*x)).ok_or(AnalysisError::Unlabelled(v))
    }

    /// A leaf's 512 labels, x fastest, in the order of [`Field::leaf`]'s values; `t` must
    /// be the topology labelled.
    ///
    /// Refused as `Field(StaleField)` for another topology and as `Field(UnknownLeaf)` for
    /// a number no leaf of it has.
    pub fn leaf(&self, t: &Topology, n: LeafNumber) -> Result<[Label; 512], AnalysisError> {
        self.check(t)?;
        let unknown = || AnalysisError::from(FieldError::UnknownLeaf(n.get()));
        if n.get() as usize >= t.leaf_count() {
            return Err(unknown());
        }
        let s = n.get() as usize * 512;
        let stored = self.voxels.get(s..s + 512).ok_or_else(unknown)?;
        Ok(std::array::from_fn(|i| decode(stored[i])))
    }

    /// A tile's label, every voxel of the tile's; `t` must be the topology labelled.
    ///
    /// Refused as `Field(StaleField)` for another topology and as `Field(UnknownTile)` for
    /// a number no tile of it has.
    pub fn tile(&self, t: &Topology, n: TileNumber) -> Result<Label, AnalysisError> {
        self.check(t)?;
        let unknown = || AnalysisError::from(FieldError::UnknownTile(n.get()));
        if n.get() as usize >= t.tile_count() {
            return Err(unknown());
        }
        let u = self.tile_base as usize + n.get() as usize;
        self.labels.get(u).map(|x| decode(*x)).ok_or_else(unknown)
    }

    /// The label of the unbounded background outside the tree: `Component(0)` when the
    /// background meets the condition, else `Excluded`.
    pub fn outside(&self) -> Label {
        self.labels.get(self.outside as usize).map_or(Label::Excluded, |x| decode(*x))
    }

    /// Whether a component reaches the unbounded background outside the tree.
    pub fn reaches_outside(&self, label: Label) -> bool {
        label != Label::Excluded
            && self.labels.get(self.outside as usize).map(|x| decode(*x)) == Some(label)
    }
}

/// The component of a seed voxel (`Label::Excluded` if the seed does not meet the
/// condition).
#[derive(Debug, Clone)]
pub struct Flood {
    labels: Labels,
    label: Label,
}

impl Flood {
    /// The seed's label.
    pub fn label(&self) -> Label {
        self.label
    }

    /// Whether the voxel is in the seed's component.
    pub fn contains(&self, t: &Topology, v: Coord) -> Result<bool, AnalysisError> {
        let label = self.labels.label_at(t, v)?;
        Ok(self.label != Label::Excluded && label == self.label)
    }

    /// Whether the seed's component reaches the outside.
    pub fn reaches_outside(&self) -> bool {
        self.labels.reaches_outside(self.label)
    }
}

/// Flood fill from `seed` over the voxels whose value meets `meets`: the seed's component
/// of the labelling (ADR-0013).
pub fn flood_fill<T: Value>(
    t: &Topology,
    f: &Field<T>,
    meets: impl Fn(T) -> bool + Sync,
    conn: Connectivity,
    seed: Coord,
) -> Result<Flood, AnalysisError> {
    let labels = label(t, f, meets, conn)?;
    let label = labels.label_at(t, seed)?;
    Ok(Flood { labels, label })
}

#[cfg(test)]
mod tests;
