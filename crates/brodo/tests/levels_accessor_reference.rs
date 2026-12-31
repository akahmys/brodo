//! Reference tier (TESTING.md §1) for a voxel read across levels of grids (ADR-0068): over
//! sets refined at random, marked octants without their leaf and leaves past the marks among
//! them, `LevelsAccessor` gives the value, and the level it comes from, that lists of each
//! level's voxels give by the rule in ARCHITECTURE.md §4.10, whatever was read before.

use std::collections::{BTreeMap, BTreeSet};

use brodo::error::{FieldError, LevelsError};
use brodo::field::Field;
use brodo::levels::{Levels, LevelsAccessor, OCTANTS};
use brodo::topology::Topology;
use brodo::tree::{Coord, TileLevel};
use proptest::prelude::*;

/// The most levels of a generated set.
const LEVELS: usize = 5;
/// The background of every level but level 0, which no read may give.
const NEVER: u32 = u32::MAX;
/// Level 0's background.
const OUTSIDE: u32 = u32::MAX - 1;

/// The set, a field a level, and what they hold as lists: the value at each voxel of each
/// level's leaves, and level 0's tiles of 8³ voxels.
struct Case {
    levels: Levels,
    fields: Vec<Field<u32>>,
    voxels: Vec<BTreeMap<Coord, u32>>,
    tiles: BTreeMap<Coord, u32>,
}

impl Case {
    /// The set of the leaves and masks given, each voxel and each tile with a value of its own.
    fn new(sets: &[BTreeMap<Coord, u8>], tiles: &[Coord]) -> Case {
        let topologies: Vec<Topology> = sets
            .iter()
            .enumerate()
            .map(|(l, set)| topology(set.keys(), if l == 0 { tiles } else { &[] }))
            .collect();
        let mut next = 0..NEVER;
        let (mut fields, mut voxels, mut tile_values) = (vec![], vec![], BTreeMap::new());
        for (l, t) in topologies.iter().enumerate() {
            let mut f = Field::new(t, if l == 0 { OUTSIDE } else { NEVER });
            let mut held = BTreeMap::new();
            for n in t.leaf_numbers() {
                for (x, v) in f.leaf_mut(t, n).unwrap().iter_mut().zip(t.leaf_voxels(n).unwrap()) {
                    *x = next.next().unwrap();
                    held.insert(v, *x);
                }
            }
            for n in t.tile_numbers() {
                let value = next.next().unwrap();
                f.set_tile(t, n, value).unwrap();
                tile_values.insert(t.tile(n).unwrap().1, value);
            }
            fields.push(f);
            voxels.push(held);
        }
        // Leaf order is not the lists' order: each mask is found by its leaf.
        let masks = topologies.iter().zip(sets).take(sets.len() - 1);
        let masks = masks
            .map(|(t, set)| t.leaf_numbers().map(|n| set[&t.leaf_origin(n).unwrap()]).collect())
            .collect();
        let levels = Levels::new(topologies, masks).unwrap();
        Case { levels, fields, voxels, tiles: tile_values }
    }

    /// The level and the value at a voxel, by the rule.
    fn read(&self, level: usize, v: Coord) -> (usize, u32) {
        let mut at = v;
        for l in (0..=level).rev() {
            if let Some(x) = self.voxels[l].get(&at) {
                return (l, *x);
            }
            if l > 0 {
                at = at.map(|c| c.div_euclid(2));
            }
        }
        (0, self.tiles.get(&at.map(|c| c.div_euclid(8) * 8)).copied().unwrap_or(OUTSIDE))
    }

    fn accessor(&self) -> LevelsAccessor<'_, u32> {
        LevelsAccessor::new(&self.levels, &self.fields).unwrap()
    }
}

fn topology<'a>(leaves: impl Iterator<Item = &'a Coord>, tiles: &[Coord]) -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    for o in leaves {
        e.activate(*o).unwrap();
    }
    for o in tiles {
        e.add_tile(TileLevel::Lower, *o).unwrap();
    }
    e.commit().unwrap().0
}

/// The next level's leaf over octant `k` of the leaf at `o`, worked out by hand.
fn over(o: Coord, k: usize) -> Coord {
    let half = [k % 2, k / 2 % 2, k / 4].map(|b| 4 * i32::try_from(b).unwrap());
    [0, 1, 2].map(|a| 2 * (o[a] + half[a]))
}

/// A set of `count` levels from random numbers: of the 8 leaf-sized regions round the origin
/// of level 0, leaves, tiles and nothing; then octants marked, some without their leaf and
/// some with leaves past their upper sides.
fn generated(count: usize, base: &[u8], draws: &[u8]) -> Case {
    let corner = |i: usize| [i % 2, i / 2 % 2, i / 4].map(|b| 8 * i32::try_from(b).unwrap() - 8);
    let mut draw = draws.iter().copied().cycle();
    let mut sets = vec![BTreeMap::from([(corner(0), 0_u8)])];
    let mut tiles = vec![];
    for (i, kind) in base.iter().enumerate() {
        match kind {
            0 => drop(sets[0].insert(corner(i + 1), 0)),
            1 => tiles.push(corner(i + 1)),
            _ => {}
        }
    }
    for l in 1..count {
        let mut finer = BTreeSet::new();
        for (o, mask) in &mut sets[l - 1] {
            for k in 0..OCTANTS {
                if draw.next().unwrap() >= 90 {
                    continue;
                }
                *mask |= 1 << k;
                let kind = draw.next().unwrap();
                if kind < 200 {
                    finer.insert(over(*o, k));
                }
                if kind % 4 == 0 {
                    let past = over([0; 3], usize::from(kind) / 4 % OCTANTS);
                    finer.insert([0, 1, 2].map(|a| over(*o, k)[a] + past[a]));
                }
            }
        }
        sets.push(finer.into_iter().map(|o| (o, 0)).collect());
    }
    Case::new(&sets, &tiles)
}

/// One read after another: a level, then a voxel far from the last, beside it, or the last
/// one's own coordinates on that level.
fn walk(case: &Case, reads: &[(u8, u8, [i16; 3])]) -> Result<(), TestCaseError> {
    let mut acc = case.accessor();
    let mut v = [0; 3];
    for (level, kind, d) in reads {
        let level = usize::from(*level) % case.levels.count();
        let reach = 10 << level;
        match kind {
            0 => v = d.map(|c| i32::from(c).rem_euclid(2 * reach) - reach),
            1 => v = [0, 1, 2].map(|a| v[a] + i32::from(d[a]) % 5),
            _ => {}
        }
        prop_assert_eq!(acc.get(level, v).unwrap(), case.read(level, v), "{} {:?}", level, v);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn a_voxel_is_read_from_the_nearest_level_above_that_holds_it(
        count in 1..=LEVELS,
        base in prop::array::uniform7(0_u8..3),
        draws in prop::collection::vec(any::<u8>(), 97),
        reads in prop::collection::vec((any::<u8>(), 0_u8..3, any::<[i16; 3]>()), 2000),
    ) {
        walk(&generated(count, &base, &draws), &reads)?;
    }
}

/// Every voxel of a box about three levels: the finest holds one leaf, and lacks one marked;
/// beside them level 1, level 0, its tile and its background answer.
#[test]
fn every_voxel_of_a_region_and_of_those_beside_it_is_read_by_the_rule() {
    let sets = [
        BTreeMap::from([([-8; 3], 128), ([0; 3], 1)]),
        BTreeMap::from([([-8; 3], 128), ([0; 3], 1)]),
        BTreeMap::from([([-8; 3], 0)]),
    ];
    let case = Case::new(&sets, &[[-8, 0, 0]]);
    let mut acc = case.accessor();
    let mut from = [0; 3];
    for level in 0..3 {
        for i in 0..48_i32.pow(3) {
            let v = [i % 48 - 24, i / 48 % 48 - 24, i / 48 / 48 - 24];
            let read = acc.get(level, v).unwrap();
            assert_eq!(read, case.read(level, v), "level {level}, {v:?}");
            from[read.0] += 1;
        }
    }
    assert!(from.iter().all(|n| *n > 0), "a level answers nothing: {from:?}");
}

/// The first and the last leaf of the finest level's coordinates, under one a level.
#[test]
fn the_ends_of_the_range_are_read_from_the_level_that_holds_them() {
    for (end, octant) in [(i32::MIN, 1), (i32::MAX, 128)] {
        // On each level but the finest, the leaf that holds the end's coordinates halved.
        let leaf = |steps: u32| [(end >> steps).div_euclid(8) * 8; 3];
        let sets: Vec<BTreeMap<Coord, u8>> =
            [(2, octant), (1, octant), (0, 0)].map(|(s, m)| BTreeMap::from([(leaf(s), m)])).into();
        let case = Case::new(&sets, &[]);
        let mut acc = case.accessor();
        let inward = if end < 0 { 1 } else { -1 };
        for level in 0..3 {
            for d in 0..40 {
                let v = [end + inward * d, end, end + inward * (d / 2)];
                assert_eq!(acc.get(level, v).unwrap(), case.read(level, v), "{level} {v:?}");
            }
        }
        assert_eq!(acc.get(2, [end; 3]).unwrap().0, 2, "the finest leaf answers");
    }
}

/// A voxel at its leaf's origin read, then one of another leaf: what answered for the first
/// does not answer for the second, wherever the two lie.
#[test]
fn a_leafs_origin_read_does_not_answer_for_another_leaf() {
    let leaves = [[0; 3], [8, 0, 0], [0, 8, 0], [0, 0, 8], [-8; 3]];
    let case = Case::new(&[leaves.map(|o| (o, 0)).into()], &[]);
    let mut acc = case.accessor();
    for first in leaves {
        for second in leaves.map(|o| o.map(|c| c + 3)).into_iter().chain(leaves) {
            for v in [first, second] {
                assert_eq!(acc.get(0, v).unwrap(), case.read(0, v), "{first:?} then {second:?}");
            }
        }
    }
}

/// A level the set has not is refused, and what was read before it is read again after.
#[test]
fn a_level_the_set_has_not_is_refused_and_changes_nothing() {
    let sets = [BTreeMap::from([([0; 3], 1)]), BTreeMap::from([([0; 3], 0)])];
    let case = Case::new(&sets, &[]);
    let mut acc = case.accessor();
    for v in [[3, 2, 1], [9, 0, 0]] {
        assert_eq!(acc.get(1, v).unwrap(), case.read(1, v));
        // Twice each: a refusal is not kept as an answer.
        for level in [2, 2, usize::MAX, usize::MAX] {
            assert!(matches!(acc.get(level, v), Err(LevelsError::UnknownLevel(l)) if l == level));
        }
        assert_eq!(acc.get(1, v).unwrap(), case.read(1, v));
    }
}

/// Fields that are not one a level, or not of their level's topology, make no accessor.
#[test]
fn fields_that_do_not_fit_the_levels_are_refused() {
    let sets = [BTreeMap::from([([0; 3], 1)]), BTreeMap::from([([0; 3], 0)])];
    let Case { levels, mut fields, .. } = Case::new(&sets, &[]);
    let refused = |fields: &[Field<u32>]| LevelsAccessor::new(&levels, fields).err().unwrap();
    let third = [fields.clone(), fields.clone()].concat();
    for given in [&fields[..0], &fields[..1], &third[..3]] {
        assert!(matches!(
            refused(given),
            LevelsError::FieldCount { expected: 2, found } if found == given.len()
        ));
    }
    fields[1] = fields[0].clone();
    assert!(matches!(refused(&fields), LevelsError::Field(FieldError::StaleField)));
}
