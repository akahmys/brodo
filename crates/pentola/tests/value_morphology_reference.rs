//! Reference tier (TESTING.md §1): dilating and eroding values (ADR-0025) gives, bit for
//! bit, what a max or min filter over a dense grid does when only leaf voxels are written:
//! each takes the largest or smallest of itself and its 6 neighbours, or of the 27 voxels
//! of the cube about it, k times over, by the total order of ADR-0025's amendment of
//! 2026-12-13: a NaN winning either way, of two NaNs the one of larger bits, −0 below +0.
//! Tiles and the background keep their values.

#[path = "../../brodo/tests/timed/mod.rs"]
mod timed;

use brodo::error::FieldError;
use brodo::field::Field;
use brodo::topology::{Location, Topology};
use brodo::tree::{Coord, TileLevel};
use pentola::analysis::Connectivity;
use pentola::morphology::{Morphology, dilate_values, erode_values};
use proptest::prelude::*;

/// The dense box: voxels from LO to LO + SIDE - 1, a leaf-wide margin around every leaf.
const LO: i32 = -24;
const SIDE: usize = 48;

fn index(v: Coord) -> Option<usize> {
    let [x, y, z] = v.map(|c| usize::try_from(c - LO).ok().filter(|c| *c < SIDE));
    Some(x? + SIDE * (y? + SIDE * z?))
}

fn voxel(i: usize) -> Coord {
    [i % SIDE, i / SIDE % SIDE, i / (SIDE * SIDE)].map(|c| i32::try_from(c).unwrap() + LO)
}

fn neighbours(conn: Connectivity) -> Vec<[i32; 3]> {
    (-1..=1)
        .flat_map(|z| (-1..=1).flat_map(move |y| (-1..=1).map(move |x| [x, y, z])))
        .filter(|o: &[i32; 3]| {
            let n: i32 = o.iter().map(|c| c.abs()).sum();
            n > 0 && (conn == Connectivity::TwentySix || n == 1)
        })
        .collect()
}

/// Whether `w` is kept over `best`, by ADR-0025's order, written out case by case: a NaN
/// over a number, the larger bits of two NaNs, and of two numbers the larger or the
/// smaller, −0 below +0.
fn wins(best: f32, w: f32, larger: bool) -> bool {
    if best.is_nan() || w.is_nan() {
        return w.is_nan() && (!best.is_nan() || w.to_bits() > best.to_bits());
    }
    if w == 0.0 && best == 0.0 {
        let negative = w.is_sign_negative();
        return negative != best.is_sign_negative() && negative != larger;
    }
    if larger { w > best } else { w < best }
}

/// The dense filter on `f32`, each neighbour taken in turn.
fn dense(t: &Topology, f: &Field<f32>, conn: Connectivity, k: u32, larger: bool) -> Vec<f32> {
    let mut values: Vec<f32> = (0..SIDE.pow(3)).map(|i| f.value_at(t, voxel(i)).unwrap()).collect();
    let leaf: Vec<bool> =
        (0..SIDE.pow(3)).map(|i| matches!(t.locate(voxel(i)), Location::Leaf(_))).collect();
    let near = neighbours(conn);
    for _ in 0..k {
        let old = values.clone();
        for i in (0..old.len()).filter(|i| leaf[*i]) {
            let v = voxel(i);
            let mut best = old[i];
            for o in &near {
                let w = index([v[0] + o[0], v[1] + o[1], v[2] + o[2]])
                    .map_or(f.background(), |j| old[j]);
                if wins(best, w, larger) {
                    best = w;
                }
            }
            values[i] = best;
        }
    }
    values
}

fn coord() -> impl Strategy<Value = Coord> {
    [-16..16_i32, -16..16, -16..16]
}

/// A small set of numbers, so that ties are common, −0 and +0 among them.
fn number() -> impl Strategy<Value = f32> {
    prop_oneof![6 => (-3..=3_i8).prop_map(f32::from), 1 => Just(-0.0_f32)]
}

/// A NaN of any sign and payload.
fn nan() -> impl Strategy<Value = f32> {
    any::<u32>().prop_map(|b| f32::from_bits(b | 0x7F80_0001))
}

/// A tile's or the background's value: a number, or now and then a NaN.
fn value() -> impl Strategy<Value = f32> {
    prop_oneof![9 => number(), 1 => nan()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn values_filter_as_a_dense_grid_does(
        leaves in prop::collection::vec(coord(), 1..12),
        tiles in prop::collection::vec((coord(), value()), 0..6),
        background in value(),
        voxels in prop::collection::vec(number(), 512),
        // A few NaNs in the leaves: everywhere they would spread to most voxels.
        nans in prop::collection::vec((any::<prop::sample::Index>(), nan()), 0..4),
        k in 0..4_u32,
        six in any::<bool>(),
        larger in any::<bool>(),
    ) {
        let empty = Topology::new();
        let mut e = empty.edit();
        for v in &leaves {
            e.activate(*v).unwrap();
        }
        for (v, _) in &tiles {
            let _occupied = e.add_tile(TileLevel::Lower, *v);
        }
        let (t, _) = e.commit().unwrap();
        let mut f = Field::new(&t, background);
        for (j, n) in t.leaf_numbers().collect::<Vec<_>>().into_iter().enumerate() {
            for (i, x) in f.leaf_mut(&t, n).unwrap().iter_mut().enumerate() {
                *x = voxels[(i + 37 * j) % 512];
            }
        }
        for (at, x) in nans {
            let n = t.leaf_numbers().nth(at.index(t.leaf_count())).unwrap();
            f.leaf_mut(&t, n).unwrap()[at.index(512)] = x;
        }
        for (j, n) in t.tile_numbers().collect::<Vec<_>>().into_iter().enumerate() {
            f.set_tile(&t, n, tiles[j % tiles.len()].1).unwrap();
        }
        let conn = if six { Connectivity::Six } else { Connectivity::TwentySix };
        let got = if larger { dilate_values(&t, &f, &Morphology::new(conn, k)) } else { erode_values(&t, &f, &Morphology::new(conn, k)) }.unwrap();
        let want = dense(&t, &f, conn, k, larger);
        for (i, w) in want.iter().enumerate() {
            let g = got.value_at(&t, voxel(i)).unwrap();
            prop_assert_eq!(g.to_bits(), w.to_bits(), "at {:?}", voxel(i));
        }
    }
}

/// An integer field: a single high voxel spreads one step at a time, and erosion takes it
/// back, both bounded by the leaf.
#[test]
fn an_integer_peak_spreads_and_shrinks() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let (t, _) = e.commit().unwrap();
    let mut f = Field::new(&t, 0_u8);
    let n = t.leaf_numbers().next().unwrap();
    f.leaf_mut(&t, n).unwrap()[3 + 8 * 3 + 64 * 3] = 9;
    let count = |g: &Field<u8>| g.leaf(&t, n).unwrap().iter().filter(|x| **x == 9).count();
    assert_eq!(count(&dilate_values(&t, &f, &Morphology::new(Connectivity::Six, 1)).unwrap()), 7);
    assert_eq!(
        count(&dilate_values(&t, &f, &Morphology::new(Connectivity::TwentySix, 2)).unwrap()),
        125
    );
    assert_eq!(count(&erode_values(&t, &f, &Morphology::new(Connectivity::Six, 1)).unwrap()), 0);
    let grown = dilate_values(&t, &f, &Morphology::new(Connectivity::TwentySix, 1)).unwrap();
    assert_eq!(
        count(&erode_values(&t, &grown, &Morphology::new(Connectivity::TwentySix, 1)).unwrap()),
        1
    );
}

/// The largest k ends once the values settle (C4 of P5's review), as many passes as it
/// takes giving what more would.
#[test]
fn the_largest_k_ends_once_the_values_settle() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let mut f = Field::new(&t, 0.0_f32);
    let n = t.leaf_numbers().next().unwrap();
    f.leaf_mut(&t, n).unwrap()[0] = 5.0;
    let (t2, f2) = (t.clone(), f.clone());
    let all = timed::in_time(move || {
        dilate_values(&t2, &f2, &Morphology::new(Connectivity::TwentySix, u32::MAX))
    })
    .unwrap();
    let some = dilate_values(&t, &f, &Morphology::new(Connectivity::TwentySix, 20)).unwrap();
    let bits = |f: &Field<f32>| f.leaf(&t, n).unwrap().map(f32::to_bits);
    assert_eq!(bits(&all), bits(&some));
    assert_eq!(bits(&all), [5.0_f32.to_bits(); 512]);
}

/// A field of another topology is refused, even by no pass at all.
#[test]
fn a_field_of_another_topology_is_refused_whatever_k() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let f = Field::new(&t, 0.0_f32);
    let (t2, _) = t.edit().commit().unwrap();
    for k in [0, 1] {
        for g in [dilate_values, erode_values] {
            let m = Morphology::new(Connectivity::Six, k);
            assert_eq!(g(&t2, &f, &m).err(), Some(FieldError::StaleField), "{k}");
        }
    }
}

/// The order holds for `f64` as for `f32`, and for `u32`: of two NaNs the one of larger
/// bits, whether dilating or eroding, and a zero of the sign the order puts first.
#[test]
fn each_type_keeps_the_same_order() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let n = t.leaf_numbers().next().unwrap();
    let (low, high) =
        (f64::from_bits(0x7FF8_0000_0000_0001), f64::from_bits(0xFFF8_0000_0000_0000));
    for conn in [Connectivity::Six, Connectivity::TwentySix] {
        let m = Morphology::new(conn, 1);
        let mut f = Field::new(&t, 1.0_f64);
        f.leaf_mut(&t, n).unwrap()[..2].copy_from_slice(&[high, low]);
        for g in [dilate_values, erode_values] {
            let out = g(&t, &f, &m).unwrap();
            assert_eq!(out.leaf(&t, n).unwrap()[1].to_bits(), high.to_bits(), "{conn:?}");
        }
        let mut f = Field::new(&t, 0.0_f64);
        f.leaf_mut(&t, n).unwrap()[0] = -0.0;
        let first = |g: &Field<f64>, i: usize| g.leaf(&t, n).unwrap()[i].to_bits();
        assert_eq!(first(&dilate_values(&t, &f, &m).unwrap(), 0), 0.0_f64.to_bits());
        assert_eq!(first(&erode_values(&t, &f, &m).unwrap(), 1), (-0.0_f64).to_bits());
        let mut f = Field::new(&t, 7_u32);
        f.leaf_mut(&t, n).unwrap()[9] = 3;
        f.leaf_mut(&t, n).unwrap()[10] = 11;
        assert_eq!(dilate_values(&t, &f, &m).unwrap().leaf(&t, n).unwrap()[9], 11);
        assert_eq!(erode_values(&t, &f, &m).unwrap().leaf(&t, n).unwrap()[10], 3);
    }
}
