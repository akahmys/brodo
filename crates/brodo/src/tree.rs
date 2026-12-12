//! The sparse tree (ARCHITECTURE.md §4.1, ADR-0013): a root map, internal nodes of 32³ and
//! 16³ children, and leaves of 8³ voxels. The tree holds topology only: which regions are
//! leaves, which are tiles, and which are the background. Values belong to fields (§4.2).

use std::collections::BTreeMap;

use crate::error::{NodeKind, TreeError};

mod edit;
mod mask;

use mask::{Mask, Ranked};

/// A voxel coordinate.
pub type Coord = [i32; 3];

/// An axis of the voxels' index space: what a slice is perpendicular to, and what a
/// Hermite set's edge runs along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Axis {
    /// x, a coordinate's first component.
    X,
    /// y, its second.
    Y,
    /// z, its third.
    Z,
}

impl Axis {
    /// The three, in order.
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    /// Its component's index in a coordinate: 0, 1 or 2.
    pub fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }
}

/// log2 of a leaf's edge, in voxels.
#[doc(hidden)]
pub const LEAF_LOG2: u32 = 3;
/// log2 of a lower node's edge, in children.
pub(crate) const LOWER_DIM_LOG2: u32 = 4;
/// log2 of an upper node's edge, in children.
pub(crate) const UPPER_DIM_LOG2: u32 = 5;
/// log2 of a lower node's edge, in voxels.
#[doc(hidden)]
pub const LOWER_SPAN_LOG2: u32 = LEAF_LOG2 + LOWER_DIM_LOG2;
/// log2 of an upper node's edge, in voxels.
#[doc(hidden)]
pub const UPPER_SPAN_LOG2: u32 = LOWER_SPAN_LOG2 + UPPER_DIM_LOG2;

/// The corner of the aligned cube of edge `2^log2` holding `v`, rounding toward negative
/// infinity.
#[doc(hidden)]
pub fn align(v: Coord, log2: u32) -> Coord {
    v.map(|c| (c >> log2) << log2)
}

/// The index of the child holding `v` in a node of `2^dim_log2` children per edge whose
/// children span `2^child_log2` voxels per edge, x fastest.
fn child_index(v: Coord, child_log2: u32, dim_log2: u32) -> usize {
    to_usize(child_place(v, child_log2, dim_log2))
}

/// `child_index` as a `u32`.
#[doc(hidden)]
pub fn child_place(v: Coord, child_log2: u32, dim_log2: u32) -> u32 {
    let mask = (1_u32 << dim_log2) - 1;
    let [x, y, z] = v.map(|c| (c.cast_unsigned() >> child_log2) & mask);
    x | (y << dim_log2) | (z << (2 * dim_log2))
}

/// The origin of child `i` of a node at `origin`, inverting `child_index`.
fn child_origin(origin: Coord, i: usize, child_log2: u32, dim_log2: u32) -> Coord {
    let mask = (1_usize << dim_log2) - 1;
    let at = [i & mask, (i >> dim_log2) & mask, i >> (2 * dim_log2)];
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "each part is below 32, the widest node's edge in children"
    )]
    let off = at.map(|c| (c as i32) << child_log2);
    [origin[0] + off[0], origin[1] + off[1], origin[2] + off[2]]
}

fn to_usize(i: u32) -> usize {
    // Lossless: brodo builds for 64-bit targets alone (`lib.rs`).
    i as usize
}

/// What a node holds in one child's place.
#[derive(Debug, Clone, Copy)]
enum Slot {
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
        struct $name {
            children: Ranked<$words>,
            tiles: Mask<$words>,
            /// Child numbers, in the order of their bits in `children`.
            child_ids: Vec<u32>,
        }

        impl $name {
            fn new(tiles: Mask<$words>) -> Self {
                Self { children: Ranked::EMPTY, tiles, child_ids: Vec::new() }
            }

            fn index(v: Coord) -> usize {
                child_index(v, $child_log2, $dim_log2)
            }

            fn slot(&self, v: Coord) -> Slot {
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
            fn insert_child(&mut self, v: Coord, id: u32) {
                let i = Self::index(v);
                debug_assert!(!self.children.get(i), "the place holds no child");
                self.tiles.clear(i);
                self.child_ids.insert(self.children.count_before(i), id);
                self.children.set(i);
            }

            fn set_tile(&mut self, v: Coord) {
                self.tiles.set(Self::index(v));
            }

            /// Empties the place holding `v`, which holds a tile.
            fn clear_tile(&mut self, v: Coord) {
                self.tiles.clear(Self::index(v));
            }

            /// Makes the place holding `v` a tile in place of its child, giving the child's
            /// number, or nothing where there was no child.
            fn child_to_tile(&mut self, v: Coord) -> Option<u32> {
                let id = self.remove_child(v)?;
                self.tiles.set(Self::index(v));
                Some(id)
            }

            /// Empties the place holding `v`, giving its child's number, or nothing where
            /// there was no child.
            fn remove_child(&mut self, v: Coord) -> Option<u32> {
                let i = Self::index(v);
                if !self.children.get(i) {
                    return None;
                }
                let id = self.child_ids.remove(self.children.count_before(i));
                self.children.clear(i);
                Some(id)
            }

            /// Whether no place holds a child or a tile.
            fn is_empty(&self) -> bool {
                self.children.count() + self.tiles.count() == 0
            }

            /// Each child's place and number, in place order.
            fn children(&self) -> impl Iterator<Item = (usize, u32)> + '_ {
                self.children.ones().zip(self.child_ids.iter().copied())
            }

            /// The same node with its children numbered `ids`, in place order.
            fn with_ids(&self, ids: Vec<u32>) -> Self {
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
    fn is_full(&self) -> bool {
        self.children.count() + self.tiles.count() == 16 * 16 * 16
    }
}

/// What the root holds for one upper node's region.
#[derive(Debug, Clone, Copy)]
enum RootEntry {
    Node(u32),
    Tile,
}

/// A leaf of a tree, by its number in that tree, which a commit renumbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LeafId(u32);

impl LeafId {
    /// The leaf's number.
    pub(crate) fn get(self) -> u32 {
        self.0
    }
}

/// The level a tile sits at, which sets the region it stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TileLevel {
    /// In the root, in an upper node's place: 4096³ voxels.
    Root,
    /// In an upper node, in a lower node's place: 128³ voxels.
    Upper,
    /// In a lower node, in a leaf's place: 8³ voxels.
    Lower,
}

impl TileLevel {
    /// log2 of the edge, in voxels, of the region a tile at this level stands for.
    pub fn edge_log2(self) -> u32 {
        match self {
            TileLevel::Root => UPPER_SPAN_LOG2,
            TileLevel::Upper => LOWER_SPAN_LOG2,
            TileLevel::Lower => LEAF_LOG2,
        }
    }

    /// The edge, in voxels, of the region a tile at this level stands for.
    pub fn edge(self) -> i32 {
        1 << self.edge_log2()
    }

    /// The origin of the region at this level holding the voxel.
    pub fn origin(self, v: Coord) -> Coord {
        align(v, self.edge_log2())
    }
}

/// What holds a voxel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Probe {
    /// A leaf.
    Leaf(LeafId),
    /// A tile at this level.
    Tile(TileLevel),
    /// Nothing: the voxel is in the background.
    Background,
}

/// One step down a probe: a node to go on from, or the answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Node(u32),
    Done(Probe),
}

/// What a node's place holds.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A child node or leaf.
    Child,
    /// A tile covering the place.
    Tile,
    /// Neither child nor tile.
    Empty,
}

/// What deactivating a voxel did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deactivation {
    /// The voxel's leaf was removed, with the nodes above it it left empty.
    Removed,
    /// The voxel was in the background already; nothing changed.
    Background,
}

/// What activating a voxel did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activation {
    /// The voxel's leaf was there already.
    Existing,
    /// The voxel's leaf was created, with the nodes above it that were missing.
    Created,
    /// A tile at this level holds the voxel, which is active already; nothing changed.
    InTile(TileLevel),
}

/// The sparse tree: which regions are leaves, which are tiles, the rest the background.
/// A merge leaves arena entries the root no longer reaches; queries walk from the root, and
/// `compacted` drops them.
#[derive(Debug, Clone, Default)]
pub(crate) struct Tree {
    root: BTreeMap<Coord, RootEntry>,
    upper: Vec<Upper>,
    lower: Vec<Lower>,
    /// Each leaf's origin, its smallest voxel.
    leaves: Vec<Coord>,
}

fn push<T>(arena: &mut Vec<T>, item: T, kind: NodeKind) -> Result<u32, TreeError> {
    let id = next_id(arena.len(), kind)?;
    arena.push(item);
    Ok(id)
}

/// The id of the next of `len` entries of an arena, refused unless the arena's count then
/// still fits a `u32`, so that numbering every entry from 0 in `u32` never overflows.
fn next_id(len: usize, kind: NodeKind) -> Result<u32, TreeError> {
    u32::try_from(len).ok().filter(|id| *id < u32::MAX).ok_or(TreeError::ArenaFull(kind))
}

impl Tree {
    /// An empty tree: every voxel in the background.
    pub fn new() -> Self {
        Self { root: BTreeMap::new(), upper: Vec::new(), lower: Vec::new(), leaves: Vec::new() }
    }

    /// The upper nodes the root reaches, with their origins, by root key.
    fn reached_upper(&self) -> impl Iterator<Item = (Coord, &Upper)> + '_ {
        self.root.iter().filter_map(|(key, entry)| match entry {
            RootEntry::Node(u) => Some((*key, &self.upper[to_usize(*u)])),
            RootEntry::Tile => None,
        })
    }

    /// The lower nodes the root reaches, with their origins, in walking order.
    fn reached_lower(&self) -> impl Iterator<Item = (Coord, &Lower)> + '_ {
        self.reached_upper().flat_map(move |(o, node)| {
            node.children().map(move |(i, l)| {
                (child_origin(o, i, LOWER_SPAN_LOG2, UPPER_DIM_LOG2), &self.lower[to_usize(l)])
            })
        })
    }

    /// The number of leaves.
    #[cfg(test)]
    pub fn leaf_count(&self) -> usize {
        self.reached_lower().map(|(_, n)| n.children.count()).sum()
    }

    /// The number of tiles at a level.
    #[cfg(test)]
    pub fn tile_count(&self, level: TileLevel) -> usize {
        match level {
            TileLevel::Root => self.root.values().filter(|e| matches!(e, RootEntry::Tile)).count(),
            TileLevel::Upper => self.reached_upper().map(|(_, n)| n.tiles.count()).sum(),
            TileLevel::Lower => self.reached_lower().map(|(_, n)| n.tiles.count()).sum(),
        }
    }

    /// A leaf's origin, its smallest voxel.
    #[cfg(test)]
    pub fn leaf_origin(&self, leaf: LeafId) -> Result<Coord, TreeError> {
        self.leaves.get(to_usize(leaf.0)).copied().ok_or(TreeError::UnknownLeaf(leaf.0))
    }

    /// Every leaf with its origin, by root key, then by place in each node.
    pub fn leaves(&self) -> impl Iterator<Item = (LeafId, Coord)> + '_ {
        self.reached_lower().flat_map(move |(o, node)| {
            node.children()
                .map(move |(j, id)| (LeafId(id), child_origin(o, j, LEAF_LOG2, LOWER_DIM_LOG2)))
        })
    }

    /// Every tile with its level and origin, by root key, then by place in each node.
    pub fn tiles(&self) -> Vec<(TileLevel, Coord)> {
        let mut out = Vec::new();
        for (key, entry) in &self.root {
            match entry {
                RootEntry::Tile => out.push((TileLevel::Root, *key)),
                RootEntry::Node(u) => self.upper_tiles(*u, *key, &mut out),
            }
        }
        out
    }

    fn upper_tiles(&self, u: u32, origin: Coord, out: &mut Vec<(TileLevel, Coord)>) {
        let node = &self.upper[to_usize(u)];
        let at = |i| child_origin(origin, i, LOWER_SPAN_LOG2, UPPER_DIM_LOG2);
        out.extend(node.tiles.ones().map(|i| (TileLevel::Upper, at(i))));
        for (i, l) in node.children() {
            let lower = &self.lower[to_usize(l)];
            let o = at(i);
            out.extend(
                lower
                    .tiles
                    .ones()
                    .map(|j| (TileLevel::Lower, child_origin(o, j, LEAF_LOG2, LOWER_DIM_LOG2))),
            );
        }
    }

    /// What holds the voxel.
    pub fn probe(&self, v: Coord) -> Probe {
        let u = match self.root_step(v) {
            Step::Node(u) => u,
            Step::Done(p) => return p,
        };
        match self.upper_step(u, v) {
            Step::Node(l) => self.lower_step(l, v),
            Step::Done(p) => p,
        }
    }

    /// The first step of a probe: the upper node holding the voxel, or the answer.
    pub(crate) fn root_step(&self, v: Coord) -> Step {
        match self.root.get(&align(v, UPPER_SPAN_LOG2)) {
            None => Step::Done(Probe::Background),
            Some(RootEntry::Tile) => Step::Done(Probe::Tile(TileLevel::Root)),
            Some(RootEntry::Node(u)) => Step::Node(*u),
        }
    }

    /// The second step, from upper node `u`, which holds the voxel: the lower node holding
    /// it, or the answer.
    pub(crate) fn upper_step(&self, u: u32, v: Coord) -> Step {
        match self.upper[to_usize(u)].slot(v) {
            Slot::Empty => Step::Done(Probe::Background),
            Slot::Tile => Step::Done(Probe::Tile(TileLevel::Upper)),
            Slot::Child(l) => Step::Node(l),
        }
    }

    /// The last step, from lower node `l`, which holds the voxel.
    pub(crate) fn lower_step(&self, l: u32, v: Coord) -> Probe {
        match self.lower[to_usize(l)].slot(v) {
            Slot::Empty => Probe::Background,
            Slot::Tile => Probe::Tile(TileLevel::Lower),
            Slot::Child(id) => Probe::Leaf(LeafId(id)),
        }
    }

    /// Whether an upper node holds the region of 4096³ voxels holding the voxel.
    pub(crate) fn has_upper_node(&self, v: Coord) -> bool {
        matches!(self.root.get(&align(v, UPPER_SPAN_LOG2)), Some(RootEntry::Node(_)))
    }

    /// What each place of the upper node at `key` holds, x fastest; nothing if no upper
    /// node is there.
    pub(crate) fn upper_places(&self, key: Coord) -> Vec<Place> {
        let Some(RootEntry::Node(u)) = self.root.get(&key) else { return Vec::new() };
        let node = &self.upper[to_usize(*u)];
        (0..32 * 32 * 32)
            .map(|i| {
                if node.children.get(i) {
                    Place::Child
                } else if node.tiles.get(i) {
                    Place::Tile
                } else {
                    Place::Empty
                }
            })
            .collect()
    }

    /// The root's keys, upper nodes' and root tiles' alike, in key order.
    pub(crate) fn root_keys(&self) -> impl Iterator<Item = Coord> + '_ {
        self.root.keys().copied()
    }

    /// Whether a lower node holds the region of 128³ voxels holding the voxel: if not, and no
    /// tile does, every voxel of that region is the background.
    pub(crate) fn has_lower_node(&self, v: Coord) -> bool {
        match self.root.get(&align(v, UPPER_SPAN_LOG2)) {
            Some(RootEntry::Node(u)) => matches!(self.upper[to_usize(*u)].slot(v), Slot::Child(_)),
            Some(RootEntry::Tile) | None => false,
        }
    }

    /// The same tree with arenas holding only what the root reaches, numbered in walking
    /// order.
    pub fn compacted(&self) -> Result<Tree, TreeError> {
        let mut out = Tree::new();
        for (key, entry) in &self.root {
            let RootEntry::Node(u) = entry else {
                out.root.insert(*key, RootEntry::Tile);
                continue;
            };
            let mut lowers = Vec::new();
            for (_, l) in self.upper[to_usize(*u)].children() {
                let lower = &self.lower[to_usize(l)];
                let mut ids = Vec::new();
                for (_, leaf) in lower.children() {
                    ids.push(push(&mut out.leaves, self.leaves[to_usize(leaf)], NodeKind::Leaf)?);
                }
                lowers.push(push(&mut out.lower, lower.with_ids(ids), NodeKind::Lower)?);
            }
            let node = self.upper[to_usize(*u)].with_ids(lowers);
            let id = push(&mut out.upper, node, NodeKind::Upper)?;
            out.root.insert(*key, RootEntry::Node(id));
        }
        Ok(out)
    }

    /// The arena lengths: upper nodes, lower nodes, leaves.
    #[cfg(test)]
    pub(crate) fn arena_lens(&self) -> [usize; 3] {
        [self.upper.len(), self.lower.len(), self.leaves.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arena_holds_no_more_entries_than_a_u32_counts() {
        let last = u32::MAX as usize - 1;
        assert_eq!(next_id(last, NodeKind::Leaf), Ok(u32::MAX - 1));
        assert_eq!(next_id(last + 1, NodeKind::Leaf), Err(TreeError::ArenaFull(NodeKind::Leaf)));
    }

    #[test]
    fn negative_coordinates_round_down() {
        let mut t = Tree::new();
        assert_eq!(t.activate([-1, -1, -1]), Ok(Activation::Created));
        let Probe::Leaf(id) = t.probe([-1, -1, -1]) else { panic!() };
        assert_eq!(t.leaf_origin(id), Ok([-8, -8, -8]));
        assert_eq!(t.probe([-8, -8, -8]), Probe::Leaf(id));
        assert_eq!(t.probe([-9, -1, -1]), Probe::Background);
        assert_eq!(t.probe([0, 0, 0]), Probe::Background);
        assert_eq!(t.activate([-8, -2, -5]), Ok(Activation::Existing));
    }

    /// An upper node's places, x fastest, read from its masks: the order pentola's `label`
    /// walks an upper node in, on which its labels rest.
    #[test]
    fn an_upper_nodes_places_run_x_fastest() {
        let mut t = Tree::new();
        assert_eq!(t.activate([128, 256, 384]), Ok(Activation::Created));
        assert_eq!(t.add_tile(TileLevel::Upper, [640, 0, 0]), Ok(()));
        let places = t.upper_places([0, 0, 0]);
        assert_eq!(places.len(), 32 * 32 * 32);
        assert_eq!(places[1 + 32 * (2 + 32 * 3)], Place::Child);
        assert_eq!(places[5], Place::Tile);
        assert_eq!(places.iter().filter(|p| **p != Place::Empty).count(), 2);
        assert!(t.upper_places([4096, 0, 0]).is_empty());
    }

    #[test]
    fn leaves_either_side_of_a_root_boundary_differ() {
        let mut t = Tree::new();
        assert_eq!(t.activate([4095, 0, 0]), Ok(Activation::Created));
        assert_eq!(t.activate([4096, 0, 0]), Ok(Activation::Created));
        assert_ne!(t.probe([4095, 0, 0]), t.probe([4096, 0, 0]));
        assert_eq!(t.leaf_count(), 2);
        let Probe::Leaf(id) = t.probe([4096, 7, 7]) else { panic!() };
        assert_eq!(t.leaf_origin(id), Ok([4096, 0, 0]));
    }
}
