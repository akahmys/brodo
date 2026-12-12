//! Reading a frozen grid in place (ARCHITECTURE.md §4.6, ADR-0016). This module parses
//! untrusted bytes: it is listed in `UNTRUSTED_INPUT`, indexes nothing (CODING.md Rule 3),
//! checks the whole buffer before any read, and is fuzzed (TESTING.md T6).

use zerocopy::little_endian::U32;
use zerocopy::{FromBytes, IntoBytes};

use crate::error::FormatError;
use crate::field::local_index;
use crate::field::{Field, LEAF_VOXELS, Stored, ValueType};
use crate::frozen::{
    BLOCK, Header, LOWER_PLACES, LowerNode, MAGIC, ROOT_NODE, ROOT_TILE, RootEntry, UPPER_PLACES,
    UpperNode, VERSION, local, place,
};

use crate::topology::{Location, Topology, morton};
use crate::tree::{Coord, TileLevel};
use crate::tree::{LEAF_LOG2, LOWER_DIM_LOG2, LOWER_SPAN_LOG2, UPPER_DIM_LOG2, UPPER_SPAN_LOG2};

mod check;

/// What holds a voxel in a view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewLocation {
    /// A leaf, by number: the topology's leaf number.
    Leaf(u32),
    /// A tile, by its place among the view's tile values, with its level.
    Tile(u32, TileLevel),
    /// Nothing: the background.
    Background,
}

/// A frozen grid read in place: no copy, every link checked when it was made.
#[derive(Debug, Clone, Copy)]
pub struct GridView<'a, T> {
    roots: &'a [RootEntry],
    uppers: &'a [UpperNode],
    lowers: &'a [LowerNode],
    leaves: &'a [[T; LEAF_VOXELS]],
    /// The header's leaf count: the leaf buffers' length, or, in a view of nodes alone
    /// (`GridView::nodes`), the leaves its nodes link to.
    leaf_count: usize,
    tiles: &'a [T],
    background: T,
    version: u32,
}

const NAMES: [&str; 5] = ["root", "upper node", "lower node", "leaf value", "tile value"];

fn lost(what: &'static str) -> FormatError {
    FormatError::Inconsistent(what)
}

/// Bits set below `p` in a mask.
fn count_before(mask: &[U32], p: usize) -> u32 {
    let whole: u32 = mask.iter().take(p / 32).map(|w| w.get().count_ones()).sum();
    let part = mask.get(p / 32).map_or(0, |w| (w.get() & ((1_u32 << (p % 32)) - 1)).count_ones());
    whole + part
}

fn is_set(mask: &[U32], p: usize) -> bool {
    mask.get(p / 32).is_some_and(|w| (w.get() >> (p % 32)) & 1 == 1)
}

/// `first` plus the set bits below `p`: the number of the child or tile at `p`.
fn nth(first: U32, mask: &[U32], p: usize, what: &'static str) -> Result<u32, FormatError> {
    first.get().checked_add(count_before(mask, p)).ok_or(lost(what))
}

/// The places set in a mask, in ascending order: as many from each word as it has bits set,
/// so that the walk ends however a word is read.
fn set_places(mask: &[U32]) -> impl Iterator<Item = usize> + '_ {
    mask.iter().enumerate().flat_map(|(i, w)| {
        let mut bits = w.get();
        std::iter::repeat_with(move || {
            let b = bits.trailing_zeros();
            bits &= bits.wrapping_sub(1);
            i * 32 + b as usize
        })
        .take(w.get().count_ones() as usize)
    })
}

fn ones(mask: &[U32]) -> u32 {
    mask.iter().map(|w| w.get().count_ones()).sum()
}

impl<'a, T: Stored> GridView<'a, T> {
    /// The layout version of the bytes: 2 (docs/formats.md §2).
    pub fn version(&self) -> u32 {
        self.version
    }

    /// The bounds the view's leaves and tiles cover, by a walk of its nodes' set places
    /// alone, each node's children numbered from its first in place order.
    pub(crate) fn bounds(&self) -> Result<crate::meta::Bounds, FormatError> {
        let mut b = crate::meta::Bounds::Empty;
        for e in self.roots {
            let key = e.key.map(|k| k.get());
            if e.kind.get() == ROOT_TILE {
                b = b.with_cube(key, TileLevel::Root.edge() - 1);
                continue;
            }
            let u = self.uppers.get(e.index.get() as usize).ok_or(lost("root"))?;
            let at = |p| offset(key, unplace(p, 5), TileLevel::Upper.edge_log2());
            for p in set_places(&u.tiles) {
                b = b.with_cube(at(p), TileLevel::Upper.edge() - 1);
            }
            for (n, p) in (u.first_child.get() as usize..).zip(set_places(&u.children)) {
                let l = self.lowers.get(n).ok_or(lost("upper node"))?;
                let at = |q| offset(at(p), unplace(q, 4), TileLevel::Lower.edge_log2());
                for q in set_places(&l.tiles) {
                    b = b.with_cube(at(q), TileLevel::Lower.edge() - 1);
                }
                for q in set_places(&l.children) {
                    b = b.with_cube(at(q), (1 << LEAF_LOG2) - 1);
                }
            }
        }
        Ok(b)
    }

    /// The number of leaves.
    pub fn leaf_count(&self) -> usize {
        self.leaf_count
    }

    /// The number of tiles.
    pub fn tile_count(&self) -> usize {
        self.tiles.len()
    }

    /// The value outside the tree.
    pub fn background(&self) -> T {
        self.background
    }

    /// The root entry of the voxel's 4096-region, if any.
    fn root_entry(&self, v: Coord) -> Option<&'a RootEntry> {
        let key = TileLevel::Root.origin(v);
        let i = self.roots.binary_search_by(|e| e.key.map(|k| k.get()).cmp(&key)).ok()?;
        self.roots.get(i)
    }

    /// What holds the voxel.
    pub fn locate(&self, v: Coord) -> Result<ViewLocation, FormatError> {
        let Some(e) = self.root_entry(v) else { return Ok(ViewLocation::Background) };
        if e.kind.get() == ROOT_TILE {
            return Ok(ViewLocation::Tile(e.index.get(), TileLevel::Root));
        }
        let u = self.uppers.get(e.index.get() as usize).ok_or(lost("root"))?;
        let p = place(local(v, LOWER_SPAN_LOG2, UPPER_DIM_LOG2), UPPER_DIM_LOG2);
        if is_set(&u.tiles, p) {
            return Ok(ViewLocation::Tile(
                nth(u.first_tile, &u.tiles, p, "upper node")?,
                TileLevel::Upper,
            ));
        }
        if !is_set(&u.children, p) {
            return Ok(ViewLocation::Background);
        }
        let l = self.lowers.get(nth(u.first_child, &u.children, p, "upper node")? as usize);
        let l = l.ok_or(lost("upper node"))?;
        let p = place(local(v, LEAF_LOG2, LOWER_DIM_LOG2), LOWER_DIM_LOG2);
        Ok(if is_set(&l.children, p) {
            ViewLocation::Leaf(nth(l.first_child, &l.children, p, "lower node")?)
        } else if is_set(&l.tiles, p) {
            ViewLocation::Tile(nth(l.first_tile, &l.tiles, p, "lower node")?, TileLevel::Lower)
        } else {
            ViewLocation::Background
        })
    }

    /// Whether a node holds the voxel's region of `level`: an upper node its region of a
    /// root tile, a lower node its region of an upper node's tile, a leaf its region of a
    /// lower node's tile.
    pub(crate) fn holds_node(&self, level: TileLevel, v: Coord) -> Result<bool, FormatError> {
        let Some(e) = self.root_entry(v) else { return Ok(false) };
        Ok(match level {
            TileLevel::Root => e.kind.get() != ROOT_TILE,
            TileLevel::Upper if e.kind.get() == ROOT_TILE => false,
            TileLevel::Upper => {
                let u = self.uppers.get(e.index.get() as usize).ok_or(lost("root"))?;
                is_set(
                    &u.children,
                    place(local(v, LOWER_SPAN_LOG2, UPPER_DIM_LOG2), UPPER_DIM_LOG2),
                )
            }
            TileLevel::Lower => matches!(self.locate(v)?, ViewLocation::Leaf(_)),
        })
    }

    /// The value at the voxel: its leaf's, its tile's, or the background.
    pub fn get(&self, v: Coord) -> Result<T, FormatError> {
        match self.locate(v)? {
            ViewLocation::Leaf(n) => {
                self.leaf(n)?.get(local_index(v)).copied().ok_or(lost("leaf value"))
            }
            ViewLocation::Tile(t, _) => {
                self.tiles.get(t as usize).copied().ok_or(lost("tile value"))
            }
            ViewLocation::Background => Ok(self.background),
        }
    }

    /// A leaf's 512 values, x fastest.
    pub fn leaf(&self, n: u32) -> Result<&'a [T; LEAF_VOXELS], FormatError> {
        self.leaves.get(n as usize).ok_or(lost("leaf value"))
    }

    /// A tile's value, by its place among the view's tile values (`ViewLocation::Tile`).
    pub(crate) fn tile_value(&self, i: u32) -> Result<T, FormatError> {
        self.tiles.get(i as usize).copied().ok_or(lost("tile value"))
    }

    /// The view's tree and values as an owned topology and field, the topology numbering
    /// its leaves and tiles in its own order (ADR-0042), the nodes walked once.
    pub fn thaw(&self) -> Result<(Topology, Field<T>), FormatError> {
        let r = self.regions()?;
        let empty = Topology::new();
        let mut e = empty.edit();
        for o in r.leaves() {
            e.activate(*o).map_err(|_| lost("leaf value"))?;
        }
        for (level, o, _) in r.tiles() {
            e.add_tile(*level, *o).map_err(|_| lost("tile value"))?;
        }
        let t = e.commit().map_err(|_| lost("root"))?.0;
        let f = self.fill(&t, &r)?;
        Ok((t, f))
    }

    /// The view's values as a field on `t`, which must hold the view's leaves and tiles,
    /// as a topology thawed from a view of the same tree does; another is refused as
    /// `OtherTopology` (ADR-0042).
    pub fn thaw_on(&self, t: &Topology) -> Result<Field<T>, FormatError> {
        let r = self.regions()?;
        if t.leaf_count() != r.leaves().len() || t.tile_count() != r.tiles().len() {
            return Err(FormatError::OtherTopology);
        }
        self.fill(t, &r)
    }

    /// A field on `t` holding the view's values, each leaf and tile found in `t` at its
    /// origin; one not there is refused as `OtherTopology`. With as many leaves and tiles
    /// in `t` as in the view, each found at another origin, `t` holds them all.
    fn fill(&self, t: &Topology, r: &ViewRegions<T>) -> Result<Field<T>, FormatError> {
        let mut f = Field::new(t, self.background);
        for (n, o) in (0_u32..).zip(r.leaves()) {
            let Location::Leaf(m) = t.locate(*o) else { return Err(FormatError::OtherTopology) };
            *f.leaf_mut(t, m).map_err(|_| lost("leaf value"))? = *self.leaf(n)?;
        }
        for (level, o, value) in r.tiles() {
            let Location::Tile(m, _) = t.locate(*o) else {
                return Err(FormatError::OtherTopology);
            };
            if t.tile(m).map_err(|_| lost("tile value"))? != (*level, *o) {
                return Err(FormatError::OtherTopology);
            }
            f.set_tile(t, m, *value).map_err(|_| lost("tile value"))?;
        }
        Ok(f)
    }

    /// Whether `other` holds the same tree: its root table and nodes are the same bytes,
    /// which do not depend on the value type (ADR-0032), and it holds as many leaves and
    /// tiles, so that neither holds values its nodes do not reach (ADR-0038). Two views of
    /// one tree thaw into one topology.
    pub fn same_topology<U: Stored>(&self, other: &GridView<'_, U>) -> bool {
        self.leaf_count == other.leaf_count
            && self.tiles.len() == other.tiles.len()
            && self.roots.as_bytes() == other.roots.as_bytes()
            && self.uppers.as_bytes() == other.uppers.as_bytes()
            && self.lowers.as_bytes() == other.lowers.as_bytes()
    }

    /// Where the view's leaves and tiles lie, without thawing it: each leaf's origin by
    /// leaf number, and each tile's level, origin and value by its place among the tile
    /// values, as `ViewLocation` numbers them. They are what `thaw` gives: the thawed
    /// topology holds the same leaves and tiles, and its field the same values. The nodes
    /// are walked once and no leaf value is copied (ADR-0042).
    pub fn regions(&self) -> Result<ViewRegions<T>, FormatError> {
        // The writer's rules, checked when the view was made, reach each leaf and tile from
        // one place (docs/formats.md §2.5, rule 11), so that the walk costs what the buffer
        // holds and fills each slot once.
        let mut leaves = vec![None; self.leaf_count];
        let mut tiles = vec![None; self.tiles.len()];
        let mut put = |level, at, i: u32| -> Result<(), FormatError> {
            let value = self.tile_value(i)?;
            *tiles.get_mut(i as usize).ok_or(lost("tile value"))? = Some((level, at, value));
            Ok(())
        };
        for e in self.roots {
            let key = e.key.map(|k| k.get());
            if e.kind.get() == ROOT_TILE {
                put(TileLevel::Root, key, e.index.get())?;
                continue;
            }
            let u = self.uppers.get(e.index.get() as usize).ok_or(lost("root"))?;
            // The places are walked in order, so each child's and tile's number is its
            // node's first plus those met so far, not counted again from the masks.
            let (mut tile, mut child) = (Next::from(u.first_tile), Next::from(u.first_child));
            for p in 0..UPPER_PLACES {
                let at = offset(key, unplace(p, 5), TileLevel::Upper.edge_log2());
                if is_set(&u.tiles, p) {
                    put(TileLevel::Upper, at, tile.take("upper node")?)?;
                }
                if !is_set(&u.children, p) {
                    continue;
                }
                let n = child.take("upper node")?;
                let l = self.lowers.get(n as usize).ok_or(lost("upper node"))?;
                let (mut tile, mut leaf) = (Next::from(l.first_tile), Next::from(l.first_child));
                for q in 0..LOWER_PLACES {
                    let leaf_at = offset(at, unplace(q, 4), TileLevel::Lower.edge_log2());
                    if is_set(&l.tiles, q) {
                        put(TileLevel::Lower, leaf_at, tile.take("lower node")?)?;
                    }
                    if is_set(&l.children, q) {
                        let i = leaf.take("lower node")?;
                        let slot = leaves.get_mut(i as usize).ok_or(lost("lower node"))?;
                        *slot = Some(leaf_at);
                    }
                }
            }
        }
        let leaves = leaves.into_iter().collect::<Option<Vec<_>>>().ok_or(lost("leaf value"))?;
        let tiles = tiles.into_iter().collect::<Option<Vec<_>>>().ok_or(lost("tile value"))?;
        Ok(ViewRegions { leaves, tiles })
    }
}

#[cfg(feature = "archive")]
impl<T: Stored> GridView<'_, T> {
    /// The number and origin of every leaf whose voxels meet the box from `min` to `max`,
    /// inclusive, in leaf number order, found by walking only the nodes that meet it, each
    /// reached from one place (docs/formats.md §2.5, rule 11), so that the walk costs what
    /// the nodes it walks hold.
    pub(crate) fn leaves_meeting(
        &self,
        min: Coord,
        max: Coord,
    ) -> Result<Vec<(u32, Coord)>, FormatError> {
        let meets = |o: Coord, level: TileLevel| {
            let far = i64::from(level.edge()) - 1;
            (0..3).all(|k| {
                let (o, lo, hi) = (o.get(k), min.get(k), max.get(k));
                o.zip(lo).zip(hi).is_some_and(|((o, lo), hi)| {
                    i64::from(*o) <= i64::from(*hi) && i64::from(*o) + far >= i64::from(*lo)
                })
            })
        };
        let mut out = Vec::new();
        for e in self.roots {
            let key = e.key.map(|k| k.get());
            if e.kind.get() == ROOT_TILE || !meets(key, TileLevel::Root) {
                continue;
            }
            let u = self.uppers.get(e.index.get() as usize).ok_or(lost("root"))?;
            let mut child = Next::from(u.first_child);
            for p in 0..UPPER_PLACES {
                if !is_set(&u.children, p) {
                    continue;
                }
                let n = child.take("upper node")?;
                let at = offset(key, unplace(p, 5), TileLevel::Upper.edge_log2());
                if !meets(at, TileLevel::Upper) {
                    continue;
                }
                let l = self.lowers.get(n as usize).ok_or(lost("upper node"))?;
                let mut leaf = Next::from(l.first_child);
                for q in 0..LOWER_PLACES {
                    if is_set(&l.children, q) {
                        let i = leaf.take("lower node")?;
                        let o = offset(at, unplace(q, 4), TileLevel::Lower.edge_log2());
                        if meets(o, TileLevel::Lower) {
                            out.push((i, o));
                        }
                    }
                }
            }
        }
        out.sort_unstable();
        Ok(out)
    }
}

/// The number of a node's next child or tile in a walk of its places in order: its first
/// plus those met so far.
struct Next(u32);

impl From<U32> for Next {
    fn from(first: U32) -> Self {
        Next(first.get())
    }
}

impl Next {
    fn take(&mut self, what: &'static str) -> Result<u32, FormatError> {
        let n = self.0;
        self.0 = n.checked_add(1).ok_or(lost(what))?;
        Ok(n)
    }
}

/// Where a view's leaves and tiles lie, and its tiles' values ([`GridView::regions`]).
#[derive(Debug, Clone)]
pub struct ViewRegions<T> {
    leaves: Vec<Coord>,
    tiles: Vec<(TileLevel, Coord, T)>,
}

impl<T> ViewRegions<T> {
    /// Each leaf's origin, at its leaf number: the leaf whose values
    /// [`GridView::leaf`] gives by that number.
    pub fn leaves(&self) -> &[Coord] {
        &self.leaves
    }

    /// Each tile's level, origin and value, at its place among the view's tile values, the
    /// number [`ViewLocation::Tile`] gives.
    pub fn tiles(&self) -> &[(TileLevel, Coord, T)] {
        &self.tiles
    }
}

/// The local coordinates of Morton place `p` in a node of `2^bits` places a side: the
/// inverse of `place`.
fn unplace(p: usize, bits: u32) -> [u32; 3] {
    let mut out = [0_u32; 3];
    for b in 0..bits {
        for (axis, c) in out.iter_mut().enumerate() {
            *c |= u32::from((p >> (3 * b as usize + axis)) & 1 == 1) << b;
        }
    }
    out
}

/// The origin of the child at local coordinates `l` of a node at `origin`, each child
/// `2^child_log2` voxels a side.
fn offset(origin: Coord, l: [u32; 3], child_log2: u32) -> Coord {
    let mut out = origin;
    for (o, c) in out.iter_mut().zip(l) {
        *o = o.wrapping_add(c.cast_signed() << child_log2);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::Field;
    use crate::frozen::freeze;
    use crate::topology::Topology;

    /// Leaves and tiles of every level, in several root regions, some at negative
    /// coordinates.
    pub(super) fn mixed() -> Topology {
        let empty = Topology::new();
        let mut e = empty.edit();
        for v in [[0, 0, 0], [8, 0, 0], [-9, 130, 7], [5000, -4097, 64], [127, 127, 127]] {
            e.activate(v).unwrap();
        }
        e.add_tile(TileLevel::Lower, [16, 0, 0]).unwrap();
        e.add_tile(TileLevel::Upper, [128, 0, 0]).unwrap();
        e.add_tile(TileLevel::Root, [0, 8192, 0]).unwrap();
        e.add_tile(TileLevel::Root, [-8192, 0, 0]).unwrap();
        e.commit().unwrap().0
    }

    #[test]
    fn walking_a_view_finds_the_topologys_leaves_and_tiles() {
        let t = mixed();
        let frozen = freeze(&t, &Field::new(&t, 0_u8)).unwrap();
        let view = frozen.view::<u8>().unwrap();
        let r = view.regions().unwrap();
        let leaves: Vec<Coord> = t.leaf_numbers().map(|n| t.leaf_origin(n).unwrap()).collect();
        assert_eq!(r.leaves(), leaves);
        let mut tiles: Vec<(TileLevel, Coord)> =
            r.tiles().iter().map(|(l, o, _)| (*l, *o)).collect();
        let mut want: Vec<(TileLevel, Coord)> =
            t.tile_numbers().map(|n| t.tile(n).unwrap()).collect();
        tiles.sort_by_key(|(_, o)| *o);
        want.sort_by_key(|(_, o)| *o);
        assert_eq!(tiles, want);
        for ((level, o, _), i) in r.tiles().iter().zip(0_u32..) {
            assert_eq!(view.locate(*o).unwrap(), ViewLocation::Tile(i, *level), "at {o:?}");
        }
    }

    #[test]
    fn views_of_one_topology_share_it_whatever_their_type() {
        let t = mixed();
        let a = freeze(&t, &Field::new(&t, 0_u8)).unwrap();
        let b = freeze(&t, &Field::new(&t, [1.0_f32; 3])).unwrap();
        let mut e = t.edit();
        e.activate([300, 0, 0]).unwrap();
        let other = e.commit().unwrap().0;
        let c = freeze(&other, &Field::new(&other, 0_u8)).unwrap();
        let (a, b, c) =
            (a.view::<u8>().unwrap(), b.view::<[f32; 3]>().unwrap(), c.view::<u8>().unwrap());
        assert!(a.same_topology(&b));
        assert!(!a.same_topology(&c));
    }
}
