//! A field of values that all differ, included by `#[path]` into the tests of written files.

use brodo::field::{Field, Value};
use brodo::topology::Topology;

/// A field whose every value differs from the others, so that a value written in another
/// voxel's place shows.
pub fn numbered<T: Value>(t: &Topology, background: T, of: impl Fn(u32) -> T) -> Field<T> {
    let mut f = Field::new(t, background);
    let mut k = 0;
    for n in t.leaf_numbers() {
        for v in f.leaf_mut(t, n).unwrap() {
            *v = of(k);
            k += 1;
        }
    }
    for n in t.tile_numbers() {
        f.set_tile(t, n, of(k)).unwrap();
        k += 1;
    }
    f
}
