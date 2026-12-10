//! A topology: the tree, a stamp unique in the process, and its leaves and tiles numbered in
//! the Morton order of their origins (ARCHITECTURE.md §4.2, ADR-0014). It is edited only
//! through a `TopologyEditor`, whose commit gives a new topology and the `Remap` to it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::TreeError;
use crate::manifest::{DIRECTIONS, LeafManifest};
use crate::tree::{
    Activation, Coord, Deactivation, LOWER_DIM_LOG2, LeafId, Probe, Step, TileLevel, Tree,
    UPPER_DIM_LOG2,
};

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

    /// The leaf manifest: what lies next to each leaf (§4.3).
    pub fn manifest(&self) -> &LeafManifest {
        &self.manifest
    }

    /// What lies next to a leaf, by direction number (`Offset`).
    pub fn neighbours(&self, n: LeafNumber) -> Result<&[Location; DIRECTIONS], TreeError> {
        self.manifest.neighbours(n)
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
    /// updating `path` (`ValueAccessor`). `path` must have been used with this topology
    /// only, as an accessor ensures by borrowing it.
    #[doc(hidden)]
    pub fn locate_on(&self, path: &mut Path, v: Coord) -> Location {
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

    /// An editor of a copy of this topology, which stays usable with its fields.
    pub fn edit(&self) -> TopologyEditor<'_> {
        TopologyEditor {
            old: self,
            tree: self.tree.clone(),
            removed: BTreeSet::new(),
            cleared: [BTreeSet::new(), BTreeSet::new()],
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

/// Edits a copy of a topology; `commit` makes it a new topology.
#[derive(Debug)]
pub struct TopologyEditor<'a> {
    old: &'a Topology,
    tree: Tree,
    /// The origins of the leaf-sized regions whose leaves or tiles the edit removed: what
    /// the commit puts there takes nothing of the old values.
    removed: BTreeSet<Coord>,
    /// The origins of the root's and upper nodes' regions whose tiles the edit removed, the
    /// same of them.
    cleared: [BTreeSet<Coord>; 2],
}

impl TopologyEditor<'_> {
    /// Makes the voxel's region a leaf; inside a tile it changes nothing (`Tree::activate`).
    pub fn activate(&mut self, v: Coord) -> Result<Activation, TreeError> {
        self.tree.activate(v)
    }

    /// Removes the leaf holding the voxel, and the nodes it leaves empty
    /// (`Tree::deactivate`); in a tile it is refused. A leaf or tile the same edit puts in
    /// its region takes nothing of the removed leaf's values: it starts from the background.
    pub fn deactivate(&mut self, v: Coord) -> Result<Deactivation, TreeError> {
        let d = self.tree.deactivate(v)?;
        if matches!(d, Deactivation::Removed) {
            self.removed.insert(TileLevel::Lower.origin(v));
        }
        Ok(d)
    }

    /// Removes the tile holding the voxel, at whatever level, and the nodes it leaves empty
    /// (`Tree::remove_tile`), giving the tile's level; a voxel in no tile is refused. A leaf
    /// or tile the same edit puts in its region takes nothing of the removed tile's value:
    /// it starts from the background.
    pub fn remove_tile(&mut self, v: Coord) -> Result<TileLevel, TreeError> {
        let level = self.tree.remove_tile(v)?;
        let origin = level.origin(v);
        match level {
            TileLevel::Root => self.cleared[0].insert(origin),
            TileLevel::Upper => self.cleared[1].insert(origin),
            TileLevel::Lower => self.removed.insert(origin),
        };
        Ok(level)
    }

    /// Makes the region of the given level holding the voxel a tile (`Tree::add_tile`).
    pub fn add_tile(&mut self, level: TileLevel, v: Coord) -> Result<(), TreeError> {
        self.tree.add_tile(level, v)
    }

    /// Splits the tile holding the voxel down to its leaf (`Tree::split_tile`). Every tile in
    /// a region becomes leaves by one call per leaf origin in it that a tile holds, found by
    /// `Topology::locate`, in one editor: its `commit` gives one `Remap`, and each new leaf
    /// takes each field's tile value. A root tile alone splits into 512³ leaves.
    pub fn split_tile(&mut self, v: Coord) -> Result<(), TreeError> {
        self.tree.split_tile(v).map(|_| ())
    }

    /// Merges the child holding the voxel into a tile at `level`: a leaf into a tile in its
    /// lower node (`Lower`), or a lower node into a tile in its upper node (`Upper`), which
    /// every place of the lower node must fill, with leaves or tiles (ADR-0014). Merging into
    /// a root tile is not built.
    pub fn merge(&mut self, level: TileLevel, v: Coord) -> Result<(), TreeError> {
        self.tree.merge(level, v)
    }

    /// The edited topology, with a new stamp, and the remap to it from the old one. Where
    /// each new value comes from is found by locating each new leaf's and tile's origin in
    /// the old topology, and each region a merged tile covers, but for the regions whose
    /// leaves the edit removed, which are the background. The tree's arenas are rebuilt, so
    /// nothing a merge left unreachable outlives the commit.
    pub fn commit(self) -> Result<(Topology, Remap), TreeError> {
        let new = Topology::from_tree(self.tree.compacted()?)?;
        let old = Before {
            old: self.old,
            tree: &self.old.tree,
            removed: &self.removed,
            cleared: &self.cleared,
            edited: true,
        };
        let remap = sources(&old, &new)?;
        Ok((new, remap))
    }
}

/// The remap from `old`, as an edit or no edit leaves it, to `new`: where each new leaf's
/// and tile's values come from.
fn sources(old: &Before<'_>, new: &Topology) -> Result<Remap, TreeError> {
    let leaves = new
        .leaves
        .iter()
        .map(|o| match old.locate(*o) {
            Location::Leaf(n) => LeafSource::Leaf(n),
            Location::Tile(t, _) => LeafSource::Split(t),
            Location::Background => LeafSource::Background,
        })
        .collect();
    let mut parts = Vec::new();
    let tiles = new
        .tiles
        .iter()
        .map(|(l, o)| tile_source(old, *l, *o, &mut parts))
        .collect::<Result<_, _>>()?;
    Ok(Remap { from: old.old.stamp, to: new.stamp, leaves, tiles, parts })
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

/// Leaf-sized regions in a lower node's region.
const LOWER_REGIONS: u32 = 4096;

/// The old topology as an edit leaves it to its commit: the regions whose leaves or tiles
/// the edit removed are the background.
struct Before<'a> {
    old: &'a Topology,
    /// The old topology's tree, for what its nodes hold.
    tree: &'a Tree,
    removed: &'a BTreeSet<Coord>,
    cleared: &'a [BTreeSet<Coord>; 2],
    /// Whether an edit made the new topology from the old, rather than the two being
    /// unrelated (`Remap::between`).
    edited: bool,
}

impl Before<'_> {
    /// Whether the edit removed a root's or an upper node's tile holding the voxel.
    fn cleared(&self, v: Coord) -> bool {
        self.cleared[0].contains(&TileLevel::Root.origin(v))
            || self.cleared[1].contains(&TileLevel::Upper.origin(v))
    }

    fn locate(&self, v: Coord) -> Location {
        if self.cleared(v) || self.removed.contains(&TileLevel::Lower.origin(v)) {
            Location::Background
        } else {
            self.old.locate(v)
        }
    }

    /// Whether the edit removed a leaf or a tile in the region a tile at `level` and
    /// `origin` covers.
    fn removed_in(&self, level: TileLevel, origin: Coord) -> bool {
        if self.cleared(origin) {
            return true;
        }
        let region = |c: &Coord| level.origin(*c);
        self.removed
            .range([origin[0], i32::MIN, i32::MIN]..)
            .take_while(|c| region(c)[0] == origin[0])
            .any(|c| region(c) == origin)
    }
}

/// Where a new tile at `level` and `origin` comes from, pushing a merged tile's parts.
fn tile_source(
    old: &Before<'_>,
    level: TileLevel,
    origin: Coord,
    parts: &mut Vec<Part>,
) -> Result<TileSource, TreeError> {
    let start = parts.len();
    // At every level, what held the region before the edit, its removals aside: a tile over
    // all of it is the source only if the edit removed no leaf in it.
    match level {
        TileLevel::Upper => match old.old.locate(origin) {
            Location::Tile(t, TileLevel::Root | TileLevel::Upper)
                if !old.removed_in(level, origin) =>
            {
                return Ok(TileSource::Tile(t));
            }
            // No lower node there, and no tile above it: the whole region was the background.
            Location::Background if !old.tree.has_lower_node(origin) => {
                return Ok(TileSource::Background);
            }
            Location::Leaf(_) | Location::Tile(..) | Location::Background => {
                upper_parts(old, origin, parts);
            }
        },
        // A leaf's region: `Before::locate` holds a removed leaf's as the background.
        TileLevel::Lower => match old.locate(origin) {
            // The same tile, or a larger one it was split from.
            Location::Tile(t, _) => return Ok(TileSource::Tile(t)),
            Location::Leaf(n) => parts.push(Part::Leaf(n)),
            Location::Background => return Ok(TileSource::Background),
        },
        // Nothing merges into a root tile: it is the same tile, or one added where nothing
        // was, where the edit removed every leaf, or where it removed the tile. Between
        // unrelated topologies, one over anything else is refused (ADR-0014).
        TileLevel::Root => {
            return match old.locate(origin) {
                Location::Tile(t, TileLevel::Root) => Ok(TileSource::Tile(t)),
                Location::Background if !old.tree.has_upper_node(origin) => {
                    Ok(TileSource::Background)
                }
                Location::Leaf(_) | Location::Tile(..) | Location::Background if old.edited => {
                    Ok(TileSource::Background)
                }
                Location::Leaf(_) | Location::Tile(..) | Location::Background => {
                    Err(TreeError::MergeUnsupported(TileLevel::Root))
                }
            };
        }
    }
    // Only regions that were the background: an added tile, not a merge.
    if parts.get(start..).unwrap_or(&[]).iter().all(|p| matches!(p, Part::Background(_))) {
        parts.truncate(start);
        return Ok(TileSource::Background);
    }
    let at = |i: usize| u32::try_from(i).map_err(|_| TreeError::TooManyParts);
    Ok(TileSource::Merged(PartRange { start: at(start)?, end: at(parts.len())? }))
}

/// The parts of a new upper-level tile: what held each leaf-sized region of its lower
/// node's region, the empty ones counted together.
fn upper_parts(old: &Before<'_>, origin: Coord, parts: &mut Vec<Part>) {
    let mut empty = 0;
    for i in 0..LOWER_REGIONS {
        let at = [i % 16, i / 16 % 16, i / 256].map(|c| c.cast_signed() * 8);
        match old.locate([origin[0] + at[0], origin[1] + at[1], origin[2] + at[2]]) {
            Location::Leaf(n) => parts.push(Part::Leaf(n)),
            Location::Tile(t, _) => parts.push(Part::Tile(t)),
            Location::Background => empty += 1,
        }
    }
    if empty > 0 {
        parts.push(Part::Background(empty));
    }
}

/// Where a new leaf's values come from (ADR-0014).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeafSource {
    /// An old leaf.
    Leaf(LeafNumber),
    /// The old tile it was split from: every voxel takes the tile's value.
    Split(TileNumber),
    /// The background: it was activated where nothing was, or where the edit removed a
    /// leaf.
    Background,
}

/// Where a new tile's value comes from (ADR-0014).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileSource {
    /// An old tile: the same one, or a larger one it was split from.
    Tile(TileNumber),
    /// The parts it merges, a range of `Remap::parts`.
    Merged(PartRange),
    /// The background: it was added where nothing was, or where the edit removed a leaf.
    Background,
}

/// A range of a remap's parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartRange {
    start: u32,
    end: u32,
}

/// One source of a merged tile (ADR-0014).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// An old leaf: 512 voxels.
    Leaf(LeafNumber),
    /// An old tile's leaf-sized region: 512 voxels of one value.
    Tile(TileNumber),
    /// This many leaf-sized regions that were the background, or whose leaves the edit
    /// removed: activated in the same commit as the merge.
    Background(u32),
}

/// From one topology's leaves and tiles to the next one's, made by a commit.
#[derive(Debug, Clone)]
pub struct Remap {
    pub(crate) from: u64,
    pub(crate) to: u64,
    leaves: Vec<LeafSource>,
    tiles: Vec<TileSource>,
    parts: Vec<Part>,
}

impl Remap {
    /// The remap from `from`'s leaves and tiles to `to`'s, the two unrelated, so that
    /// `Field::remap` moves a field of `from` onto `to` (ADR-0014): each new leaf voxel
    /// takes what `from` holds there, its leaf's value, its tile's or the background; each
    /// new tile takes the tile of `from` covering it whole, the background where `from`
    /// holds nothing in its region, or else the merge rule applied to what each leaf-sized
    /// region of it holds, its empty regions counted together. A new root tile over
    /// anything but one root tile of `from` or nothing is refused as
    /// `TreeError::MergeUnsupported`, as a merge into a root tile is; more parts than a
    /// `u32` numbers as `TooManyParts`.
    pub fn between(from: &Topology, to: &Topology) -> Result<Remap, TreeError> {
        let (removed, cleared) = (BTreeSet::new(), [BTreeSet::new(), BTreeSet::new()]);
        let old = Before {
            old: from,
            tree: &from.tree,
            removed: &removed,
            cleared: &cleared,
            edited: false,
        };
        sources(&old, to)
    }

    /// The parts in range `r`, a merged tile's (`TileSource::Merged`). The range is not
    /// checked against this remap: one from another remap gives whatever parts lie there,
    /// and none beyond this remap's parts.
    pub fn parts(&self, r: PartRange) -> &[Part] {
        self.parts.get(r.start as usize..r.end as usize).unwrap_or(&[])
    }

    /// Each new leaf's source, by new leaf number.
    pub fn leaf_sources(&self) -> &[LeafSource] {
        &self.leaves
    }

    /// Each new tile's source, by new tile number.
    pub fn tile_sources(&self) -> &[TileSource] {
        &self.tiles
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit_with(t: &Topology, f: impl FnOnce(&mut TopologyEditor<'_>)) -> (Topology, Remap) {
        let mut e = t.edit();
        f(&mut e);
        e.commit().unwrap()
    }

    /// The places of the upper node a topology holds are its tree's, the order pentola's
    /// `label` walks them in.
    #[test]
    fn a_topology_gives_its_upper_nodes_places() {
        let (t, _) = commit_with(&Topology::new(), |e| {
            e.activate([128, 0, 0]).unwrap();
        });
        let places = t.upper_places([0, 0, 0]);
        assert_eq!(places.len(), 32 * 32 * 32);
        assert_eq!(places[1], crate::tree::Place::Child);
        assert_eq!(places.iter().filter(|p| **p != crate::tree::Place::Empty).count(), 1);
    }

    #[test]
    fn what_an_edit_puts_where_it_removed_a_leaf_holds_the_background() {
        // The leaf at the regions' origin, where each new tile's source is looked for.
        let (t, _) = commit_with(&Topology::new(), |e| {
            e.activate([0, 0, 0]).unwrap();
            e.activate([8, 0, 0]).unwrap();
        });
        for level in [TileLevel::Lower, TileLevel::Upper, TileLevel::Root] {
            let (after, remap) = commit_with(&t, |e| {
                e.deactivate([0, 0, 0]).unwrap();
                if level != TileLevel::Lower {
                    e.deactivate([8, 0, 0]).unwrap();
                }
                e.add_tile(level, [0, 0, 0]).unwrap();
            });
            assert_eq!(after.tile(TileNumber(0)), Ok((level, [0; 3])));
            assert_eq!(remap.tile_sources(), [TileSource::Background], "{level:?}");
        }
        // A leaf removed and made again.
        let (_, remap) = commit_with(&t, |e| {
            e.deactivate([0, 0, 0]).unwrap();
            e.activate([0, 0, 0]).unwrap();
        });
        assert_eq!(remap.leaf_sources(), [LeafSource::Background, LeafSource::Leaf(LeafNumber(1))]);
    }

    #[test]
    fn leaf_voxels_follow_the_order_of_a_leafs_values() {
        let (t, _) = commit_with(&Topology::new(), |e| {
            e.activate([8, -16, 24]).unwrap();
        });
        let n = t.leaf_numbers().next().unwrap();
        let voxels: Vec<Coord> = t.leaf_voxels(n).unwrap().collect();
        assert_eq!(voxels.len(), 512);
        assert_eq!(voxels[0], [8, -16, 24]);
        assert_eq!(voxels[1], [9, -16, 24]);
        assert_eq!(voxels[8], [8, -15, 24]);
        assert_eq!(voxels[64], [8, -16, 25]);
        assert_eq!(voxels[511], [15, -9, 31]);
        for (i, v) in voxels.iter().enumerate() {
            assert_eq!(crate::field::local_index(*v), i);
            assert_eq!(t.locate(*v), Location::Leaf(n));
        }
        assert_eq!(t.leaf_voxels(LeafNumber(1)).err(), Some(TreeError::UnknownLeaf(1)));
    }

    #[test]
    fn leaves_are_numbered_in_morton_order() {
        let (t, _) = commit_with(&Topology::new(), |e| {
            for v in [[0, 0, 8], [0, 8, 0], [-8, 0, 0], [8, 0, 0], [0, 0, 0]] {
                e.activate(v).unwrap();
            }
        });
        let order: Vec<Coord> = t.leaf_numbers().map(|n| t.leaf_origin(n).unwrap()).collect();
        assert_eq!(order, vec![[-8, 0, 0], [0, 0, 0], [8, 0, 0], [0, 8, 0], [0, 0, 8]]);
        for n in t.leaf_numbers() {
            assert_eq!(t.locate(t.leaf_origin(n).unwrap()), Location::Leaf(n));
        }
    }

    #[test]
    fn tiles_are_numbered_in_morton_order_across_levels() {
        let (t, _) = commit_with(&Topology::new(), |e| {
            e.add_tile(TileLevel::Upper, [128, 0, 0]).unwrap();
            e.add_tile(TileLevel::Root, [-1, 0, 0]).unwrap();
            e.add_tile(TileLevel::Lower, [8, 0, 0]).unwrap();
        });
        let tiles: Vec<(TileLevel, Coord)> = t.tile_numbers().map(|n| t.tile(n).unwrap()).collect();
        assert_eq!(
            tiles,
            vec![
                (TileLevel::Root, [-4096, 0, 0]),
                (TileLevel::Lower, [8, 0, 0]),
                (TileLevel::Upper, [128, 0, 0]),
            ]
        );
        assert_eq!(t.locate([130, 5, 5]), Location::Tile(TileNumber(2), TileLevel::Upper));
    }

    #[test]
    fn a_commit_leaves_the_old_topology_as_it_was() {
        let (t1, _) = commit_with(&Topology::new(), |e| {
            e.activate([0, 0, 0]).unwrap();
        });
        let (t2, r) = commit_with(&t1, |e| {
            e.activate([-1, 0, 0]).unwrap();
            e.add_tile(TileLevel::Lower, [16, 0, 0]).unwrap();
        });
        assert_eq!(t1.leaf_count(), 1);
        assert_eq!(t1.locate([-1, 0, 0]), Location::Background);
        assert_eq!(t2.leaf_count(), 2);
        assert_ne!(t1.stamp(), t2.stamp());
        assert_eq!(r.leaf_sources(), &[LeafSource::Background, LeafSource::Leaf(LeafNumber(0))]);
        assert_eq!(r.tile_sources(), &[TileSource::Background]);
    }

    fn neighbour(t: &Topology, at: Coord, d: [i32; 3]) -> Location {
        let Location::Leaf(n) = t.locate(at) else { panic!("no leaf at {at:?}") };
        let o = crate::manifest::Offset::all().find(|o| o.delta() == d).unwrap();
        t.manifest().neighbour(n, o).unwrap()
    }

    #[test]
    fn neighbours_cross_root_boundaries_and_meet_tiles() {
        let (t, _) = commit_with(&Topology::new(), |e| {
            for v in [[4095, 0, 0], [4096, 0, 0], [-1, -1, -1], [0, 0, 0], [120, 0, 0]] {
                e.activate(v).unwrap();
            }
            e.add_tile(TileLevel::Upper, [128, 0, 0]).unwrap();
        });
        let leaf_at = |v| t.locate(v);
        assert_eq!(neighbour(&t, [4095, 0, 0], [1, 0, 0]), leaf_at([4096, 0, 0]));
        assert_eq!(neighbour(&t, [4096, 0, 0], [-1, 0, 0]), leaf_at([4095, 0, 0]));
        assert_eq!(neighbour(&t, [0, 0, 0], [-1, -1, -1]), leaf_at([-1, -1, -1]));
        assert_eq!(neighbour(&t, [-1, -1, -1], [1, 1, 1]), leaf_at([0, 0, 0]));
        assert_eq!(neighbour(&t, [0, 0, 0], [0, 1, 0]), Location::Background);
        assert!(matches!(
            neighbour(&t, [120, 0, 0], [1, 0, 0]),
            Location::Tile(_, TileLevel::Upper)
        ));
    }

    #[test]
    fn neighbours_beyond_the_coordinate_range_are_the_background() {
        let (t, _) = commit_with(&Topology::new(), |e| {
            e.activate([i32::MAX, i32::MIN, 0]).unwrap();
            e.activate([i32::MAX - 8, i32::MIN, 0]).unwrap();
        });
        let at = [i32::MAX, i32::MIN, 0];
        assert_eq!(neighbour(&t, at, [1, 0, 0]), Location::Background);
        assert_eq!(neighbour(&t, at, [0, -1, 0]), Location::Background);
        assert_eq!(neighbour(&t, at, [-1, 0, 0]), t.locate([i32::MAX - 8, i32::MIN, 0]));
    }

    #[test]
    fn a_commit_keeps_no_arena_entry_a_merge_left() {
        let (t1, _) = commit_with(&Topology::new(), |e| {
            for x in 0..32 {
                e.activate([x * 8, 0, 0]).unwrap();
            }
        });
        let (t2, _) = commit_with(&t1, |e| {
            for x in 0..16 {
                e.merge(TileLevel::Lower, [x * 8, 0, 0]).unwrap();
            }
        });
        assert_eq!(t1.tree.arena_lens(), [1, 2, 32]);
        assert_eq!(t2.tree.arena_lens(), [1, 2, 16]);
        assert_eq!((t2.leaf_count(), t2.tile_count()), (16, 16));
    }

    #[test]
    fn a_split_records_the_tile_each_new_part_came_from() {
        let (t1, _) = commit_with(&Topology::new(), |e| {
            e.add_tile(TileLevel::Upper, [0, 0, 0]).unwrap();
        });
        let (t2, r) = commit_with(&t1, |e| e.split_tile([9, 0, 0]).unwrap());
        assert_eq!(t2.leaf_count(), 1);
        assert_eq!(t2.tile_count(), 4095);
        assert_eq!(r.leaf_sources(), &[LeafSource::Split(TileNumber(0))]);
        assert!(r.tile_sources().iter().all(|s| *s == TileSource::Tile(TileNumber(0))));
    }

    /// An upper-level tile merged where the old lower node held leaves, but none at its
    /// origin, merges them; held here as well as by `remap_reference`, since these tests run
    /// first and a mutant taking the walk for every tile fails here before the slower ones
    /// time out (TESTING.md T11).
    #[test]
    fn a_merge_whose_origin_was_empty_merges_the_leaves() {
        let (t, _) = commit_with(&Topology::new(), |e| {
            for i in 1..4096 {
                e.activate([i % 16 * 8, i / 16 % 16 * 8, i / 256 * 8]).unwrap();
            }
        });
        let (_, remap) = commit_with(&t, |e| {
            e.activate([0, 0, 0]).unwrap();
            e.merge(TileLevel::Upper, [0, 0, 0]).unwrap();
        });
        assert!(
            matches!(remap.tile_sources(), [TileSource::Merged(_)]),
            "{:?}",
            remap.tile_sources()
        );
    }
}
