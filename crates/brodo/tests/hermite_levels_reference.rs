//! Reference tier (TESTING.md §1) for Hermite data on levels (ADR-0068): sets cut from a
//! ball's data on several levels, whole or broken at random, are taken or refused as
//! docs/formats.md §12.2 read point by point from plain tables says; and at the ends of the
//! range of coordinates.

#[path = "support/hermite_levels.rs"]
mod hermite_levels;

use std::collections::BTreeMap;

use brodo::error::{HermiteError, LevelsError, Rule};
use brodo::hermite::{Crossing, Hermite, HermiteLevels};
use brodo::tree::{Axis, Coord};
use hermite_levels::{Ball, Leaf, Stage, after, corner, crossing, point};
use proptest::prelude::*;

/// What docs/formats.md §12.2 says of a stage, found point by point from its tables alone.
impl Stage {
    /// Whether each edge the set speaks of holds a crossing exactly where the rules say, a
    /// finer level's signs read as §12.1 does: §12.2 rules 5 to 8, of a crossing's values
    /// the side its normal points to, which a sign turned over makes wrong.
    pub fn finer_levels_hold(&self) -> bool {
        (1..self.levels.len()).all(|l| {
            let blocks = self.blocks(l);
            let marked = |(o, leaf): (&Coord, &Leaf)| leaf.mask == 0 || blocks.contains(o);
            self.levels[l].iter().all(marked)
                && blocks.iter().all(|b| self.block_holds(l, *b))
                && self.levels[l].iter().all(|(o, leaf)| self.leaf_holds(l, &blocks, *o, leaf))
        })
    }

    fn block_holds(&self, l: usize, b: Coord) -> bool {
        (0..729).all(|i| {
            let d = [i % 9, i / 9 % 9, i / 81];
            let step = |a: usize| b[a].checked_add(d[a]);
            // A point beyond the range is outside, and in no leaf; so is each past it.
            let (Some(x), Some(y), Some(z)) = (step(0), step(1), step(2)) else { return true };
            let v = [x, y, z];
            match self.held(l, v) {
                Some(sign) => {
                    v.iter().any(|c| c & 1 == 1) || sign == self.sign(l - 1, v.map(|c| c / 2))
                }
                None => (0..3)
                    .filter(|a| d[*a] < 8)
                    .all(|a| self.sign(l, v) == after(v, a).map_or(0, |w| self.sign(l, w))),
            }
        })
    }

    fn leaf_holds(&self, l: usize, blocks: &[Coord], o: Coord, leaf: &Leaf) -> bool {
        (0..512).all(|place| {
            let v = point(o, place);
            (0..3).all(|axis| {
                let there = self.judged(l, blocks, v, axis);
                let held = leaf.crossings.get(&(axis, place));
                // An edge not judged may hold a crossing or not; one held is right in itself.
                let out = if leaf.signs[place] == 1 { 1.0 } else { -1.0 };
                held.is_none_or(|c| c.normal[axis] * out >= 0.0)
                    && there.is_none_or(|sign| held.is_some() == (sign != leaf.signs[place]))
            })
        })
    }

    /// Level 0 as a set alone.
    pub fn coarsest(&self) -> Result<Hermite, HermiteError> {
        let t = self.topology(0);
        let (signs, crossings) = self.part(0, &t);
        Hermite::new(t, signs, crossings, vec![])
    }
}

/// A number from an origin and a seed, for choices that follow the place alone.
fn mixed(o: Coord, seed: u64) -> u64 {
    let x = o.iter().fold(seed, |x, c| {
        (x ^ u64::from(c.cast_unsigned())).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29)
    });
    x ^ x >> 32
}

/// The octants of the leaf at `o` to refine, one in `of`.
fn share(o: Coord, seed: u64, of: u64) -> u8 {
    (0..8).filter(|k| mixed(corner(o, *k), seed).is_multiple_of(of)).fold(0, |m, k| m | 1 << k)
}

/// A generated set, and how to break it.
#[derive(Debug, Clone)]
struct Case {
    ball: Ball,
    tile: bool,
    seed: u64,
    depth: usize,
    breaks: Vec<(u8, u32, u32)>,
}

fn case(depth: usize) -> impl Strategy<Value = Case> {
    let near = || 11.5..12.5_f64;
    let ball = ((near(), near(), near()), 9.5..11.0_f64)
        .prop_map(|((x, y, z), radius)| Ball { centre: [x, y, z], radius });
    let breaks = prop::collection::vec((0..8_u8, any::<u32>(), any::<u32>()), 1..3);
    (ball, any::<bool>(), any::<u64>(), breaks).prop_map(move |(ball, tile, seed, breaks)| Case {
        ball,
        tile,
        seed,
        depth,
        breaks,
    })
}

/// The ball on 3³ leaves of level 0, the middle one a tile if asked for.
fn stage(c: &Case) -> Stage {
    let tile = [8, 8, 8];
    let leaves: Vec<Coord> = (0..27)
        .map(|i| [i % 3, i / 3 % 3, i / 9].map(|x| 8 * x))
        .filter(|o| !c.tile || *o != tile)
        .collect();
    let coarse = |o: Coord| share(o, c.seed, 12);
    let fine = |o: Coord| share(o, c.seed ^ 1, 24);
    let marks: [&dyn Fn(Coord) -> u8; 2] = [&coarse, &fine];
    let extra = |o: Coord| mixed(o, c.seed ^ 2).is_multiple_of(8);
    Stage::of(c.ball, &leaves, c.tile.then_some(tile), &marks[..c.depth - 1], &extra)
}

/// Breaks the set in one way, or changes nothing where it has no place for it.
fn break_it(s: &mut Stage, (kind, a, b): (u8, u32, u32)) {
    // Mostly a finer level: level 0's rules are a set alone's, tested as such.
    let l = if a % 16 == 0 { 0 } else { 1 + a as usize % (s.levels.len() - 1) };
    let last = l + 1 == s.levels.len();
    let count = s.levels[l].len();
    let Some(o) = s.levels[l].keys().nth(b as usize % count.max(1)).copied() else { return };
    let place = (b >> 8) as usize % 512;
    let axis = (b >> 20) as usize % 3;
    let leaf = s.levels[l].get_mut(&o).unwrap();
    match kind {
        // A sign turned over, and one with its level's crossings put right.
        0 => leaf.signs[place] ^= 1,
        1 => {
            // Mostly at a point the level above has too: its coordinates are even.
            let shared = if axis == 0 { place } else { place & 0b110_110_110 };
            leaf.signs[shared] ^= 1;
            s.cross_again(l);
        }
        // A crossing gone, or one too many.
        2 => {
            let at = leaf.crossings.keys().nth(place % leaf.crossings.len().max(1)).copied();
            at.map(|at| leaf.crossings.remove(&at));
        }
        3 => {
            leaf.crossings.insert((axis, place), crossing(axis, leaf.signs[place]));
        }
        // A leaf left out, and one with its level's crossings put right.
        4 if leaf.mask == 0 && l > 0 => drop(s.levels[l].remove(&o)),
        5 if leaf.mask == 0 && l > 0 => {
            s.levels[l].remove(&o);
            s.cross_again(l);
        }
        // An octant more refined, with no leaf over it.
        6 if !last => leaf.mask |= 1 << (place % 8),
        // A leaf refined that lies past the region.
        7 if !last && l > 0 => {
            let blocks = s.blocks(l);
            if let Some(leaf) = s.levels[l].iter_mut().find(|(o, _)| !blocks.contains(o)) {
                leaf.1.mask |= 1;
            }
        }
        _ => {}
    }
}

/// The ball's own data are taken, and broken, taken or refused as the rules say.
fn agrees(c: &Case) -> Result<(), TestCaseError> {
    let mut s = stage(c);
    prop_assert!(s.finer_levels_hold(), "the ball's own data keep the rules");
    let whole = s.make(s.levels().unwrap(), vec![]);
    prop_assert!(whole.is_ok(), "the ball's own data refused: {:?}", whole.err());
    for b in &c.breaks {
        break_it(&mut s, *b);
    }
    // A leaf over nothing refined is the levels' to refuse (docs/formats.md §11.2).
    let Ok(levels) = s.levels() else { return Ok(()) };
    let holds = s.coarsest().is_ok() && s.finer_levels_hold();
    let made = s.make(levels, vec![]);
    prop_assert_eq!(made.is_ok(), holds, "{:?}", made.err());
    Ok(())
}

// Each depth on its own, so that the two run side by side.
proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn a_set_of_two_levels_is_judged_as_its_rules_read_point_by_point_say(c in case(2)) {
        agrees(&c)?;
    }

    #[test]
    fn a_set_of_three_levels_is_judged_as_its_rules_read_point_by_point_say(c in case(3)) {
        agrees(&c)?;
    }
}

fn violation(e: &HermiteError) -> (usize, Option<Coord>, Option<Axis>, Rule) {
    let HermiteError::OnLevel { level, source } = e else { panic!("{e:?}") };
    let HermiteError::Violation { at, axis, rule } = **source else { panic!("{e:?}") };
    (*level, at, axis, rule)
}

/// Two levels with one leaf each: level 0's at `o`, all of `sign`, its octant `k` refined, and
/// level 1's over it, if `held`, all of the same sign.
fn plain(o: Coord, sign: u8, k: usize, held: bool) -> Stage {
    let leaf = |mask| Leaf { signs: [sign; 512], mask, crossings: BTreeMap::new() };
    let fine = held.then(|| (corner(o, k), leaf(0)));
    Stage {
        levels: vec![BTreeMap::from([(o, leaf(1 << k))]), fine.into_iter().collect()],
        tile: None,
    }
}

/// Level 0 all inside about the leaf at `o`, so that nothing crosses beside it but past the
/// sides given.
fn among_leaves(o: Coord, k: usize, held: bool, beside: &[Coord]) -> Stage {
    let mut s = plain(o, 1, k, held);
    for d in beside {
        let leaf = Leaf { signs: [0; 512], mask: 0, crossings: BTreeMap::new() };
        s.levels[0].insert([0, 1, 2].map(|a| o[a] + d[a]), leaf);
    }
    s.cross_again(0);
    s
}

/// The leaves a set all inside one leaf needs on its lower sides, whose points own the edges
/// into it.
const LOWER: [Coord; 3] = [[-8, 0, 0], [0, -8, 0], [0, 0, -8]];

fn make(s: &Stage) -> Result<HermiteLevels, HermiteError> {
    s.make(s.levels().unwrap(), vec![])
}

#[test]
fn beyond_the_range_a_finer_level_is_outside() {
    let last = [(1 << 30) - 8, 0, 0];
    // One point inside, the last of the range, which only level 1 sees: its edge out of the
    // range holds a crossing.
    let mut s = plain(last, 0, 1, true);
    let o = corner(last, 1);
    s.levels[1].get_mut(&o).unwrap().signs[7 + 8 * 3 + 64 * 3] = 1;
    s.cross_again(1);
    assert!(make(&s).is_ok(), "{:?}", make(&s).err());
    let place = 7 + 8 * 3 + 64 * 3;
    s.levels[1].get_mut(&o).unwrap().crossings.remove(&(0, place)).unwrap();
    let at = point(o, place);
    assert_eq!(at[0], i32::MAX);
    assert_eq!(violation(&make(&s).unwrap_err()), (1, Some(at), Some(Axis::X), Rule::NoCrossing));
}

#[test]
fn a_leaf_left_out_at_the_end_of_the_range_is_missed_there() {
    // Level 0 is inside to its last point, whose edge out holds a crossing. Level 1's block
    // ends the range, where what lies beyond is outside, and no leaf owns the edge there.
    let s = among_leaves([(1 << 30) - 8, 0, 0], 1, false, &LOWER);
    assert!(s.coarsest().is_ok());
    let (level, at, axis, rule) = violation(&make(&s).unwrap_err());
    assert_eq!((level, axis, rule), (1, Some(Axis::X), Rule::Owner));
    assert_eq!(at.map(|v| v[0]), Some(i32::MAX));
    // One octant in, the block ends within the range, and nothing crosses it.
    let s = among_leaves([(1 << 30) - 8, 0, 0], 0, false, &LOWER);
    assert!(make(&s).is_ok());
}

/// The levels above cross an edge of a block that holds no leaf: the error names the finer
/// level's edge, its place along each axis.
#[test]
fn a_crossing_in_a_block_of_no_leaf_is_named_by_its_edge() {
    let mut s = plain([0; 3], 0, 0, false);
    s.levels[0].get_mut(&[0; 3]).unwrap().signs[2 + 8 * 2 + 64 * 2] = 1;
    s.cross_again(0);
    assert!(s.coarsest().is_ok());
    let found = violation(&make(&s).unwrap_err());
    assert_eq!(found, (1, Some([4, 4, 3]), Some(Axis::Z), Rule::Owner));
}

#[test]
fn the_start_of_the_range_asks_nothing_of_the_edges_before_it() {
    let first = [-(1 << 30), 0, 0];
    for held in [false, true] {
        let s = among_leaves(first, 0, held, &LOWER);
        assert!(make(&s).is_ok(), "{held}: {:?}", make(&s).err());
    }
    assert_eq!(corner(first, 0)[0], i32::MIN);
}

/// Level 0's one leaf all outside, its octant 0 refined, and level 1's leaves `held`, one
/// point of them, `at`, inside, with the crossings beside it.
fn one_point(held: &[Coord], at: Coord) -> Stage {
    let mut s = plain([0; 3], 0, 0, false);
    for o in held {
        let leaf = Leaf { signs: [0; 512], mask: 0, crossings: BTreeMap::new() };
        s.levels[1].insert(*o, leaf);
    }
    let [x, y, z] = at.map(|c| usize::try_from(c & 7).unwrap());
    s.levels[1].get_mut(&at.map(|c| c & !7)).unwrap().signs[x + 8 * y + 64 * z] = 1;
    s.cross_again(1);
    s
}

/// An edge along the brim of a block, where two of its upper faces meet, is judged though the
/// leaves at both its ends lie past the block: its other end in no leaf, by the level above.
#[test]
fn an_edge_along_a_blocks_brim_is_judged_by_the_level_above() {
    // The upper end in no leaf: the lower one owns a crossing.
    let at = [7, 8, 1];
    let mut s = one_point(&[[0; 3], [0, 8, 0]], at);
    assert!(make(&s).is_ok(), "{:?}", make(&s).err());
    let place = 7 + 64;
    assert_eq!(point([0, 8, 0], place), at);
    let past = s.levels[1].get_mut(&[0, 8, 0]).unwrap();
    past.crossings.remove(&(0, place)).unwrap();
    assert_eq!(violation(&make(&s).unwrap_err()), (1, Some(at), Some(Axis::X), Rule::NoCrossing));
    // The lower end in no leaf: nothing owns the crossing there would be.
    let s = one_point(&[[0; 3], [8, 0, 0], [8, 8, 0]], [8, 8, 1]);
    assert_eq!(violation(&make(&s).unwrap_err()), (1, Some(at), Some(Axis::X), Rule::Owner));
    let s = one_point(&[[0; 3], [8, 0, 0], [0, 8, 0], [8, 8, 0]], [8, 8, 1]);
    assert!(make(&s).is_ok(), "{:?}", make(&s).err());
}

/// An edge that leaves the region for a point in no leaf may hold a crossing or none, but one
/// it holds is right in itself (docs/formats.md §12.2, rule 6).
#[test]
fn a_crossing_that_leaves_the_region_is_held_to_its_owners_sign() {
    let (o, at, place) = ([8, 0, 0], [15, 1, 1], 7 + 8 + 64);
    assert_eq!(point(o, place), at);
    let with = |c: Option<Crossing>| {
        let mut s = one_point(&[[0; 3], o], at);
        let crossings = &mut s.levels[1].get_mut(&o).unwrap().crossings;
        crossings.remove(&(0, place));
        c.map(|c| crossings.insert((0, place), c));
        make(&s)
    };
    assert!(with(None).is_ok(), "{:?}", with(None).err());
    let outward = with(Some(crossing(0, 1)));
    assert!(outward.is_ok(), "{:?}", outward.err());
    let e = with(Some(crossing(0, 0))).unwrap_err();
    assert_eq!(violation(&e), (1, Some(at), Some(Axis::X), Rule::NormalInward));
}

#[test]
fn parts_that_do_not_fit_the_levels_are_refused() {
    let c = Case {
        ball: Ball { centre: [12.0; 3], radius: 10.0 },
        tile: false,
        seed: 3,
        depth: 2,
        breaks: vec![],
    };
    let s = stage(&c);
    let levels = s.levels().unwrap();
    let part = |l: usize| s.part(l, levels.topology(l).unwrap());
    let new = |parts| HermiteLevels::new(levels.clone(), parts, vec![]);
    let e = new(vec![part(0)]).unwrap_err();
    assert!(matches!(e, HermiteError::Levels(LevelsError::UnknownLevel(1))), "{e:?}");
    let e = new(vec![part(0), part(1), part(1)]).unwrap_err();
    assert!(matches!(e, HermiteError::Levels(LevelsError::UnknownLevel(2))), "{e:?}");
    let e = new(vec![part(0), part(0)]).unwrap_err();
    let HermiteError::OnLevel { level: 1, source } = e else { panic!("{e:?}") };
    assert!(matches!(*source, HermiteError::OtherTopology("sign")), "{source:?}");
    let e = new(vec![part(0), (part(1).0, part(0).1)]).unwrap_err();
    let HermiteError::OnLevel { level: 1, source } = e else { panic!("{e:?}") };
    assert!(matches!(*source, HermiteError::OtherTopology("crossings")), "{source:?}");
    let set = new(vec![part(0), part(1)]).unwrap();
    for e in [set.signs(2).map(drop), set.crossings(2).map(drop)] {
        assert!(matches!(e, Err(HermiteError::Levels(LevelsError::UnknownLevel(2)))));
    }
}
