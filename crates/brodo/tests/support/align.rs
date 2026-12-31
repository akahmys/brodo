//! The region a voxel lies in, worked out from coordinates alone, included by `#[path]` into
//! the tests that hold a topology to a model of its own.

use brodo::tree::Coord;

/// The lowest corner of the region of edge 2^`log2` that `v` lies in.
pub fn align(v: Coord, log2: u32) -> Coord {
    v.map(|c| c.div_euclid(1 << log2) * (1 << log2))
}
