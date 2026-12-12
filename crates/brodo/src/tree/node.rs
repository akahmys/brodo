//! The tree's internal nodes (ARCHITECTURE.md §4.1, ADR-0013): an upper node of 32³
//! places and a lower node of 16³, each place a child, a tile or empty.

use super::*;

/// What a node holds in one child's place.
#[derive(Debug, Clone, Copy)]
pub(super) enum Slot {
    Child(u32),
    Tile,
    Empty,
}

/// Generates an internal node type: `$dim_log2` is log2 of its edge in children,
/// `$child_log2` log2 of a child's edge in voxels, `$words` the `u64`s of a mask.
macro_rules! internal_node {
    ($(#[$doc:meta])* $name:ident, $dim_log2:expr, $child_log2:expr, $words:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone)]
        pub(super) struct $name {
            pub(super) children: Ranked<$words>,
            pub(super) tiles: Mask<$words>,
            /// Child numbers, in the order of their bits in `children`.
            pub(super) child_ids: Vec<u32>,
        }

        impl $name {
            pub(super) fn new(tiles: Mask<$words>) -> Self {
                Self { children: Ranked::EMPTY, tiles, child_ids: Vec::new() }
            }

            pub(super) fn index(v: Coord) -> usize {
                child_index(v, $child_log2, $dim_log2)
            }

            pub(super) fn slot(&self, v: Coord) -> Slot {
                let i = Self::index(v);
                if self.children.get(i) {
                    Slot::Child(self.child_ids[self.children.count_before(i)])
                } else if self.tiles.get(i) {
                    Slot::Tile
                } else {
                    Slot::Empty
                }
            }

            /// Puts child `id` in the place holding `v`, which was empty or a tile.
            pub(super) fn insert_child(&mut self, v: Coord, id: u32) {
                let i = Self::index(v);
                debug_assert!(!self.children.get(i), "the place holds no child");
                self.tiles.clear(i);
                self.child_ids.insert(self.children.count_before(i), id);
                self.children.set(i);
            }

            pub(super) fn set_tile(&mut self, v: Coord) {
                self.tiles.set(Self::index(v));
            }

            /// Empties the place holding `v`, which holds a tile.
            pub(super) fn clear_tile(&mut self, v: Coord) {
                self.tiles.clear(Self::index(v));
            }

            /// Makes the place holding `v` a tile in place of its child, giving the child's
            /// number, or nothing where there was no child.
            pub(super) fn child_to_tile(&mut self, v: Coord) -> Option<u32> {
                let id = self.remove_child(v)?;
                self.tiles.set(Self::index(v));
                Some(id)
            }

            /// Empties the place holding `v`, giving its child's number, or nothing where
            /// there was no child.
            pub(super) fn remove_child(&mut self, v: Coord) -> Option<u32> {
                let i = Self::index(v);
                if !self.children.get(i) {
                    return None;
                }
                let id = self.child_ids.remove(self.children.count_before(i));
                self.children.clear(i);
                Some(id)
            }

            /// Whether no place holds a child or a tile.
            pub(super) fn is_empty(&self) -> bool {
                self.children.count() + self.tiles.count() == 0
            }

            /// Each child's place and number, in place order.
            pub(super) fn children(&self) -> impl Iterator<Item = (usize, u32)> + '_ {
                self.children.ones().zip(self.child_ids.iter().copied())
            }

            /// The same node with its children numbered `ids`, in place order.
            pub(super) fn with_ids(&self, ids: Vec<u32>) -> Self {
                debug_assert_eq!(ids.len(), self.child_ids.len(), "one number per child");
                Self { children: self.children.clone(), tiles: self.tiles.clone(), child_ids: ids }
            }
        }
    };
}

internal_node!(
    /// An internal node of 32³ children, each a lower node or a tile of 128³ voxels.
    Upper, UPPER_DIM_LOG2, LOWER_SPAN_LOG2, 512
);
internal_node!(
    /// An internal node of 16³ children, each a leaf or a tile of 8³ voxels.
    Lower, LOWER_DIM_LOG2, LEAF_LOG2, 64
);

impl Lower {
    /// Whether every place holds a leaf or a tile.
    pub(super) fn is_full(&self) -> bool {
        self.children.count() + self.tiles.count() == 16 * 16 * 16
    }
}
