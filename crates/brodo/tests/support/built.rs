//! A topology built from its leaves and tiles, included by `#[path]` into the test files that
//! build one so.

use brodo::topology::Topology;
use brodo::tree::{Coord, TileLevel};

/// A topology of these leaves and tiles, a tile where something already is skipped.
pub fn build(leaves: &[Coord], tiles: &[(TileLevel, Coord)]) -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    for v in leaves {
        e.activate(*v).unwrap();
    }
    for (l, v) in tiles {
        // A tile where something already is, is skipped.
        let _occupied = e.add_tile(*l, *v);
    }
    e.commit().unwrap().0
}
