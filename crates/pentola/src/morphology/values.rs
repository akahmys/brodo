//! Dilation and erosion of values on a fixed topology (ADR-0025): each leaf voxel the
//! extreme of itself and its neighbours by a total order, k times over.

use std::cmp::Ordering;

use brodo::error::FieldError;
use brodo::field::{Field, Value};
use brodo::gather::{GATHER_EDGE, GATHER_VOXELS, gather};
use brodo::parallel::par_update;
use brodo::topology::Topology;

use super::Morphology;
use crate::analysis::Connectivity;

/// A value with an order to take the largest or smallest by: the scalar value types, and
/// no other, the trait sealed. A vector has no such order, so `[f32; 3]` has none here
/// (ADR-0025).
pub trait Ordered: Value + PartialOrd + sealed::Sealed {}

mod sealed {
    use std::cmp::Ordering;

    /// Keeps [`super::Ordered`] to brodo's scalar value types, and gives their order.
    pub trait Sealed: Copy {
        /// The value kept of `a` and `b` by `keep`, `Greater` for the larger and `Less`
        /// for the smaller: a NaN above every number when the larger is kept and below
        /// when the smaller is, so that it wins either way, of two NaNs the one of larger
        /// bits, numbers by IEEE 754's total order, −0 below +0.
        fn extreme(a: Self, b: Self, keep: Ordering) -> Self;
    }

    /// A float's NaN test, bits and total order.
    type FloatOrder<T, B> = (fn(T) -> bool, fn(T) -> B, fn(&T, &T) -> Ordering);

    /// [`Sealed::extreme`] of a float, by its NaN test, bits and total order: kept out of
    /// a macro so that mutation testing reaches it.
    fn float<T: Copy, B: Ord>(
        a: T,
        b: T,
        keep: Ordering,
        (nan, bits, total): FloatOrder<T, B>,
    ) -> T {
        match (nan(a), nan(b)) {
            (true, true) => {
                if bits(b) > bits(a) {
                    b
                } else {
                    a
                }
            }
            (true, false) => a,
            (false, true) => b,
            (false, false) => {
                if total(&b, &a) == keep {
                    b
                } else {
                    a
                }
            }
        }
    }

    /// [`Sealed::extreme`] of an integer.
    fn integer<T: Ord + Copy>(a: T, b: T, keep: Ordering) -> T {
        if b.cmp(&a) == keep { b } else { a }
    }

    macro_rules! float {
        ($($t:ty),*) => {$(
            impl Sealed for $t {
                fn extreme(a: $t, b: $t, keep: Ordering) -> $t {
                    float(a, b, keep, (<$t>::is_nan, <$t>::to_bits, <$t>::total_cmp))
                }
            }
        )*};
    }

    macro_rules! integer {
        ($($t:ty),*) => {$(
            impl Sealed for $t {
                fn extreme(a: $t, b: $t, keep: Ordering) -> $t {
                    integer(a, b, keep)
                }
            }
        )*};
    }

    float!(f32, f64);
    integer!(u8, u32);
}

impl Ordered for f32 {}
impl Ordered for f64 {}
impl Ordered for u8 {}
impl Ordered for u32 {}

/// The extreme of three values by `keep`.
fn three<T: Ordered>(a: T, b: T, c: T, keep: Ordering) -> T {
    T::extreme(T::extreme(a, b, keep), c, keep)
}

/// The places in a gathered array of a voxel's 6 neighbours, as offsets from it.
fn cross() -> [isize; 6] {
    // `GATHER_EDGE` is 10: the conversion cannot fail, and its fallback is never taken.
    let edge = isize::try_from(GATHER_EDGE).unwrap_or(10);
    [-1, 1, -edge, edge, -edge * edge, edge * edge]
}

/// The place in a gathered array of a voxel, its edge one layer wider than the leaf's.
const fn at(x: usize, y: usize, z: usize) -> usize {
    x + GATHER_EDGE * (y + GATHER_EDGE * z)
}

/// A leaf's voxels each the extreme of itself and its 6 neighbours, from the gathered `g`.
fn by_cross<T: Ordered>(g: &[T; GATHER_VOXELS], out: &mut [T], keep: Ordering) {
    let near = cross();
    for (i, o) in out.iter_mut().enumerate() {
        let c = at(i % 8 + 1, i / 8 % 8 + 1, i / 64 + 1);
        *o = near.iter().fold(g[c], |v, d| {
            // The gather holds one layer around the leaf, so every neighbour is in it:
            // `c` is 111 to 888 and an offset at most 100 either way, so `get` always
            // finds one, and the fallback is never taken.
            g.get(c.wrapping_add_signed(*d)).map_or(v, |w| T::extreme(v, *w, keep))
        });
    }
}

/// A leaf's voxels each the extreme of the 3 × 3 × 3 cube about it, from the gathered `g`:
/// along x over the gather's 10 × 10 rows, then along y over its 10 planes, then along z.
fn by_cube<T: Ordered>(g: &[T; GATHER_VOXELS], out: &mut [T], keep: Ordering) {
    let mut a = [g[0]; 8 * 10 * 10];
    for z in 0..10 {
        for y in 0..10 {
            for x in 0..8 {
                let r = at(x, y, z);
                a[x + 8 * (y + 10 * z)] = three(g[r], g[r + 1], g[r + 2], keep);
            }
        }
    }
    let mut b = [g[0]; 8 * 8 * 10];
    for z in 0..10 {
        for y in 0..8 {
            for x in 0..8 {
                let r = |dy: usize| a[x + 8 * (y + dy + 10 * z)];
                b[x + 8 * (y + 8 * z)] = three(r(0), r(1), r(2), keep);
            }
        }
    }
    for (i, o) in out.iter_mut().enumerate() {
        let r = |dz: usize| b[i % 64 + 64 * (i / 64 + dz)];
        *o = three(r(0), r(1), r(2), keep);
    }
}

fn filter<T: Ordered>(
    t: &Topology,
    f: &Field<T>,
    conn: Connectivity,
    k: u32,
    keep: Ordering,
) -> Result<Field<T>, FieldError> {
    f.belongs_to(t)?;
    let mut current = f.clone();
    for _ in 0..k {
        let mut next = current.clone();
        par_update(t, &mut next, |n, out| {
            let mut g = [current.background(); GATHER_VOXELS];
            gather(t, &current, n, &mut g)?;
            match conn {
                Connectivity::Six => by_cross(&g, out, keep),
                Connectivity::TwentySix => by_cube(&g, out, keep),
            }
            Ok::<(), FieldError>(())
        })?;
        // A pass that changes nothing leaves every later one nothing to change: a large k
        // ends once the values settle.
        let settled = same_leaves(t, &current, &next)?;
        current = next;
        if settled {
            break;
        }
    }
    Ok(current)
}

/// Whether two fields on `t` hold the same leaf values, by bits.
fn same_leaves<T: Value>(t: &Topology, a: &Field<T>, b: &Field<T>) -> Result<bool, FieldError> {
    for n in t.leaf_numbers() {
        if !a.leaf(t, n)?.iter().zip(b.leaf(t, n)?).all(|(x, y)| x.same_bits(y)) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The field with each leaf voxel the largest of itself and its neighbours by
/// `m.connectivity`, k = `m.steps` times over; a field not on `t` is refused as
/// `FieldError::StaleField`, whatever k. Of floats, a NaN is larger than every number,
/// of two NaNs the one of larger bits, and +0 larger than −0, so a NaN among the
/// neighbours wins and the result does not depend on their order (ADR-0025).
pub fn dilate_values<T: Ordered>(
    t: &Topology,
    f: &Field<T>,
    m: &Morphology,
) -> Result<Field<T>, FieldError> {
    filter(t, f, m.connectivity, m.steps, Ordering::Greater)
}

/// The field with each leaf voxel the smallest of itself and its neighbours by
/// `m.connectivity`, k = `m.steps` times over; a field not on `t` is refused as
/// `FieldError::StaleField`, whatever k. Of floats, a NaN is smaller than every number,
/// of two NaNs the one of larger bits, and −0 smaller than +0, so a NaN among the
/// neighbours wins and the result does not depend on their order (ADR-0025).
pub fn erode_values<T: Ordered>(
    t: &Topology,
    f: &Field<T>,
    m: &Morphology,
) -> Result<Field<T>, FieldError> {
    filter(t, f, m.connectivity, m.steps, Ordering::Less)
}
