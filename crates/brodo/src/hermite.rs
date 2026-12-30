//! Hermite data on a grid's voxel corners, a format any producer writes (ARCHITECTURE.md
//! §4.9, ADR-0032): a sign at each lattice point and, on each edge whose ends differ, where
//! the surface crosses it, its normal there and its group (Ju et al. 2002).
//!
//! Point v lies at the corner of voxel v, the image of v under the grid's transform. It owns
//! its +x, +y and +z edges. A set is a sign field on a topology, 1 inside and 0 outside,
//! and the crossings, held only on the edges that hold one (ADR-0051). An edge has a
//! crossing exactly when the stored signs of its ends differ, those of tiles and the
//! background included; its owner is then a leaf point. Its fraction is the crossing's place
//! from the edge's lower end, in [0, 1]; its normal a unit vector whose component along the
//! edge, where not zero, points from the inside end to the outside end; its group an id the
//! set's table names. The signs' background is 0.
//!
//! In a cache file, `GridMeta::extra` tells a set's entries apart and holds the group table,
//! as `docs/formats.md` §4 states, which this code follows: the sign grid and an entry of
//! bytes holding the crossings. A set of an earlier version, its keys beginning `hermite.`,
//! is refused, not read (ADR-0053).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use crate::cache::{CacheEntry, CacheFile};
use crate::error::{FormatError, HermiteError, Rule};
use crate::field::local_index;
use crate::field::{Field, LEAF_VOXELS};
use crate::meta::GridMeta;
use crate::topology::{LeafNumber, Location, Topology};
use crate::tree::{Axis, Coord, TileLevel};
use crate::view::{GridView, ViewLocation};

mod check;
mod levels;
mod view;

use check::{SignTile, Source, check};
pub use levels::{HermiteLevels, HermiteLevelsView};
pub use view::HermiteView;

/// The format's version, in each entry's `brodo.hermite.version`.
pub const VERSION: &str = "3";
/// The field of a set's entry of bytes holding its crossings.
pub const CROSSINGS: &str = "crossings";
/// How far a normal's length may be from 1 (ADR-0032): each component of a unit `f64`
/// vector rounded to `f32` moves by at most 2⁻²⁴ of itself, so its length by at most 2⁻²⁴,
/// about 6 × 10⁻⁸, and the length worked in `f64` adds a rounding of 10⁻¹⁶; 10⁻⁶ holds
/// that sixteen times over, so that a producer rounding once more, as a normal averaged
/// then rounded does, is still read.
pub const NORMAL_TOLERANCE: f64 = 1e-6;
/// Bytes a leaf's masks take in a set's entry of bytes: 8 `u64` words an axis.
const MASK_BYTES: usize = 3 * 8 * 8;
/// Bytes a crossing takes there: a fraction, three normal components and a group.
const CROSSING_BYTES: usize = 20;

const KEY_VERSION: &str = "brodo.hermite.version";
const KEY_SET: &str = "brodo.hermite.set";
const KEY_FIELD: &str = "brodo.hermite.field";
const KEY_GROUP: &str = "brodo.hermite.group.";
/// The keys a Hermite set's entries hold, written by `Hermite::entries` alone.
const PREFIX: &str = "brodo.hermite.";
/// The keys of a set of version 1 or 2, which named the set and its version.
const OLD_SET: &str = "hermite.set";
const OLD_VERSION: &str = "hermite.version";

/// A crossing: where the surface crosses an edge, its normal there and its group. Made by
/// [`Crossing::new`], so that a field added later breaks no caller (ADR-0035's amendment of
/// 2026-12-16).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Crossing {
    /// The crossing's place from the edge's lower end, in [0, 1].
    pub fraction: f32,
    /// The surface's unit normal there.
    pub normal: [f32; 3],
    /// Its group.
    pub group: u32,
}

/// A set's crossings, held only on the edges that hold one: per leaf and axis a mask of the
/// points whose edge holds one, and the crossings in leaf, axis and place order
/// (docs/formats.md §4.1). A place is a point's index in its leaf, x + 8y + 64z.
#[derive(Debug, Clone, PartialEq)]
pub struct Crossings {
    stamp: u64,
    masks: Vec<[[u64; 8]; 3]>,
    /// Where each leaf's crossings start, and after the last leaf where they end.
    starts: Vec<u32>,
    items: Vec<Crossing>,
}

/// Builds a set's crossings leaf by leaf, in leaf number order (`Crossings::builder`).
#[derive(Debug, Clone)]
pub struct CrossingsBuilder {
    leaves: usize,
    built: Crossings,
}

impl Crossing {
    /// A crossing at `fraction` of its edge from the lower end, with the surface's unit
    /// normal `normal` there and its group `group`. Nothing is checked here: a set's
    /// crossings are checked when the set is made (docs/formats.md §4.1).
    pub const fn new(fraction: f32, normal: [f32; 3], group: u32) -> Crossing {
        Crossing { fraction, normal, group }
    }
}

/// The bits set in `masks` before place `place` of `axis`, and whether its own is set.
fn rank(masks: &[[u64; 8]; 3], axis: usize, place: usize) -> Option<(u32, bool)> {
    let own = masks.get(axis)?;
    let word = *own.get(place / 64)?;
    let ones = |w: &[u64]| w.iter().map(|x| x.count_ones()).sum::<u32>();
    let before = masks.iter().take(axis).map(|m| ones(m)).sum::<u32>()
        + ones(own.get(..place / 64)?)
        + (word & ((1_u64 << (place % 64)) - 1)).count_ones();
    Some((before, word >> (place % 64) & 1 == 1))
}

impl Crossings {
    /// A builder of the crossings of a set on `t`.
    pub fn builder(t: &Topology) -> CrossingsBuilder {
        CrossingsBuilder {
            leaves: t.leaf_count(),
            built: Crossings {
                stamp: t.stamp(),
                masks: Vec::with_capacity(t.leaf_count()),
                starts: vec![0],
                items: Vec::new(),
            },
        }
    }

    /// The crossing on the edge along `axis`, 0 to 2 for x to z, of leaf `leaf`'s point at
    /// `place`, if the edge holds one.
    pub fn get(&self, leaf: LeafNumber, axis: Axis, place: usize) -> Option<Crossing> {
        let n = usize::try_from(leaf.get()).ok()?;
        let (before, set) = rank(self.masks.get(n)?, axis.index(), place)?;
        let at = self.starts.get(n)?.checked_add(before)?;
        set.then(|| self.items.get(usize::try_from(at).ok()?).copied()).flatten()
    }

    /// The number of crossings.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether no edge holds a crossing.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn belongs_to(&self, t: &Topology) -> bool {
        self.stamp == t.stamp() && self.masks.len() == t.leaf_count()
    }

    /// The bytes of a set's entry of crossings (docs/formats.md §4.1).
    fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.masks.len() * MASK_BYTES + self.items.len() * 20);
        for w in self.masks.iter().flatten().flatten() {
            out.extend_from_slice(&w.to_le_bytes());
        }
        for c in &self.items {
            out.extend_from_slice(&c.fraction.to_le_bytes());
            for x in c.normal {
                out.extend_from_slice(&x.to_le_bytes());
            }
            out.extend_from_slice(&c.group.to_le_bytes());
        }
        out
    }
}

impl CrossingsBuilder {
    /// Leaf `n`'s crossings, on each axis x, y and z as pairs of a place below 512 and a
    /// crossing, places strictly ascending. Leaves are given in number order, each once;
    /// another order, a place out of range or out of order is refused.
    pub fn leaf(
        &mut self,
        n: LeafNumber,
        axes: [&[(usize, Crossing)]; 3],
    ) -> Result<(), HermiteError> {
        let b = &mut self.built;
        if usize::try_from(n.get()).ok() != Some(b.masks.len()) || b.masks.len() >= self.leaves {
            return Err(HermiteError::Build("a leaf out of number order"));
        }
        // Every place checked before any crossing is kept, so that a leaf refused leaves
        // the builder as it was.
        let mut masks = [[0_u64; 8]; 3];
        for (mask, crossings) in masks.iter_mut().zip(axes) {
            let mut last = None;
            for (place, _) in crossings {
                let word = mask.get_mut(place / 64).ok_or(HermiteError::Build("a place"))?;
                if last.is_some_and(|l| l >= *place) {
                    return Err(HermiteError::Build("places out of order"));
                }
                last = Some(*place);
                *word |= 1 << (place % 64);
            }
        }
        let held = axes.iter().map(|a| a.len()).sum::<usize>();
        let end = b.items.len().checked_add(held).and_then(|n| u32::try_from(n).ok());
        let end = end.ok_or(HermiteError::Build("a count"))?;
        b.items.extend(axes.iter().flat_map(|a| a.iter().map(|(_, c)| *c)));
        b.masks.push(masks);
        b.starts.push(end);
        Ok(())
    }

    /// The crossings, once every leaf is given.
    pub fn build(self) -> Result<Crossings, HermiteError> {
        if self.built.masks.len() != self.leaves {
            return Err(HermiteError::Build("a leaf left out"));
        }
        Ok(self.built)
    }
}

/// A set of Hermite data on one topology, checked whole when made.
#[derive(Debug, Clone)]
pub struct Hermite {
    topology: Topology,
    signs: Field<u8>,
    crossings: Crossings,
    group_names: Vec<String>,
}

/// A set in memory, or one level's part of one.
#[derive(Clone, Copy)]
struct Owned<'a> {
    topology: &'a Topology,
    signs: &'a Field<u8>,
    crossings: &'a Crossings,
}

impl<'a> Owned<'a> {
    /// The parts, refused unless both are on `topology`.
    fn new(
        topology: &'a Topology,
        signs: &'a Field<u8>,
        crossings: &'a Crossings,
    ) -> Result<Owned<'a>, HermiteError> {
        if signs.belongs_to(topology).is_err() {
            return Err(HermiteError::OtherTopology("sign"));
        }
        if !crossings.belongs_to(topology) {
            return Err(HermiteError::OtherTopology(CROSSINGS));
        }
        Ok(Owned { topology, signs, crossings })
    }
}

impl Source for Owned<'_> {
    fn leaves(&self) -> Result<Cow<'_, [Coord]>, HermiteError> {
        let t = self.topology;
        Ok(Cow::Owned(t.leaf_numbers().map(|n| t.leaf_origin(n)).collect::<Result<_, _>>()?))
    }

    fn tiles(&self) -> Result<Cow<'_, [SignTile]>, HermiteError> {
        let t = self.topology;
        let mut out = Vec::with_capacity(t.tile_count());
        for n in t.tile_numbers() {
            let (level, origin) = t.tile(n)?;
            out.push((level, origin, self.signs.tile_value_at(n.get())?));
        }
        Ok(Cow::Owned(out))
    }

    fn leaf_at(&self, v: Coord) -> Result<Option<u32>, HermiteError> {
        Ok(match self.topology.locate(v) {
            Location::Leaf(n) => Some(n.get()),
            Location::Tile(..) | Location::Background => None,
        })
    }

    fn holds_node(&self, level: TileLevel, v: Coord) -> Result<bool, HermiteError> {
        let t = self.topology;
        Ok(match level {
            TileLevel::Root => t.has_upper_node(v),
            TileLevel::Upper => t.has_lower_node(v),
            TileLevel::Lower => matches!(t.locate(v), Location::Leaf(_)),
        })
    }

    fn sign_at(&self, v: Coord) -> Result<u8, HermiteError> {
        Ok(self.signs.value_at(self.topology, v)?)
    }

    fn sign_leaf(&self, n: u32) -> Result<&[u8; LEAF_VOXELS], HermiteError> {
        Ok(self.signs.leaf(self.topology, crate::topology::LeafNumber(n))?)
    }

    fn crossing(
        &self,
        axis: usize,
        n: u32,
        place: usize,
    ) -> Result<Option<Crossing>, HermiteError> {
        let axis = Axis::ALL.get(axis).copied().ok_or(HermiteError::Missing("an axis"))?;
        Ok(self.crossings.get(LeafNumber(n), axis, place))
    }

    fn sign_background(&self) -> u8 {
        self.signs.background()
    }
}

/// `[""]` names group 0 alone, as an empty table does; it is kept empty, as a file reads it
/// back.
fn plain_names(names: Vec<String>) -> Vec<String> {
    if names == [""] { Vec::new() } else { names }
}

impl Hermite {
    /// A set of `signs` and `crossings`, both on `topology`, with the group table
    /// `group_names`, indexed by id; refused unless it keeps to the format. A refused set's
    /// parts are dropped, not handed back: a caller who would mend them clones them first.
    pub fn new(
        topology: Topology,
        signs: Field<u8>,
        crossings: Crossings,
        group_names: Vec<String>,
    ) -> Result<Hermite, HermiteError> {
        let group_names = plain_names(group_names);
        check(&Owned::new(&topology, &signs, &crossings)?, &group_names)?;
        Ok(Hermite { topology, signs, crossings, group_names })
    }

    /// The topology the signs are on.
    pub fn topology(&self) -> &Topology {
        &self.topology
    }

    /// The signs, 1 inside, 0 outside.
    pub fn signs(&self) -> &Field<u8> {
        &self.signs
    }

    /// The crossings.
    pub fn crossings(&self) -> &Crossings {
        &self.crossings
    }

    /// Each group's name, by id; empty, every group is 0.
    pub fn group_names(&self) -> &[String] {
        &self.group_names
    }

    /// `meta` with the keys of the set named `set` for field `field`; refused if `meta`
    /// holds a key beginning `brodo.`, the SDF convention's among them.
    fn keyed(meta: &GridMeta, set: &str, field: &str) -> Result<GridMeta, HermiteError> {
        if meta.extra.contains_key(crate::meta::SDF_KEY) {
            return Err(HermiteError::ClaimsSdf);
        }
        if let Some(key) = meta.extra.keys().find(|k| crate::cache::reserved(k)) {
            return Err(HermiteError::ReservedKey(key.clone()));
        }
        let mut m = meta.clone();
        m.extra.insert(KEY_VERSION.to_owned(), VERSION.to_owned());
        m.extra.insert(KEY_SET.to_owned(), set.to_owned());
        m.extra.insert(KEY_FIELD.to_owned(), field.to_owned());
        Ok(m)
    }

    /// The sign grid's entry, with the group table.
    fn sign_entry(&self, set: &str, meta: &GridMeta) -> Result<CacheEntry, HermiteError> {
        let mut sign_meta = Self::keyed(meta, set, "sign")?;
        for (id, name) in self.group_names.iter().enumerate().skip(1) {
            sign_meta.extra.insert(format!("{KEY_GROUP}{id}"), name.clone());
        }
        Ok(CacheEntry::with_reserved_keys(&sign_meta, &self.topology, &self.signs)?)
    }

    /// The cache entries of the set named `set`: its sign grid, with `meta`, and its entry
    /// of bytes holding the crossings, named as `meta` is (docs/formats.md §4), for a cache
    /// file of version 2 or 3. `meta` may hold no key beginning `brodo.`, and so does not state
    /// the SDF convention (`SDF_KEY`).
    pub fn entries(&self, set: &str, meta: &GridMeta) -> Result<Vec<CacheEntry>, HermiteError> {
        let sign = self.sign_entry(set, meta)?;
        let mut extra = BTreeMap::new();
        extra.insert(KEY_VERSION.to_owned(), VERSION.to_owned());
        extra.insert(KEY_SET.to_owned(), set.to_owned());
        extra.insert(KEY_FIELD.to_owned(), CROSSINGS.to_owned());
        let bytes =
            CacheEntry::bytes_with_reserved_keys(&meta.name, extra, self.crossings.to_bytes());
        Ok(vec![sign, bytes])
    }
}

impl From<FormatError> for HermiteError {
    fn from(e: FormatError) -> Self {
        HermiteError::Format(e)
    }
}
