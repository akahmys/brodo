//! Voxel coordinates worked out in `i64`, where no sum of them overflows, and brodo's.

use brodo::tree::Coord;

/// A leaf's edge, in voxels: brodo's `TileLevel::Lower.edge()`, which is no `const`.
pub(crate) const LEAF_EDGE: i64 = 8;

/// `v` as brodo's coordinates, or nothing beyond the `i32` range, which lies outside the
/// tree.
#[inline]
pub(crate) fn coord(v: [i64; 3]) -> Option<Coord> {
    let [x, y, z] = v;
    Some([i32::try_from(x).ok()?, i32::try_from(y).ok()?, i32::try_from(z).ok()?])
}
