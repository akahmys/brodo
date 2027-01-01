//! Reference tier (TESTING.md §1) for levels of grids (ADR-0068): over sets refined at
//! random, levels jumping more than one step among them, the parents, the children, the
//! faces between levels and whether a set steps by one are those a painted map of which
//! level owns each block gives; an edit gives the set built anew, and each field its values.

use std::collections::{BTreeMap, BTreeSet};

use brodo::error::LevelsError;
use brodo::field::{Field, uniform};
use brodo::levels::{Levels, OCTANTS, coarser, octant};
use brodo::topology::{LeafNumber, Location, Offset, Topology};
use brodo::tree::{Coord, TileLevel};
use proptest::prelude::*;

type Leaves = BTreeSet<Coord>;

/// The levels of a generated set.
const LEVELS: usize = 4;
/// Finest octants along an edge of level 0's leaf: 2 octants, halved at each finer level.
const BLOCKS: i32 = 2 << (LEVELS - 1);

fn topology(leaves: &Leaves) -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    for o in leaves {
        e.activate(*o).unwrap();
    }
    e.commit().unwrap().0
}

fn build(sets: &[Leaves]) -> Levels {
    Levels::of(sets.iter().map(topology).collect()).unwrap()
}

fn leaves(t: &Topology) -> Vec<Coord> {
    t.leaf_numbers().map(|n| t.leaf_origin(n).unwrap()).collect()
}

/// The next level's leaf over octant `k` of the leaf at `o`, worked out by hand.
fn over(o: Coord, k: usize) -> Coord {
    let half = [k % 2, k / 2 % 2, k / 4].map(|b| 4 * i32::try_from(b).unwrap());
    [0, 1, 2].map(|a| 2 * (o[a] + half[a]))
}

/// Leaves of each level from random numbers: 1 to 8 of level 0 round the origin, then each
/// octant refined where its number falls under the level's share.
fn sets(base: &[bool], draws: &[u8], shares: [u8; LEVELS - 1]) -> Vec<Leaves> {
    let corner = |i: usize| [i % 2, i / 2 % 2, i / 4].map(|b| 8 * i32::try_from(b).unwrap() - 8);
    let mut out = vec![Leaves::from([[-8; 3]])];
    out[0].extend(base.iter().enumerate().filter(|(_, b)| **b).map(|(i, _)| corner(i)));
    let mut draw = draws.iter().cycle();
    for share in shares {
        let above: Vec<Coord> = out.last().unwrap().iter().copied().collect();
        let mut fine = Leaves::new();
        for o in above {
            // A whole leaf or none, now and then, so that a level's edge jumps two steps.
            let whole = *draw.next().unwrap() < 30;
            for k in 0..OCTANTS {
                if whole || *draw.next().unwrap() < share {
                    fine.insert(over(o, k));
                }
            }
        }
        out.push(fine);
    }
    out
}

/// Leaves added so that levels side by side differ by one: under each leaf and the 26
/// regions beside it, but those off level 0, a leaf of the level above.
fn stepped_by_one(mut sets: Vec<Leaves>) -> Vec<Leaves> {
    let above = |o: Coord| o.map(|c| c.div_euclid(16) * 8);
    for l in (2..sets.len()).rev() {
        let mut need = Leaves::new();
        for o in &sets[l] {
            for d in Offset::all().map(Offset::delta).chain([[0; 3]]) {
                let p = above(plus(*o, d.map(|c| 8 * c)));
                if sets[0].contains(&(1..l).fold(p, |o, _| above(o))) {
                    need.insert(p);
                }
            }
        }
        sets[l - 1].extend(need);
    }
    sets
}

/// Which level owns each block of the finest octants in the 2³ leaves round the origin,
/// painted coarsest first; none off level 0's leaves.
struct Owners(Vec<Option<usize>>);

impl Owners {
    fn place(b: Coord) -> Option<usize> {
        let c = b.map(|c| c + BLOCKS);
        let inside = c.iter().all(|c| (0..2 * BLOCKS).contains(c));
        inside.then(|| usize::try_from(c[0] + 2 * BLOCKS * (c[1] + 2 * BLOCKS * c[2])).unwrap())
    }

    fn of(sets: &[Leaves]) -> Owners {
        let edge = usize::try_from(2 * BLOCKS).unwrap();
        let mut map = vec![None; edge * edge * edge];
        for (l, set) in sets.iter().enumerate() {
            let edge = BLOCKS >> l;
            for o in set {
                let at = o.map(|c| c.div_euclid(8) * edge);
                for i in 0..edge * edge * edge {
                    let b = plus(at, [i % edge, i / edge % edge, i / edge / edge]);
                    map[Owners::place(b).unwrap()] = Some(l);
                }
            }
        }
        Owners(map)
    }

    fn get(&self, b: Coord) -> Option<usize> {
        Owners::place(b).and_then(|i| self.0[i])
    }

    /// Every block a level owns, with the level.
    fn blocks(&self) -> impl Iterator<Item = (Coord, usize)> + '_ {
        let edge = 2 * BLOCKS;
        (0..edge * edge * edge).filter_map(move |i| {
            let b = [i % edge, i / edge % edge, i / edge / edge].map(|c| c - BLOCKS);
            self.get(b).map(|l| (b, l))
        })
    }
}

fn plus(a: Coord, b: Coord) -> Coord {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Each side of a block lying against a coarser level's, as the finer block, the step and
/// the two levels.
type Sides = BTreeMap<(Coord, Coord), (usize, usize)>;

fn painted_sides(map: &Owners) -> Sides {
    let one_axis = |d: &Coord| d.iter().filter(|c| **c != 0).count() == 1;
    let steps: Vec<Coord> = Offset::all().map(Offset::delta).filter(one_axis).collect();
    let mut out = Sides::new();
    for (b, l) in map.blocks() {
        for d in &steps {
            if let Some(m) = map.get(plus(b, *d)).filter(|m| *m < l) {
                out.insert((b, *d), (l, m));
            }
        }
    }
    out
}

/// The same sides from the library's faces, each asserted met once, and the coarse leaf to
/// be the one holding the voxel past the face.
fn listed_sides(levels: &Levels) -> Sides {
    let mut out = Sides::new();
    for l in 0..levels.count() {
        let t = levels.topology(l).unwrap();
        for f in levels.faces(l).unwrap() {
            let (o, d) = (t.leaf_origin(f.leaf).unwrap(), f.side.delta());
            let edge = BLOCKS >> l >> 1;
            for k in (0..OCTANTS).filter(|k| f.octants >> k & 1 == 1) {
                // The octant's lowest voxel on that side, and the one past it.
                let half = [k % 2, k / 2 % 2, k / 4].map(|b| 4 * i32::try_from(b).unwrap());
                let v = [0, 1, 2].map(|a| o[a] + half[a] + if d[a] == 1 { 3 } else { 0 });
                let past = coarser(plus(v, d), f.steps);
                let above = levels.topology(l - f.steps).unwrap();
                assert_eq!(above.locate(past), f.coarse);
                assert!(matches!(f.coarse, Location::Leaf(_)));
                let at = [0, 1, 2].map(|a| (o[a] + half[a]).div_euclid(4) * edge);
                for i in 0..edge * edge * edge {
                    let c = [i % edge, i / edge % edge, i / edge / edge];
                    let outer = |a: usize| match d[a] {
                        1 => c[a] == edge - 1,
                        -1 => c[a] == 0,
                        _ => true,
                    };
                    if (0..3).all(outer) {
                        let twice = out.insert((plus(at, c), d), (l, l - f.steps));
                        assert_eq!(twice, None, "a face listed twice");
                    }
                }
            }
        }
    }
    out
}

/// Whether no two blocks touching, over an edge or a corner too, are of levels two apart.
fn painted_graded(map: &Owners) -> bool {
    map.blocks().all(|(b, l)| {
        Offset::all().all(|d| map.get(plus(b, d.delta())).is_none_or(|m| l.abs_diff(m) <= 1))
    })
}

fn case() -> impl Strategy<Value = Vec<Leaves>> {
    (
        prop::collection::vec(any::<bool>(), 8),
        prop::collection::vec(any::<u8>(), 1..200),
        [0_u8..200, 0..160, 0..120],
        any::<bool>(),
    )
        .prop_map(|(base, draws, shares, step)| {
            // Sparse where it is stepped, or the leaves added fill every level.
            let shares = if step { shares.map(|s| s / 8) } else { shares };
            let sets = sets(&base, &draws, shares);
            if step { stepped_by_one(sets) } else { sets }
        })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn the_relation_is_the_one_a_painted_map_gives(sets in case()) {
        let levels = build(&sets);
        let map = Owners::of(&sets);
        prop_assert!(levels.is_full());
        prop_assert_eq!(levels.is_graded().unwrap(), painted_graded(&map));
        prop_assert_eq!(listed_sides(&levels), painted_sides(&map));
        for (l, set) in sets.iter().enumerate() {
            let t = levels.topology(l).unwrap();
            for n in t.leaf_numbers() {
                let o = t.leaf_origin(n).unwrap();
                for k in 0..OCTANTS {
                    let held = sets.get(l + 1).is_some_and(|f| f.contains(&over(o, k)));
                    prop_assert_eq!(levels.refined(l, n).unwrap() >> k & 1 == 1, held);
                    let child = levels.child(l, n, k).unwrap();
                    prop_assert_eq!(child.is_some(), held);
                    if let Some(c) = child {
                        let fine = levels.topology(l + 1).unwrap();
                        prop_assert_eq!(fine.leaf_origin(c).unwrap(), over(o, k));
                        prop_assert_eq!(levels.parent(l + 1, c).unwrap(), Some((n, k)));
                    }
                }
                prop_assert!(l > 0 || levels.parent(l, n).unwrap().is_none());
            }
            prop_assert_eq!(t.leaf_count(), set.len());
        }
    }

    #[test]
    fn an_edit_gives_the_set_made_anew_and_each_field_its_values(
        draws in (any::<[bool; 8]>(), prop::collection::vec(any::<u8>(), 1..200),
                  prop::collection::vec(any::<u8>(), 1..200)),
        shares in [0_u8..200, 0..160, 0..120],
    ) {
        let (base, a, b) = draws;
        let (from, to) = (sets(&base, &a, shares), sets(&base, &b, shares));
        let old = build(&from);
        let mut e = old.edit();
        for l in (0..LEVELS - 1).rev() {
            for gone in from[l + 1].difference(&to[l + 1]) {
                e.coarsen(l, coarser(*gone, 1)).unwrap();
            }
        }
        for l in 0..LEVELS - 1 {
            for made in to[l + 1].difference(&from[l + 1]) {
                e.refine(l, coarser(*made, 1)).unwrap();
            }
        }
        let (new, remaps) = e.commit().unwrap();
        let anew = build(&to);
        prop_assert_eq!(remaps.len(), LEVELS);
        for (l, remap) in remaps.iter().enumerate() {
            let (was, t) = (old.topology(l).unwrap(), new.topology(l).unwrap());
            prop_assert_eq!(leaves(t), leaves(anew.topology(l).unwrap()));
            for n in t.leaf_numbers() {
                prop_assert_eq!(new.refined(l, n).unwrap(), anew.refined(l, n).unwrap());
            }
            let mut f = Field::new(was, -1.0_f64);
            for n in was.leaf_numbers() {
                f.leaf_mut(was, n).unwrap().fill(f64::from(n.get()));
            }
            let f = f.remap(remap, &uniform).unwrap();
            for n in t.leaf_numbers() {
                let expected = match was.locate(t.leaf_origin(n).unwrap()) {
                    Location::Leaf(m) => f64::from(m.get()),
                    Location::Tile(..) | Location::Background => -1.0,
                };
                prop_assert!(f.leaf(t, n).unwrap().iter().all(|x| x.to_bits() == expected.to_bits()));
            }
        }
    }
}

/// Level 0 of one leaf at the origin, its octant 0 marked, and level 1 of `fine`.
fn pair(fine: &[Coord], mask: u8) -> Result<Levels, LevelsError> {
    let base = topology(&Leaves::from([[0; 3]]));
    Levels::new(vec![base, topology(&fine.iter().copied().collect())], vec![vec![mask]])
}

#[test]
fn a_marked_octant_may_lack_its_leaf_and_a_leaf_may_lie_past_an_upper_side() {
    assert!(pair(&[[0; 3]], 1).unwrap().is_full());
    for fine in [&[][..], &[[0; 3], [8, 0, 0]], &[[8, 8, 8]]] {
        let levels = pair(fine, 1).unwrap();
        assert!(!levels.is_full(), "{fine:?}");
        assert!(matches!(levels.faces(1), Err(LevelsError::NotFull { level: 1, .. })), "{fine:?}");
    }
    // Whichever octant lacks its leaf.
    for k in 0..OCTANTS {
        assert!(pair(&[over([0; 3], k)], 1 << k).unwrap().is_full(), "{k}");
        assert!(!pair(&[], 1 << k).unwrap().is_full(), "{k}");
    }
    // A leaf past the marks lies over a leaf of the level above, and yet has no parent.
    let levels = pair(&[[0; 3], [8, 0, 0]], 1).unwrap();
    let past = levels.topology(1).unwrap().locate([8, 0, 0]);
    let Location::Leaf(past) = past else { panic!("no leaf past the marks") };
    assert_eq!(levels.parent(1, past).unwrap(), None);
    assert_eq!(levels.child(0, LeafNumber::new(0), 1).unwrap(), None);
    // Past a lower side, or two leaves past an upper one, nothing needs it.
    for leaf in [[-8, 0, 0], [16, 0, 0], [8, -8, 0]] {
        let e = pair(&[[0; 3], leaf], 1).unwrap_err();
        assert!(matches!(e, LevelsError::Unmarked { level: 1, leaf: l } if l == leaf), "{e}");
    }
}

/// An octant not refined stays as it is, a leaf past the marks that lies over it too.
#[test]
fn coarsening_an_octant_not_refined_keeps_the_leaf_over_it() {
    let past = [8, 0, 0];
    let levels = pair(&[[0; 3], past], 1).unwrap();
    let mut e = levels.edit();
    e.coarsen(0, coarser(past, 1)).unwrap();
    let (new, _) = e.commit().unwrap();
    assert_eq!(leaves(new.topology(1).unwrap()), leaves(levels.topology(1).unwrap()));
    assert_eq!(new.refined(0, LeafNumber::new(0)).unwrap(), 1);
}

#[test]
fn a_set_breaking_a_rule_is_refused_for_it() {
    let one = || topology(&Leaves::from([[0; 3]]));
    assert!(matches!(Levels::of(vec![]), Err(LevelsError::NoLevels)));
    assert!(matches!(Levels::new(vec![one()], vec![vec![0]]), Err(LevelsError::MaskCount)));
    assert!(matches!(Levels::new(vec![one(), one()], vec![]), Err(LevelsError::MaskCount)));
    let long = Levels::new(vec![one(), one()], vec![vec![1, 0]]);
    assert!(matches!(long, Err(LevelsError::MaskCount)));
    let stray = topology(&Leaves::from([[64, 0, 0]]));
    let e = Levels::of(vec![one(), stray]).unwrap_err();
    assert!(matches!(e, LevelsError::Unmarked { level: 1, leaf: [64, 0, 0] }), "{e}");
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0; 3]).unwrap();
    e.add_tile(TileLevel::Lower, [8, 0, 0]).unwrap();
    let tiled = e.commit().unwrap().0;
    let refused = Levels::new(vec![one(), tiled.clone()], vec![vec![3]]);
    assert!(matches!(refused, Err(LevelsError::Tile(1))));
    // On level 0 a tile is taken, and a finer leaf beside it lies against it.
    let set = Levels::of(vec![tiled, topology(&Leaves::from([[8, 0, 0]]))]).unwrap();
    let faces = set.faces(1).unwrap();
    assert!(faces.iter().any(|f| matches!(f.coarse, Location::Tile(..)) && f.steps == 1));
}

#[test]
fn a_leaf_is_refined_up_to_the_end_of_the_range_and_no_farther() {
    let end = 1 << 30;
    for (o, taken) in [(-end, true), (end - 8, true), (-end - 8, false), (end, false)] {
        let base = topology(&Leaves::from([[o, 0, 0]]));
        let made = Levels::new(vec![base.clone(), Topology::new()], vec![vec![255]]);
        assert_eq!(made.is_ok(), taken, "{o}");
        if let Err(e) = made {
            assert!(matches!(e, LevelsError::OutOfRange { level: 0, leaf } if leaf == [o, 0, 0]));
        }
        let levels = Levels::new(vec![base, Topology::new()], vec![vec![0]]).unwrap();
        let mut e = levels.edit();
        let refined = (0..OCTANTS).all(|k| e.refine(0, coarser(over2(o, k), 1)).is_ok());
        assert_eq!(refined && e.commit().is_ok(), taken, "{o}, by an edit");
    }
}

/// Twice a voxel of octant `k` of the leaf at (`o`, 0, 0), kept within `i32`.
fn over2(o: i32, k: usize) -> Coord {
    let half = [k % 2, k / 2 % 2, k / 4].map(|b| 4 * i32::try_from(b).unwrap());
    [o.saturating_add(half[0]).saturating_mul(2), 2 * half[1], 2 * half[2]]
}

#[test]
fn an_editor_refuses_what_it_cannot_change() {
    let levels = build(&[Leaves::from([[0; 3]]), Leaves::from([[0; 3]]), Leaves::from([[0; 3]])]);
    let mut e = levels.edit();
    assert!(matches!(e.coarsen(0, [0; 3]), Err(LevelsError::StillRefined { level: 0, .. })));
    assert!(matches!(e.refine(0, [8, 0, 0]), Err(LevelsError::NotALeaf { level: 0, .. })));
    assert!(matches!(e.refine(2, [0; 3]), Err(LevelsError::UnknownLevel(3))));
    assert!(matches!(e.coarsen(2, [0; 3]), Err(LevelsError::UnknownLevel(3))));
    assert!(matches!(e.refine(3, [0; 3]), Err(LevelsError::UnknownLevel(3))));
    // Refined or coarse already, an octant stays as it is.
    e.refine(0, [0; 3]).unwrap();
    e.coarsen(0, [4, 0, 0]).unwrap();
    // Finest first, both go; what is made again in one edit starts from the background.
    e.coarsen(1, [0; 3]).unwrap();
    e.coarsen(0, [0; 3]).unwrap();
    e.refine(0, [0; 3]).unwrap();
    // A leaf the edit itself puts on level 0 is refined in it.
    e.base().unwrap().activate([8, 0, 0]).unwrap();
    e.refine(0, [15, 7, 7]).unwrap();
    let (new, remaps) = e.commit().unwrap();
    assert_eq!(leaves(new.topology(1).unwrap()), [[0, 0, 0], [24, 8, 8]]);
    assert_eq!(new.topology(2).unwrap().leaf_count(), 0);
    assert_eq!(new.refined(0, LeafNumber::new(1)).unwrap(), 1 << octant([15, 7, 7]));
    let background = brodo::topology::LeafSource::Background;
    assert_eq!(remaps[1].leaf_sources(), [background, background]);
    // A leaf of level 0 removed from under a finer one is refused.
    let mut e = levels.edit();
    e.base().unwrap().deactivate([0; 3]).unwrap();
    assert!(matches!(e.commit(), Err(LevelsError::Unmarked { level: 1, .. })));
}

#[test]
fn a_level_leaf_or_octant_the_set_has_not_is_refused() {
    let levels = build(&[Leaves::from([[0; 3]]), Leaves::from([[0; 3]])]);
    let (first, second) = (LeafNumber::new(0), LeafNumber::new(1));
    assert!(matches!(levels.topology(2), Err(LevelsError::UnknownLevel(2))));
    assert!(matches!(levels.faces(2), Err(LevelsError::UnknownLevel(2))));
    assert!(matches!(levels.child(0, first, 8), Err(LevelsError::UnknownOctant(8))));
    assert!(matches!(levels.refined(0, second), Err(LevelsError::Tree(_))));
    assert!(matches!(levels.parent(1, second), Err(LevelsError::Tree(_))));
    assert_eq!(levels.child(1, first, 0).unwrap(), None);
}
