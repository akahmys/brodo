//! Reference tier (TESTING.md §1): labelling a sparse grid splits voxels as a breadth-first
//! search on a dense grid does. The dense grid covers every leaf and tile with a margin; all
//! beyond it is the background, so its border stands for the outside: when the background
//! meets the condition, every component touching the border is one, the outside's.

use std::collections::VecDeque;

use brodo::error::FieldError;
use brodo::field::Field;
use brodo::topology::{LeafNumber, TileNumber, Topology};
use brodo::tree::{Coord, TileLevel};
use pentola::analysis::{Connectivity, Label, label};
use pentola::error::AnalysisError;
use proptest::prelude::*;

#[path = "../../brodo/tests/support/lcg.rs"]
mod lcg;

/// The dense box: voxels from LO to HI - 1 on each axis; leaves and tiles lie within MARGIN
/// of the border's inside.
const LO: i32 = -20;
const HI: i32 = 20;
const SIDE: usize = 40;

fn index(v: Coord) -> usize {
    let [x, y, z] = v.map(|c| usize::try_from(c - LO).unwrap());
    x + SIDE * (y + SIDE * z)
}

fn voxel(i: usize) -> Coord {
    [i % SIDE, i / SIDE % SIDE, i / (SIDE * SIDE)].map(|c| i32::try_from(c).unwrap() + LO)
}

/// The neighbours' offsets under a connectivity.
fn offsets(conn: Connectivity) -> Vec<[i32; 3]> {
    (-1..=1_i32)
        .flat_map(|z| (-1..=1).flat_map(move |y| (-1..=1).map(move |x| [x, y, z])))
        .filter(|d: &[i32; 3]| {
            let n: i32 = d.iter().map(|c| c.abs()).sum();
            n > 0 && (conn == Connectivity::TwentySix || n == 1)
        })
        .collect()
}

/// Components of the dense grid by breadth-first search, with whether each touches the
/// border while the background meets the condition.
fn dense(meets: &[bool], conn: Connectivity, background: bool) -> (Vec<Option<usize>>, Vec<bool>) {
    let offsets = offsets(conn);
    let mut comp = vec![None; meets.len()];
    let mut outside = Vec::new();
    for start in 0..meets.len() {
        if !meets[start] || comp[start].is_some() {
            continue;
        }
        let id = outside.len();
        let mut touches = false;
        let mut queue = VecDeque::from([start]);
        comp[start] = Some(id);
        while let Some(i) = queue.pop_front() {
            let v = voxel(i);
            for d in &offsets {
                let w = [v[0] + d[0], v[1] + d[1], v[2] + d[2]];
                if w.iter().any(|c| !(LO..HI).contains(c)) {
                    touches = true;
                    continue;
                }
                let j = index(w);
                if meets[j] && comp[j].is_none() {
                    comp[j] = Some(id);
                    queue.push_back(j);
                }
            }
        }
        outside.push(touches && background);
    }
    (comp, outside)
}

fn coord() -> impl Strategy<Value = Coord> {
    [-12..12_i32, -12..12, -12..12]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn labels_split_voxels_as_a_dense_search_does(
        leaves in prop::collection::vec(coord(), 1..30),
        tiles in prop::collection::vec(coord(), 0..8),
        seed in any::<u64>(),
        background in any::<bool>(),
        six in any::<bool>(),
    ) {
        let empty = Topology::new();
        let mut e = empty.edit();
        for v in &leaves {
            e.activate(*v).unwrap();
        }
        for v in &tiles {
            let _occupied = e.add_tile(TileLevel::Lower, *v);
        }
        let (t, _) = e.commit().unwrap();
        let mut f = Field::new(&t, if background { 1.0_f32 } else { -1.0 });
        let mut g = lcg::Lcg(seed);
        let mut next = || u64::from(g.next());
        for n in t.leaf_numbers().collect::<Vec<_>>() {
            for v in f.leaf_mut(&t, n).unwrap() {
                *v = if next() % 5 < 3 { 1.0 } else { -1.0 };
            }
        }
        for n in t.tile_numbers().collect::<Vec<_>>() {
            f.set_tile(&t, n, if next() % 2 == 0 { 1.0 } else { -1.0 }).unwrap();
        }
        let conn = if six { Connectivity::Six } else { Connectivity::TwentySix };
        let positive = |v: f32| v > 0.0;
        let labels = label(&t, &f, positive, conn).unwrap();
        let meets: Vec<bool> = (0..SIDE * SIDE * SIDE).map(|i| positive(f.value_at(&t, voxel(i)).unwrap())).collect();
        let (comp, outside) = dense(&meets, conn, background);
        // The dense components touching the border are one when the background meets it.
        let merged = |c: usize| if outside[c] { usize::MAX } else { c };
        let mut to_sparse = std::collections::BTreeMap::new();
        let mut to_dense = std::collections::BTreeMap::new();
        for (i, dense_comp) in comp.iter().enumerate() {
            let got = labels.label_at(&t, voxel(i)).unwrap();
            match (*dense_comp, got) {
                (None, Label::Excluded) => {}
                (Some(c), Label::Component(s)) => {
                    let c = merged(c);
                    prop_assert_eq!(*to_sparse.entry(c).or_insert(s), s, "at {:?}", voxel(i));
                    prop_assert_eq!(*to_dense.entry(s).or_insert(c), c, "at {:?}", voxel(i));
                    prop_assert_eq!(labels.reaches_outside(got), c == usize::MAX, "outside at {:?}", voxel(i));
                }
                (d, s) => prop_assert!(false, "{:?} against {:?} at {:?}", d, s, voxel(i)),
            }
        }
        // Read a leaf, a tile and the outside at a time, the labels are those of label_at.
        for n in t.leaf_numbers() {
            let leaf = labels.leaf(&t, n).unwrap();
            for (got, v) in leaf.iter().zip(t.leaf_voxels(n).unwrap()) {
                prop_assert_eq!(*got, labels.label_at(&t, v).unwrap(), "leaf at {:?}", v);
            }
        }
        for n in t.tile_numbers() {
            let (_, o) = t.tile(n).unwrap();
            prop_assert_eq!(labels.tile(&t, n).unwrap(), labels.label_at(&t, o).unwrap());
        }
        // Components are numbered in the order of their first unit (`Label::Component`):
        // the outside, each leaf's voxels by leaf number, x fastest, then the tiles.
        let mut seen = 0;
        let firsts = std::iter::once(labels.outside())
            .chain(t.leaf_numbers().flat_map(|n| labels.leaf(&t, n).unwrap()))
            .chain(t.tile_numbers().map(|n| labels.tile(&t, n).unwrap()));
        for got in firsts {
            if let Label::Component(c) = got {
                prop_assert!(c <= seen, "component {} before {}", c, seen);
                seen += u32::from(c == seen);
            }
        }
        let far = labels.label_at(&t, [1 << 20, 0, 0]).unwrap();
        prop_assert_eq!(labels.outside(), far);
        prop_assert_eq!(far, if background { Label::Component(0) } else { Label::Excluded });
    }
}

/// A leaf's and a tile's labels are refused for another topology and for a number no leaf
/// or tile of the topology has.
#[test]
fn a_leaf_or_tile_of_another_topology_or_none_is_refused() {
    let empty = Topology::new();
    let mut e = empty.edit();
    // More tiles than a leaf has voxels, so that the units after the leaf's are a tile's.
    e.activate([0, 0, 0]).unwrap();
    for i in 1..=600 {
        let _occupied = e.add_tile(TileLevel::Lower, [8 * i, 8, 0]);
    }
    let (t, _) = e.commit().unwrap();
    assert_eq!(t.tile_count(), 600);
    let f = Field::new(&t, 1.0_f32);
    let labels = label(&t, &f, |v: f32| v > 0.0, Connectivity::Six).unwrap();
    let leaf = t.leaf_numbers().next().unwrap();
    let tile = t.tile_numbers().next().unwrap();
    assert_eq!(labels.leaf(&t, leaf).unwrap(), [Label::Component(0); 512]);
    assert_eq!(labels.tile(&t, tile).unwrap(), Label::Component(0));
    assert!(matches!(
        labels.leaf(&t, LeafNumber::new(1)),
        Err(AnalysisError::Field(FieldError::UnknownLeaf(1)))
    ));
    assert!(matches!(
        labels.tile(&t, TileNumber::new(600)),
        Err(AnalysisError::Field(FieldError::UnknownTile(600)))
    ));
    let (other, _) = t.edit().commit().unwrap();
    assert!(matches!(labels.leaf(&other, leaf), Err(AnalysisError::Field(FieldError::StaleField))));
    assert!(matches!(labels.tile(&other, tile), Err(AnalysisError::Field(FieldError::StaleField))));
}

/// A leaf's region of the background enclosed by 26 leaves none of whose voxels meets the
/// condition is a component of its own, apart from the outside, however far into its lower
/// node it lies.
#[test]
fn an_enclosed_region_of_the_background_is_its_own_component() {
    let empty = Topology::new();
    let mut e = empty.edit();
    for z in 1..=3 {
        for y in 1..=3 {
            for x in 1..=3 {
                if [x, y, z] != [2, 2, 2] {
                    e.activate([8 * x, 8 * y, 8 * z]).unwrap();
                }
            }
        }
    }
    let (t, _) = e.commit().unwrap();
    let mut f = Field::new(&t, 1.0_f32);
    for n in t.leaf_numbers().collect::<Vec<_>>() {
        f.leaf_mut(&t, n).unwrap().fill(-1.0);
    }
    let labels = label(&t, &f, |v: f32| v > 0.0, Connectivity::Six).unwrap();
    assert_eq!(labels.count(), 2);
    let inside = labels.label_at(&t, [16, 16, 16]).unwrap();
    assert!(matches!(inside, Label::Component(_)), "{inside:?}");
    assert!(!labels.reaches_outside(inside));
    assert_eq!(labels.label_at(&t, [23, 23, 23]).unwrap(), inside);
    let outside = labels.label_at(&t, [0, 0, 0]).unwrap();
    assert!(labels.reaches_outside(outside) && outside != inside);
    assert_eq!(labels.label_at(&t, [8, 8, 8]).unwrap(), Label::Excluded);
}

/// Root regions from RLO to RHI - 1 on each axis; root tiles lie one region within.
const RLO: i32 = -1;
const RHI: i32 = 7;
const RSIDE: usize = 8;

fn region(i: usize) -> Coord {
    [i % RSIDE, i / RSIDE % RSIDE, i / (RSIDE * RSIDE)].map(|c| i32::try_from(c).unwrap() + RLO)
}

/// Components of the root regions by breadth-first search, as `dense` finds voxels'.
fn regions(
    meets: &[bool],
    conn: Connectivity,
    background: bool,
) -> (Vec<Option<usize>>, Vec<bool>) {
    let offsets = offsets(conn);
    let mut comp = vec![None; meets.len()];
    let mut outside = Vec::new();
    for start in 0..meets.len() {
        if !meets[start] || comp[start].is_some() {
            continue;
        }
        let id = outside.len();
        let mut touches = false;
        let mut queue = VecDeque::from([start]);
        comp[start] = Some(id);
        while let Some(i) = queue.pop_front() {
            let v = region(i);
            for d in &offsets {
                let w = [v[0] + d[0], v[1] + d[1], v[2] + d[2]];
                if w.iter().any(|c| !(RLO..RHI).contains(c)) {
                    touches = true;
                    continue;
                }
                let [x, y, z] = w.map(|c| usize::try_from(c - RLO).unwrap());
                let j = x + RSIDE * (y + RSIDE * z);
                if meets[j] && comp[j].is_none() {
                    comp[j] = Some(id);
                    queue.push_back(j);
                }
            }
        }
        outside.push(touches && background);
    }
    (comp, outside)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Root tiles crowded among root regions, so that the background between them forms
    /// pockets, some touching only along an edge or at a corner: the root's empty regions
    /// split as a search over the regions does (ADR-0013's amendment of 2026-11-11).
    #[test]
    fn root_regions_split_as_a_search_over_them_does(
        seed in any::<u64>(),
        crowd in 30..95_u32,
        background in any::<bool>(),
        six in any::<bool>(),
    ) {
        let mut g = lcg::Lcg(seed);
        let mut next = || g.next() % 100;
        let mut tiles = vec![];
        for i in 0..RSIDE * RSIDE * RSIDE {
            let r = region(i);
            if r.iter().all(|c| (0..RHI - 1).contains(c)) && next() < crowd {
                tiles.push((r, next() < 20));
            }
        }
        let empty = Topology::new();
        let mut e = empty.edit();
        for (r, _) in &tiles {
            e.add_tile(TileLevel::Root, r.map(|c| c * 4096)).unwrap();
        }
        let (t, _) = e.commit().unwrap();
        let mut f = Field::new(&t, if background { 1.0_f32 } else { -1.0 });
        let positive = |v: f32| v > 0.0;
        let mut meets = vec![background; RSIDE * RSIDE * RSIDE];
        for (r, m) in &tiles {
            let n = t.tile_numbers().find(|n| t.tile(*n).unwrap().1 == r.map(|c| c * 4096)).unwrap();
            f.set_tile(&t, n, if *m { 1.0 } else { -1.0 }).unwrap();
            let [x, y, z] = r.map(|c| usize::try_from(c - RLO).unwrap());
            meets[x + RSIDE * (y + RSIDE * z)] = *m;
        }
        let conn = if six { Connectivity::Six } else { Connectivity::TwentySix };
        let labels = label(&t, &f, positive, conn).unwrap();
        let (comp, outside) = regions(&meets, conn, background);
        let merged = |c: usize| if outside[c] { usize::MAX } else { c };
        let mut to_sparse = std::collections::BTreeMap::new();
        let mut to_dense = std::collections::BTreeMap::new();
        for (i, dense_comp) in comp.iter().enumerate() {
            let at = region(i).map(|c| c * 4096 + 1000);
            let got = labels.label_at(&t, at).unwrap();
            match (*dense_comp, got) {
                (None, Label::Excluded) => {}
                (Some(c), Label::Component(s)) => {
                    let c = merged(c);
                    prop_assert_eq!(*to_sparse.entry(c).or_insert(s), s, "at {:?}", region(i));
                    prop_assert_eq!(*to_dense.entry(s).or_insert(c), c, "at {:?}", region(i));
                    prop_assert_eq!(labels.reaches_outside(got), c == usize::MAX, "outside at {:?}", region(i));
                }
                (d, s) => prop_assert!(false, "{:?} against {:?} at {:?}", d, s, region(i)),
            }
        }
    }

    /// Tiles crowded among the places of one lower node, or of one upper node, so that the
    /// background between them forms pockets within the node, some touching only along an
    /// edge or at a corner: the node's empty places split as a search over them does
    /// (ADR-0013's amendment of 2026-12-16).
    #[test]
    fn a_nodes_empty_places_split_as_a_search_over_them_does(
        seed in any::<u64>(),
        crowd in 30..95_u32,
        lower in any::<bool>(),
        six in any::<bool>(),
    ) {
        let level = if lower { TileLevel::Lower } else { TileLevel::Upper };
        let edge = level.edge();
        // From RLO = -1 to RHI = 7, four places in: all within the node at the origin.
        let origin = |r: Coord| r.map(|c| (c + 4) * edge);
        let mut g = lcg::Lcg(seed);
        let mut meets = vec![true; RSIDE * RSIDE * RSIDE];
        let empty = Topology::new();
        let mut e = empty.edit();
        for (i, m) in meets.iter_mut().enumerate() {
            let r = region(i);
            if r.iter().all(|c| (0..RHI - 1).contains(c)) && g.next() % 100 < crowd {
                e.add_tile(level, origin(r)).unwrap();
                *m = false;
            }
        }
        let (t, _) = e.commit().unwrap();
        let mut f = Field::new(&t, 1.0_f32);
        for n in t.tile_numbers().collect::<Vec<_>>() {
            f.set_tile(&t, n, -1.0).unwrap();
        }
        let conn = if six { Connectivity::Six } else { Connectivity::TwentySix };
        let labels = label(&t, &f, |v: f32| v > 0.0, conn).unwrap();
        let (comp, outside) = regions(&meets, conn, true);
        prop_assert_eq!(labels.count() as usize, comp.iter().flatten().max().unwrap() + 1);
        let mut to_sparse = std::collections::BTreeMap::new();
        for (i, dense_comp) in comp.iter().enumerate() {
            let got = labels.label_at(&t, origin(region(i))).unwrap();
            let Some(c) = *dense_comp else {
                prop_assert_eq!(got, Label::Excluded, "at {:?}", region(i));
                continue;
            };
            prop_assert_eq!(*to_sparse.entry(c).or_insert(got), got, "at {:?}", region(i));
            prop_assert_eq!(labels.reaches_outside(got), outside[c], "at {:?}", region(i));
        }
    }
}
