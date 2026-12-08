//! Topology analysis (ARCHITECTURE.md §4.5, ADR-0013): connected components of the voxels
//! whose value meets a condition, tiles and the background included, flood fill, and the
//! Euler characteristic (`euler`, ADR-0024).
//!
//! The units joined are the components of each leaf's voxels, tiles, the empty places of lower nodes (8³) and upper
//! nodes (128³), the empty regions at the root, as runs between the root's keys within
//! their bounding box, and the unbounded outside. Two units are joined when both meet
//! the condition and they touch: across a face (6-connectivity), or across a face, an edge
//! or a corner (26-connectivity). Touching regions are found by descending the levels with
//! an explicit stack: a pair of regions of one size, or a region against a uniform unit.
//! A leaf's components are found first, every leaf in parallel on a mask of its voxels.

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
use walk::{Walk, place};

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

/// The offsets whose first non-zero component is positive: each touching pair once.
fn forward(offsets: &[[i32; 3]]) -> impl Iterator<Item = &[i32; 3]> {
    offsets.iter().filter(|e| e.iter().find(|x| **x != 0).is_some_and(|x| *x > 0))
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
    empty: BTreeMap<(usize, Coord), u32>,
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
///
/// Refused as `TooLarge`, before any label is made, when the outside, 512 units for each
/// leaf and one for each tile are more than a `u32` numbers, about 8.4 million leaves, or
/// when the empty regions found as it walks bring them past it. The labels hold four bytes
/// per leaf voxel.
pub fn label<T: Value>(
    t: &Topology,
    f: &Field<T>,
    meets: impl Fn(T) -> bool,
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
            Location::Background if t.has_lower_node(v) => self
                .empty
                .get(&(2, TileLevel::Upper.origin(v)))
                .map(|b| b + place(TileLevel::Lower.origin(v), 2)),
            Location::Background if t.has_upper_node(v) => self
                .empty
                .get(&(1, TileLevel::Root.origin(v)))
                .map(|b| b + place(TileLevel::Upper.origin(v), 1)),
            Location::Background => match self.root.locate(region_of(v)) {
                RootRegion::Outside => Some(self.outside),
                RootRegion::Empty(u) => Some(u),
                RootRegion::Key(_) => None,
            },
        }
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
    meets: impl Fn(T) -> bool,
    conn: Connectivity,
    seed: Coord,
) -> Result<Flood, AnalysisError> {
    let labels = label(t, f, meets, conn)?;
    let label = labels.label_at(t, seed)?;
    Ok(Flood { labels, label })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_units_than_a_u32_numbers_are_refused_before_any_is_made() {
        // The outside, 512 units a leaf and one a tile: 2^23 - 1 leaves leave 511 units.
        let leaves = (1 << 23) - 1;
        assert!(fits_units(leaves, 510).is_ok());
        assert!(matches!(fits_units(leaves, 511), Err(AnalysisError::TooLarge)));
        assert!(matches!(fits_units(1 << 23, 0), Err(AnalysisError::TooLarge)));
    }
    use brodo::topology::TopologyEditor;

    fn topology(edit: impl FnOnce(&mut TopologyEditor<'_>)) -> Topology {
        let empty = Topology::new();
        let mut e = empty.edit();
        edit(&mut e);
        e.commit().unwrap().0
    }

    fn positive(v: f32) -> bool {
        v > 0.0
    }

    /// Labelling a small grid ends: a mutant that makes it loop for ever fails here within a
    /// minute, in the first test binary. This test's name and the next's sort before those of
    /// the tests that would only wait for it, since libtest starts tests in the order of their
    /// names, as many at once as the machine has threads, four on GitHub Actions (TESTING.md
    /// T11).
    #[test]
    fn a_box_of_a_leaf_and_a_tile_is_labelled_in_time() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let t = topology(|e| {
                e.activate([0, 0, 0]).unwrap();
                e.add_tile(TileLevel::Lower, [8, 0, 0]).unwrap();
            });
            let f = Field::new(&t, 1.0_f32);
            tx.send(label(&t, &f, positive, Connectivity::Six).map(|l| l.count())).unwrap_or(());
        });
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(60)), Ok(Ok(1)));
    }

    /// Labelling a leaf in each of 16 root regions ends at once: the walk takes an upper node's empty places whole,
    /// and a mutant that split each of them into its 4096 lower places, the same labels
    /// found by 10⁸ more steps, fails here, in the first test binary (TESTING.md T11).
    #[test]
    fn a_bare_leaf_in_each_of_16_root_regions_is_labelled_in_time() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // A leaf in each of 16 root regions, each holding an upper node of 32 767
            // empty places.
            let t = topology(|e| {
                for i in 0..16 {
                    e.activate([4096 * i, 0, 0]).unwrap();
                }
            });
            let mut f = Field::new(&t, -1.0_f32);
            for n in t.leaf_numbers() {
                f.leaf_mut(&t, n).unwrap().fill(1.0);
            }
            tx.send(label(&t, &f, positive, Connectivity::Six).map(|l| l.count())).unwrap_or(());
        });
        let got = rx.recv_timeout(std::time::Duration::from_secs(20));
        assert!(matches!(got, Ok(Ok(16))), "{got:?}");
    }

    #[test]
    fn background_enclosed_by_leaves_is_apart_from_the_outside() {
        // A shell of leaves one region thick around the region at the origin.
        let t = topology(|e| {
            for i in 0..27 {
                let d = [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1];
                if d != [0, 0, 0] {
                    e.activate(d.map(|c| c * 8)).unwrap();
                }
            }
        });
        let mut f = Field::new(&t, 1.0_f32);
        for n in t.leaf_numbers().collect::<Vec<_>>() {
            f.leaf_mut(&t, n).unwrap().fill(-1.0);
        }
        let l = label(&t, &f, positive, Connectivity::TwentySix).unwrap();
        assert_eq!(l.count(), 2);
        let inside = l.label_at(&t, [3, 3, 3]).unwrap();
        let outside = l.label_at(&t, [100, 0, 0]).unwrap();
        assert_ne!(inside, outside);
        // In the upper node, in no lower node: each of its lower regions is a unit.
        for v in [[200, 200, 200], [4000, 300, 2000]] {
            assert_eq!(l.label_at(&t, v), Ok(outside), "{v:?}");
        }
        assert!(!l.reaches_outside(inside) && l.reaches_outside(outside));
        assert_eq!(l.label_at(&t, [-8, 0, 0]).unwrap(), Label::Excluded);
    }

    #[test]
    fn six_and_twenty_six_neighbours_are_one_step_away() {
        for (conn, n) in [(Connectivity::Six, 6), (Connectivity::TwentySix, 26)] {
            let o = conn.offsets();
            assert_eq!(o.len(), n, "{conn:?}");
            assert!(o.iter().all(|d| *d != [0, 0, 0] && d.iter().all(|c| c.abs() <= 1)));
        }
    }

    /// Voxels in an upper node's empty places, where no lower node is, are labelled through
    /// the node's own empty units, not the root's: here they are the outside's, and a
    /// flood from one reaches it. Eight leaves that do not meet the condition number the
    /// first 4096 units after the outside, so a unit miscounted from an empty place's lands
    /// among them, excluded.
    #[test]
    fn an_upper_nodes_empty_places_are_the_outsides() {
        let t = topology(|e| {
            for x in 0..8 {
                e.activate([x * 8, 0, 0]).unwrap();
            }
        });
        let mut f = Field::new(&t, 1.0_f32);
        for n in t.leaf_numbers().collect::<Vec<_>>() {
            f.leaf_mut(&t, n).unwrap().fill(-1.0);
        }
        let l = label(&t, &f, positive, Connectivity::Six).unwrap();
        let far = l.label_at(&t, [1_000_000, 0, 0]).unwrap();
        assert_ne!(far, Label::Excluded);
        for v in [[130, 0, 0], [500, 300, 200], [4095, 4095, 4095]] {
            assert_eq!(l.label_at(&t, v), Ok(far), "{v:?}");
        }
        let fill = flood_fill(&t, &f, positive, Connectivity::Six, [500, 300, 200]).unwrap();
        assert!(fill.reaches_outside());
        assert!(fill.contains(&t, [64, 0, 0]).unwrap() && !fill.contains(&t, [63, 0, 0]).unwrap());
    }

    #[test]
    fn a_corner_joins_under_26_and_not_under_6() {
        let t = topology(|e| {
            e.activate([0, 0, 0]).unwrap();
        });
        let mut f = Field::new(&t, -1.0_f32);
        let n = t.leaf_numbers().next().unwrap();
        let leaf = f.leaf_mut(&t, n).unwrap();
        leaf.fill(-1.0);
        leaf[0] = 1.0;
        leaf[1 + 8 + 64] = 1.0;
        assert_eq!(label(&t, &f, positive, Connectivity::Six).unwrap().count(), 2);
        assert_eq!(label(&t, &f, positive, Connectivity::TwentySix).unwrap().count(), 1);
    }

    #[test]
    fn root_tiles_can_enclose_a_root_region() {
        let t = topology(|e| {
            for i in 0..27 {
                let d = [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1];
                if d != [0, 0, 0] {
                    e.add_tile(TileLevel::Root, d.map(|c| c * 4096)).unwrap();
                }
            }
        });
        let f = Field::new(&t, 1.0_f32);
        let mut f = f;
        for n in t.tile_numbers().collect::<Vec<_>>() {
            f.set_tile(&t, n, -1.0).unwrap();
        }
        let l = label(&t, &f, positive, Connectivity::Six).unwrap();
        let centre = l.label_at(&t, [100, 100, 100]).unwrap();
        let far = l.label_at(&t, [1_000_000, 0, 0]).unwrap();
        assert_eq!(l.count(), 2);
        assert!(!l.reaches_outside(centre) && l.reaches_outside(far));
    }

    /// Keys far apart along every axis, a leaf and root tiles, are labelled, each its own
    /// component, and the regions between and beyond them the outside's: a grid of the
    /// root's regions compressed around them would hold some 180³ cells, past the 2²² once
    /// refused (ADR-0013's amendment of 2026-11-11).
    #[test]
    fn keys_scattered_along_every_axis_are_labelled() {
        let at = |i: i32| [i * 4 * 4096, (44 - i) * 5 * 4096, (i * 7 % 45) * 6 * 4096];
        let t = topology(|e| {
            e.activate(at(0)).unwrap();
            for i in 1..45 {
                e.add_tile(TileLevel::Root, at(i)).unwrap();
            }
        });
        let mut f = Field::new(&t, -1.0_f32);
        for n in t.tile_numbers().collect::<Vec<_>>() {
            f.set_tile(&t, n, 1.0).unwrap();
        }
        let n = t.leaf_numbers().next().unwrap();
        f.leaf_mut(&t, n).unwrap()[0] = 1.0;
        for conn in [Connectivity::Six, Connectivity::TwentySix] {
            let l = label(&t, &f, positive, conn).unwrap();
            assert_eq!(l.count(), 45, "{conn:?}");
            assert_ne!(l.label_at(&t, at(0)).unwrap(), l.label_at(&t, at(1)).unwrap());
            let inv = label(&t, &f, |v| v < 0.0, conn).unwrap();
            let far = inv.label_at(&t, [-2_000_000_000, 0, 0]).unwrap();
            assert!(inv.reaches_outside(far));
            for v in [[4096 * 3 + 4000, 4096 * 7, 4096 * 11], at(0).map(|c| c + 4095)] {
                assert_eq!(inv.label_at(&t, v), Ok(far), "{v:?} {conn:?}");
            }
        }
    }

    /// Two root regions enclosed by root tiles that touch only along an edge, in each
    /// plane, or at a corner, are one component under 26-connectivity and two under 6,
    /// neither the outside's.
    #[test]
    fn root_regions_touching_at_an_edge_or_a_corner_join_under_26_only() {
        // Along an edge in each plane, each way, and at a corner.
        let pairs = [
            [[1, 1, 1], [2, 2, 1]],
            [[2, 1, 1], [1, 2, 1]],
            [[1, 1, 1], [1, 2, 2]],
            [[1, 2, 1], [1, 1, 2]],
            [[1, 1, 1], [2, 1, 2]],
            [[2, 1, 1], [1, 1, 2]],
            [[1, 1, 1], [2, 2, 2]],
            [[2, 2, 1], [1, 1, 2]],
        ];
        for holes in pairs {
            let t = topology(|e| {
                for i in 0..64 {
                    let c = [i % 4, i / 4 % 4, i / 16];
                    if !holes.contains(&c) {
                        e.add_tile(TileLevel::Root, c.map(|v| v * 4096)).unwrap();
                    }
                }
            });
            let mut f = Field::new(&t, 1.0_f32);
            for n in t.tile_numbers().collect::<Vec<_>>() {
                f.set_tile(&t, n, -1.0).unwrap();
            }
            let in_hole = |h: [i32; 3]| h.map(|v| v * 4096 + 9);
            for (conn, count) in [(Connectivity::Six, 3), (Connectivity::TwentySix, 2)] {
                let l = label(&t, &f, positive, conn).unwrap();
                assert_eq!(l.count(), count, "{conn:?} {holes:?}");
                let a = l.label_at(&t, in_hole(holes[0])).unwrap();
                let b = l.label_at(&t, in_hole(holes[1])).unwrap();
                assert_eq!(a == b, conn == Connectivity::TwentySix, "{holes:?}");
                assert!(!l.reaches_outside(a) && !l.reaches_outside(b));
            }
        }
    }

    #[test]
    fn tiles_join_what_touches_them() {
        let t = topology(|e| {
            e.add_tile(TileLevel::Upper, [0, 0, 0]).unwrap();
            e.activate([128, 0, 0]).unwrap();
            e.add_tile(TileLevel::Lower, [200, 0, 0]).unwrap();
        });
        let mut f = Field::new(&t, -1.0_f32);
        for n in t.tile_numbers().collect::<Vec<_>>() {
            f.set_tile(&t, n, 1.0).unwrap();
        }
        let n = t.leaf_numbers().next().unwrap();
        f.leaf_mut(&t, n).unwrap()[8 * 3 + 64 * 5] = 1.0;
        let fill = flood_fill(&t, &f, positive, Connectivity::Six, [5, 3, 5]).unwrap();
        assert!(fill.contains(&t, [128, 3, 5]).unwrap(), "the leaf voxel on the tile's face");
        assert!(!fill.contains(&t, [129, 3, 5]).unwrap());
        assert!(!fill.contains(&t, [200, 0, 0]).unwrap(), "the far tile is apart");
        assert!(!fill.reaches_outside());
        // A seed that does not meet the condition holds nothing, not even itself or the other
        // voxels that do not meet it (W5 of P5's review).
        let none = flood_fill(&t, &f, positive, Connectivity::Six, [129, 3, 5]).unwrap();
        assert_eq!(none.label(), Label::Excluded);
        for v in [[129, 3, 5], [130, 0, 0], [5000, 0, 0]] {
            assert!(!none.contains(&t, v).unwrap(), "{v:?}");
        }
        let (t2, _) = t.edit().commit().unwrap();
        for flood in [&fill, &none] {
            assert_eq!(
                flood.contains(&t2, [0, 0, 0]),
                Err(AnalysisError::Field(FieldError::StaleField))
            );
        }
    }
}
