//! Editing a topology (ARCHITECTURE.md §4.2, ADR-0014): an editor over a copy of its tree,
//! committed as a new topology with the `Remap` saying where each of its leaves and tiles
//! came from.

use super::*;

impl Topology {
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
    use crate::topology::tests::commit_with;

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
