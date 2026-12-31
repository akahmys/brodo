//! A tile's level at random, included by `#[path]` into the tests that draw trees at random.

use brodo::tree::TileLevel;
use proptest::prelude::*;

/// Root tiles are rarer: splitting one makes 36 862 tiles.
pub fn level() -> impl Strategy<Value = TileLevel> {
    prop_oneof![1 => Just(TileLevel::Root), 3 => Just(TileLevel::Upper), 3 => Just(TileLevel::Lower)]
}
