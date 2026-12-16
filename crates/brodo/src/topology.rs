//! A topology: the tree, a stamp unique in the process, and its leaves and tiles numbered in
//! the Morton order of their origins (ARCHITECTURE.md §4.2, ADR-0014). It is edited only
//! through a `TopologyEditor`, whose commit gives a new topology and the `Remap` to it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::TreeError;
pub use crate::manifest::{DIRECTIONS, Offset};
use crate::manifest::{LeafManifest, Neighbour};
use crate::tree::{
    Activation, Coord, Deactivation, LOWER_DIM_LOG2, LeafId, Probe, Step, TileLevel, Tree,
    UPPER_DIM_LOG2,
};

mod edit;

pub use edit::{LeafSource, Part, PartRange, Remap, TileSource, TopologyEditor};

static NEXT_STAMP: AtomicU64 = AtomicU64::new(1);

fn next_stamp() -> u64 {
    NEXT_STAMP.fetch_add(1, Ordering::Relaxed)
}

/// Each byte with its bits spread to every third bit.
const SPREAD: [u32; 256] = {
    let mut t = [0_u32; 256];
    let mut i: u32 = 0;
    while i < 256 {
        let mut b = 0;
        while b < 8 {
            t[i as usize] |= ((i >> b) & 1) << (3 * b);
            b += 1;
        }
        i += 1;
    }
    t
};

/// The Morton key of a coordinate: the bits of the three axes interleaved, x lowest, each
/// axis offset so that negative coordinates come first.
pub(crate) fn morton(c: Coord) -> u128 {
    let spread = |a: i32| {
        let x = a.cast_unsigned() ^ 0x8000_0000;
        x.to_le_bytes().iter().zip([0, 24, 48, 72]).fold(0_u128, |acc, (byte, shift)| {
            acc | (u128::from(SPREAD[usize::from(*byte)]) << shift)
        })
    };
    spread(c[0]) | (spread(c[1]) << 1) | (spread(c[2]) << 2)
}

fn to_usize(i: u32) -> usize {
    // Lossless: brodo builds for 64-bit targets alone (`lib.rs`).
    i as usize
}

/// A leaf of a topology, numbered in the Morton order of the leaves' origins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LeafNumber(pub(crate) u32);

impl LeafNumber {
    /// The leaf numbered `n`. A number no leaf of a topology has is refused where it is used,
    /// as `TreeError::UnknownLeaf` or `FieldError::UnknownLeaf`.
    pub const fn new(n: u32) -> Self {
        Self(n)
    }

    /// The number.
    pub fn get(self) -> u32 {
        self.0
    }
}

/// A tile of a topology, numbered in the Morton order of the tiles' origins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TileNumber(pub(crate) u32);

impl TileNumber {
    /// The tile numbered `n`. A number no tile of a topology has is refused where it is used,
    /// as `TreeError::UnknownTile` or `FieldError::UnknownTile`.
    pub const fn new(n: u32) -> Self {
        Self(n)
    }

    /// The number.
    pub fn get(self) -> u32 {
        self.0
    }
}

/// What holds a voxel in a topology.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Location {
    /// A leaf.
    Leaf(LeafNumber),
    /// A tile, with its level.
    Tile(TileNumber, TileLevel),
    /// Nothing: the background.
    Background,
}

/// The tree with its stamp and numbering.
#[derive(Debug, Clone)]
pub struct Topology {
    tree: Tree,
    stamp: u64,
    /// Leaf origins, by leaf number.
    leaves: Vec<Coord>,
    /// Leaf numbers, by the tree's leaf id.
    leaf_numbers: Vec<u32>,
    /// Tile levels and origins, by tile number.
    tiles: Vec<(TileLevel, Coord)>,
    /// Tile numbers, by origin; tiles never share one.
    tile_numbers: BTreeMap<Coord, u32>,
    manifest: LeafManifest,
}

impl Default for Topology {
    fn default() -> Self {
        Self::new()
    }
}

impl Topology {
    /// An empty topology.
    pub fn new() -> Self {
        Self {
            tree: Tree::new(),
            stamp: next_stamp(),
            leaves: Vec::new(),
            leaf_numbers: Vec::new(),
            tiles: Vec::new(),
            tile_numbers: BTreeMap::new(),
            manifest: LeafManifest::empty(),
        }
    }

    fn from_tree(tree: Tree) -> Result<Self, TreeError> {
        let mut leaves: Vec<(LeafId, Coord)> = tree.leaves().collect();
        leaves.sort_by_cached_key(|(_, o)| morton(*o));
        let mut leaf_numbers = vec![0; leaves.len()];
        for ((id, _), n) in leaves.iter().zip(0_u32..) {
            leaf_numbers[to_usize(id.get())] = n;
        }
        let mut tiles = tree.tiles();
        u32::try_from(tiles.len()).map_err(|_| TreeError::TooManyTiles)?;
        tiles.sort_by_cached_key(|(_, o)| morton(*o));
        let tile_numbers = tiles.iter().zip(0_u32..).map(|((_, o), n)| (*o, n)).collect();
        let mut t = Self {
            tree,
            stamp: next_stamp(),
            leaves: leaves.into_iter().map(|(_, o)| o).collect(),
            leaf_numbers,
            tiles,
            tile_numbers,
            manifest: LeafManifest::empty(),
        };
        // Neighbours in Morton order mostly share their lower node: a path keeps it.
        let mut path = Path::default();
        t.manifest = LeafManifest::build(&t.leaves, |v| t.locate_on(&mut path, v));
        Ok(t)
    }

    /// Whether an upper node holds the voxel's region of 4096³ voxels.
    #[doc(hidden)]
    pub fn has_upper_node(&self, v: Coord) -> bool {
        self.tree.has_upper_node(v)
    }

    /// Whether a lower node holds the voxel's region of 128³ voxels.
    #[doc(hidden)]
    pub fn has_lower_node(&self, v: Coord) -> bool {
        self.tree.has_lower_node(v)
    }

    /// What each place of the upper node at `key` holds, x fastest.
    #[doc(hidden)]
    pub fn upper_places(&self, key: Coord) -> Vec<crate::tree::Place> {
        self.tree.upper_places(key)
    }

    /// What each place of the lower node holding voxel `v` holds, x fastest; nothing when
    /// no lower node holds it.
    #[doc(hidden)]
    pub fn lower_places(&self, v: Coord) -> Vec<crate::tree::Place> {
        self.tree.lower_places(v)
    }

    /// The root's keys, in key order.
    #[doc(hidden)]
    pub fn root_keys(&self) -> impl Iterator<Item = Coord> + '_ {
        self.tree.root_keys()
    }

    /// The topology's identity stamp.
    #[doc(hidden)]
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// The number of leaves.
    pub fn leaf_count(&self) -> usize {
        self.leaves.len()
    }

    /// The number of tiles.
    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    /// Every leaf number, in order.
    pub fn leaf_numbers(&self) -> impl Iterator<Item = LeafNumber> + use<> {
        // The count fits a u32: leaves are numbered by the tree in u32.
        (0..).take(self.leaves.len()).map(LeafNumber)
    }

    /// Every tile number, in order.
    pub fn tile_numbers(&self) -> impl Iterator<Item = TileNumber> + use<> {
        // The count fits a u32: `from_tree` refuses more tiles.
        (0..).take(self.tiles.len()).map(TileNumber)
    }

    /// A leaf's origin, its smallest voxel.
    pub fn leaf_origin(&self, n: LeafNumber) -> Result<Coord, TreeError> {
        self.leaves.get(to_usize(n.0)).copied().ok_or(TreeError::UnknownLeaf(n.0))
    }

    /// The coordinates of a leaf's 512 voxels in the order of its values, x fastest, then
    /// y, then z: to zip with `Field::leaf` or `Field::leaf_mut`.
    pub fn leaf_voxels(
        &self,
        n: LeafNumber,
    ) -> Result<impl ExactSizeIterator<Item = Coord> + use<>, TreeError> {
        let o = self.leaf_origin(n)?;
        Ok((0..512_i32).map(move |i| [o[0] + (i & 7), o[1] + (i >> 3 & 7), o[2] + (i >> 6)]))
    }

    /// A tile's level and origin.
    pub fn tile(&self, n: TileNumber) -> Result<(TileLevel, Coord), TreeError> {
        self.tiles.get(to_usize(n.0)).copied().ok_or(TreeError::UnknownTile(n.0))
    }

    /// What lies next to a leaf, by direction number (`Offset`), made from the leaf's row of
    /// the manifest (§4.3).
    pub fn neighbours(&self, n: LeafNumber) -> Result<[Location; DIRECTIONS], TreeError> {
        let row = self.manifest.row(n)?;
        let mut out = [Location::Background; DIRECTIONS];
        for (o, d) in out.iter_mut().zip(Offset::all()) {
            *o = self.neighbour_of(row.at(d));
        }
        Ok(out)
    }

    /// A leaf's row of the manifest, as it keeps it.
    pub(crate) fn row(&self, n: LeafNumber) -> Result<&crate::manifest::Row, TreeError> {
        self.manifest.row(n)
    }

    /// What lies next to a leaf in one direction.
    pub fn neighbour(&self, n: LeafNumber, d: Offset) -> Result<Location, TreeError> {
        Ok(self.neighbour_of(self.manifest.row(n)?.at(d)))
    }

    /// A row's neighbour as a `Location`, a tile's level its tile's.
    fn neighbour_of(&self, k: Neighbour) -> Location {
        match k {
            Neighbour::Leaf(m) => Location::Leaf(LeafNumber(m)),
            // Every tile a row numbers is one of this topology's, numbered by `from_tree`.
            Neighbour::Tile(m) => Location::Tile(TileNumber(m), self.tiles[to_usize(m)].0),
            Neighbour::Background => Location::Background,
        }
    }

    /// What holds the voxel.
    pub fn locate(&self, v: Coord) -> Location {
        self.number(self.tree.probe(v), v)
    }

    /// A probe's answer for the voxel, numbered.
    fn number(&self, p: Probe, v: Coord) -> Location {
        match p {
            // Every leaf and tile of the tree was numbered by `from_tree`.
            Probe::Leaf(id) => Location::Leaf(LeafNumber(self.leaf_numbers[to_usize(id.get())])),
            Probe::Tile(level) => {
                Location::Tile(TileNumber(self.tile_numbers[&level.origin(v)]), level)
            }
            Probe::Background => Location::Background,
        }
    }

    /// What holds the voxel, starting from the deepest region of `path` that holds it, and
    /// updating `path` (`ValueAccessor`). A `path` last used with another topology is
    /// emptied first, so that it answers as a new one would.
    #[doc(hidden)]
    pub fn locate_on(&self, path: &mut Path, v: Coord) -> Location {
        if path.stamp != self.stamp {
            path.stamp = self.stamp;
            (path.upper, path.lower, path.leaf) = Default::default();
        }
        let (leaf_o, lower_o, upper_o) =
            (TileLevel::Lower.origin(v), TileLevel::Upper.origin(v), TileLevel::Root.origin(v));
        if let Cached::Warm(o, loc) = path.leaf
            && o == leaf_o
        {
            path.hit(0);
            return loc;
        }
        let probe = match (path.lower, path.upper) {
            (Cached::Warm(o, l), _) if o == lower_o => {
                path.hit(1);
                self.tree.lower_step(l, v)
            }
            (_, Cached::Warm(o, u)) if o == upper_o => {
                path.hit(2);
                self.below_upper(path, u, v)
            }
            (Cached::Warm(..) | Cached::Cold, Cached::Warm(..) | Cached::Cold) => {
                path.hit(3);
                match self.tree.root_step(v) {
                    Step::Node(u) => {
                        path.upper = Cached::Warm(upper_o, u);
                        self.below_upper(path, u, v)
                    }
                    Step::Done(p) => p,
                }
            }
        };
        let loc = self.number(probe, v);
        path.leaf = Cached::Warm(leaf_o, loc);
        loc
    }

    fn below_upper(&self, path: &mut Path, u: u32, v: Coord) -> Probe {
        match self.tree.upper_step(u, v) {
            Step::Node(l) => {
                path.lower = Cached::Warm(TileLevel::Upper.origin(v), l);
                self.tree.lower_step(l, v)
            }
            Step::Done(p) => p,
        }
    }

    /// A topology covering every voxel this one's or `other`'s leaves and tiles cover, and
    /// no other (ADR-0014): every leaf of either, and a tile wherever either covers a region
    /// whole and neither holds finer content in it. The finer is kept: a tile of one holding
    /// a leaf or a smaller tile of the other is split down to it, each level on the way a
    /// node whose other places are tiles one level down, as `TopologyEditor::split_tile`
    /// splits. Each tile is so covered whole by a tile of an input or by nothing, and a
    /// field of either input moves onto the union by `Remap::between` without a merge. The
    /// same leaves and tiles whichever input comes first; more tiles than a `u32` numbers is
    /// refused as `TreeError::TooManyTiles`.
    pub fn union(&self, other: &Topology) -> Result<Topology, TreeError> {
        let inputs = [self, other];
        let keys: BTreeSet<Coord> = inputs.iter().flat_map(|t| t.root_keys()).collect();
        let mut tiles = Vec::new();
        for key in keys {
            union_tiles(inputs, TileLevel::Root, key, &mut tiles);
        }
        let empty = Topology::new();
        let mut e = empty.edit();
        for o in inputs.iter().flat_map(|t| &t.leaves) {
            e.activate(*o)?;
        }
        for (level, o) in tiles {
            e.add_tile(level, o)?;
        }
        Ok(e.commit()?.0)
    }

    /// What this topology holds in the region at `level` and `o`.
    fn holds_in(&self, level: TileLevel, o: Coord) -> Holds {
        match self.locate(o) {
            Location::Tile(_, l) if l.edge() >= level.edge() => Holds::Whole,
            Location::Leaf(_) | Location::Tile(..) => Holds::Finer,
            Location::Background => match level {
                TileLevel::Root if self.has_upper_node(o) => Holds::Finer,
                TileLevel::Upper if self.has_lower_node(o) => Holds::Finer,
                TileLevel::Root | TileLevel::Upper | TileLevel::Lower => Holds::Nothing,
            },
        }
    }
}

/// What a path remembers of one level: nothing yet, or the region it last held, by origin.
#[derive(Debug, Clone, Copy, Default)]
enum Cached<T> {
    #[default]
    Cold,
    Warm(Coord, T),
}

/// The regions last visited in a topology's tree, with their nodes and what held the last
/// leaf-sized region (ARCHITECTURE.md §4.4).
#[doc(hidden)]
#[derive(Debug, Clone, Default)]
pub struct Path {
    /// The stamp of the topology it was last used with.
    stamp: u64,
    upper: Cached<u32>,
    lower: Cached<u32>,
    leaf: Cached<Location>,
    /// Lookups answered from the leaf, lower, upper level, and from the root.
    #[cfg(test)]
    pub(crate) hits: [u64; 4],
}

impl Path {
    #[cfg(test)]
    fn hit(&mut self, level: usize) {
        self.hits[level] += 1;
    }

    #[cfg(not(test))]
    fn hit(&mut self, _level: usize) {}
}

/// What a topology holds in a region: nothing, a tile covering it whole, or finer content,
/// a leaf or a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holds {
    Nothing,
    Whole,
    Finer,
}

/// The union's tiles in the region at `level` and `o`: one tile if an input covers it whole
/// and neither holds finer content, else those of each child region where one does; a
/// leaf's region holding a leaf is that leaf, not a tile.
// Bounded recursion: each call goes one tile level finer, root to upper to lower, and the
// lower level calls no further, so the depth is at most three.
fn union_tiles(
    inputs: [&Topology; 2],
    level: TileLevel,
    o: Coord,
    tiles: &mut Vec<(TileLevel, Coord)>,
) {
    let held = inputs.map(|t| t.holds_in(level, o));
    if !held.contains(&Holds::Finer) {
        if held.contains(&Holds::Whole) {
            tiles.push((level, o));
        }
        return;
    }
    let (child, side) = match level {
        TileLevel::Root => (TileLevel::Upper, 1 << UPPER_DIM_LOG2),
        TileLevel::Upper => (TileLevel::Lower, 1 << LOWER_DIM_LOG2),
        TileLevel::Lower => return,
    };
    let edge = child.edge();
    for i in 0..side * side * side {
        let at = [i % side, i / side % side, i / (side * side)].map(|c| c * edge);
        union_tiles(inputs, child, [o[0] + at[0], o[1] + at[1], o[2] + at[2]], tiles);
    }
}

#[cfg(test)]
mod tests;
