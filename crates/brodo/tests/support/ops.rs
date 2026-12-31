//! Changes to a tree, applied in turn, included by `#[path]` into the tests that draw them at
//! random.

use brodo::topology::Topology;
use brodo::tree::{Coord, TileLevel};

/// One change.
#[derive(Debug, Clone)]
pub enum Op {
    Activate(Coord),
    AddTile(TileLevel, Coord),
    Split(Coord),
}

/// The topology the changes make, one after another, of an empty one.
pub fn build(ops: &[Op]) -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    for op in ops {
        // Refused edits are skipped: the tree's own tests check refusals.
        let _refused = match *op {
            Op::Activate(v) => e.activate(v).map(|_| ()),
            Op::AddTile(l, v) => e.add_tile(l, v),
            Op::Split(v) => e.split_tile(v),
        };
    }
    e.commit().unwrap().0
}
