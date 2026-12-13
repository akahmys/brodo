//! Reading OpenVDB files (ARCHITECTURE.md §4.7, ADR-0047): the float, double and vector
//! grids of a `.vdb` file at file version 224 or 225, as brodo and OpenVDB 12 to 14 write them. This
//! module parses untrusted bytes: it is listed in `UNTRUSTED_INPUT`, indexes nothing
//! (CODING.md Rule 3), and is fuzzed (TESTING.md T6).
//!
//! The bytes are in `docs/formats.md` §9, which this code follows, §9.7 and §9.8 for what a
//! reader takes beyond what brodo writes. What it makes is counted against its limit before
//! it is made, each leaf, tile and node at what it holds at most (ARCHITECTURE.md §4.7).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::Limits;
use crate::cache::read::read_within;
use crate::error::VdbError;
use crate::field::local_index;
use crate::field::{AnyField, Field};
use crate::meta::{GridMeta, SDF_KEY, SDF_VERSION};
use crate::topology::{self, Location, Topology};
use crate::tree::{Coord, TileLevel};
use crate::tree::{LEAF_LOG2, LOWER_DIM_LOG2, LOWER_SPAN_LOG2, UPPER_DIM_LOG2, UPPER_SPAN_LOG2};
use crate::vdb::{ACTIVE_MASK, MAGIC, VdbValue};

mod compression;
mod cursor;
mod meta;
mod nodes;

use cursor::{Cursor, bit, utf8};
use meta::{metadata, transform, voxel_size};
use nodes::{LeafMask, topology, values};

/// The file versions read (ADR-0047).
const VERSIONS: [u32; 2] = [224, 225];
/// Compression flags besides active-mask (docs/formats.md §9.7).
const ZIP: u32 = 1;
const BLOSC: u32 = 4;
/// The places of an upper node and a lower node, as log₂ of a side, and of the edge of
/// their children: brodo's tree's, which OpenVDB's `5_4_3` trees share (docs/formats.md §9).
const UPPER_LOG: u32 = UPPER_DIM_LOG2;
const LOWER_LOG: u32 = LOWER_DIM_LOG2;
const UPPER_CHILD: u32 = LOWER_SPAN_LOG2;
const LOWER_CHILD: u32 = LEAF_LOG2;
/// The edge of the root's tiles and upper nodes.
const ROOT_EDGE: i32 = 1 << UPPER_SPAN_LOG2;
/// What a tile kept, a lower node and an upper node are counted to make (ARCHITECTURE.md
/// §4.7): a node's two masks twice, in the editor's tree and the one it commits, and room
/// for the rest; a tile at the most measured, about 160 bytes, rounded up (2026-11-03).
const TILE: u64 = 256;
const LOWER_NODE: u64 = 2 * 1024 + 512;
const UPPER_NODE: u64 = 2 * 8192 + 2048;
/// OpenVDB's metadata entry naming a grid's class, and the class of a level set.
const CLASS: &str = "class";
const LEVEL_SET: &str = "level set";
/// How far apart, relative to the least, a level set's three voxel sizes may lie to be
/// equal (ARCHITECTURE.md §4.7): 3.6 times the most measured under a rotated map, 4.38 ε
/// (`spikes/vdbclass/`, 2026-11-06).
const SPREAD: f64 = 16.0 * f64::EPSILON;

/// One grid read from an OpenVDB file (docs/formats.md §9.7).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct VdbGrid {
    /// Its name, transform and voxel size, the unit the reader was given, and its string
    /// metadata as free pairs.
    pub meta: GridMeta,
    /// Its leaves, and its tiles active or not holding the background.
    pub topology: Topology,
    /// Its values on the topology, every leaf voxel's whether active or not: `F32` for a
    /// grid of `Tree_float_5_4_3`, `F64` for one of `Tree_double_5_4_3`, `F32x3` for one of
    /// `Tree_vec3s_5_4_3` and `F64x3` for one of `Tree_vec3d_5_4_3`, the only types read.
    pub field: AnyField,
}

/// The grids of an OpenVDB file, in its order, and the names of those skipped.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct VdbFile {
    /// The float, double and vector grids read.
    pub grids: Vec<VdbGrid>,
    /// The names of the grids skipped: of another type, saved as half floats, or instanced.
    pub skipped: Vec<String>,
}

/// How an OpenVDB file is read (ADR-0035): the unit its grids are given, which OpenVDB does
/// not state, the name of the grids read, every grid when none, and the limits.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Options {
    /// Every grid's unit.
    pub unit: String,
    /// The name of the grids read, each in the file's order; none reads every grid. Another
    /// grid is skipped by the offsets its descriptor states, neither read nor listed in
    /// `skipped`, and so not checked, as docs/formats.md §9.7 states; a name no grid has
    /// reads no grid.
    pub name: Option<String>,
    /// The most bytes taken from a file, and the most made of its leaves, tiles and nodes,
    /// counted as ARCHITECTURE.md §4.7 states.
    pub limits: Limits,
}

impl Options {
    /// Every grid read, in `unit`, within `limits`.
    pub fn new(unit: &str, limits: Limits) -> Options {
        Options { unit: unit.to_owned(), name: None, limits }
    }

    /// The same options, in `unit`.
    #[must_use]
    pub fn with_unit(self, unit: &str) -> Options {
        Options { unit: unit.to_owned(), ..self }
    }

    /// The same options, reading only the grids named `name`.
    #[must_use]
    pub fn with_name(self, name: &str) -> Options {
        Options { name: Some(name.to_owned()), ..self }
    }

    /// The same options, within `limits`.
    #[must_use]
    pub fn with_limits(self, limits: Limits) -> Options {
        Options { limits, ..self }
    }
}

/// Reads an OpenVDB file's bytes whole, as docs/formats.md §9.7 states, refusing a file
/// that breaks it; of several broken rules, which is named is not promised. Its grids are
/// in `options.unit`, those named `options.name` alone when it is given. The leaves, tiles
/// and nodes it makes are counted as ARCHITECTURE.md §4.7 states, and more than
/// `options.limits.bytes` is refused before it is made.
///
/// A grid's string metadata is kept in its free pairs as the file holds it, but for a level
/// set's `class`, which a float grid meeting ARCHITECTURE.md §4.7's conditions has
/// replaced by `SDF_KEY` = `SDF_VERSION`; any other grid keeps `class`, and states the SDF
/// convention only if the file holds `SDF_KEY` itself. A key beginning `brodo.` there, but
/// `SDF_KEY`, makes `CacheEntry::new` refuse the grid with `ReservedKey` (docs/formats.md
/// §3.3): remove such a key before writing the grid to a cache file.
pub fn from_bytes(bytes: &[u8], options: &Options) -> Result<VdbFile, VdbError> {
    grids(bytes, &options.unit, options.name.as_deref(), options.limits.bytes)
}

/// The file's grids, or those named `name` alone.
fn grids(bytes: &[u8], unit: &str, name: Option<&str>, limit: u64) -> Result<VdbFile, VdbError> {
    let mut budget = Budget { left: limit, limit };
    let mut c = Cursor { bytes, at: 0 };
    let count = header(&mut c)?;
    let mut file = VdbFile { grids: Vec::new(), skipped: Vec::new() };
    for _ in 0..count {
        let d = descriptor(&mut c)?;
        if name.is_some_and(|n| n != d.name) {
            c.at = d.end;
            continue;
        }
        let read = match d.kind.as_slice() {
            b"Tree_float_5_4_3" if d.instance.is_empty() => {
                Some(vdb_grid::<f32>(bytes, &d, unit, &mut budget)?)
            }
            b"Tree_double_5_4_3" if d.instance.is_empty() => {
                Some(vdb_grid::<f64>(bytes, &d, unit, &mut budget)?)
            }
            b"Tree_vec3s_5_4_3" if d.instance.is_empty() => {
                Some(vdb_grid::<[f32; 3]>(bytes, &d, unit, &mut budget)?)
            }
            b"Tree_vec3d_5_4_3" if d.instance.is_empty() => {
                Some(vdb_grid::<[f64; 3]>(bytes, &d, unit, &mut budget)?)
            }
            _ => None,
        };
        match read {
            Some(g) => file.grids.push(g),
            None => file.skipped.push(d.name),
        }
        c.at = d.end;
    }
    if c.at != bytes.len() {
        return Err(VdbError::Malformed("file's end"));
    }
    Ok(file)
}

/// Reads an OpenVDB file of at most `options.limits.bytes` bytes, making at most as many
/// more, as `from_bytes` does: a longer file is refused by its length before any of it is
/// read, or by the bytes read where its length says less than it holds.
pub fn read(path: &Path, options: &Options) -> Result<VdbFile, VdbError> {
    let limit = options.limits.bytes;
    let bytes = read_within(path, limit, |length, limit| VdbError::FileTooLarge { length, limit })?;
    from_bytes(&bytes, options)
}

/// A value type read: its bytes, its negation and its bits.
trait Value: VdbValue {
    const SIZE: usize;
    /// What a leaf is counted to make (ARCHITECTURE.md §4.7): its values twice, in the
    /// reader's map and the field, and 1024 bytes for its mask, origin and numbers.
    const LEAF: u64 = 2 * 512 * Self::SIZE as u64 + 1024;

    fn get(bytes: &[u8]) -> Option<Self>;

    /// The value negated, a vector's every component (docs/formats.md §9.8).
    #[must_use]
    fn neg(self) -> Self;

    /// Whether two values have the same bits.
    fn same(self, other: Self) -> bool;

    /// The value as a signed distance, exactly as `f64`, for the type alone whose grid may
    /// state the SDF convention, `f32` (docs/formats.md §5); `None` for any other.
    fn distance(self) -> Option<f64> {
        None
    }
}

impl Value for f32 {
    const SIZE: usize = 4;

    fn get(bytes: &[u8]) -> Option<Self> {
        Some(Self::from_le_bytes(bytes.try_into().ok()?))
    }

    fn neg(self) -> Self {
        -self
    }

    fn same(self, other: Self) -> bool {
        self.to_bits() == other.to_bits()
    }

    fn distance(self) -> Option<f64> {
        Some(f64::from(self))
    }
}

impl Value for f64 {
    const SIZE: usize = 8;

    fn get(bytes: &[u8]) -> Option<Self> {
        Some(Self::from_le_bytes(bytes.try_into().ok()?))
    }

    fn neg(self) -> Self {
        -self
    }

    fn same(self, other: Self) -> bool {
        self.to_bits() == other.to_bits()
    }
}

/// A vector of three components of `T`, x, y, z (docs/formats.md §9.8).
impl<T: Value + Copy> Value for [T; 3]
where
    [T; 3]: VdbValue,
{
    const SIZE: usize = 3 * T::SIZE;

    fn get(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != Self::SIZE {
            return None;
        }
        let part = |k: usize| bytes.get(k * T::SIZE..(k + 1) * T::SIZE).and_then(T::get);
        Some([part(0)?, part(1)?, part(2)?])
    }

    fn neg(self) -> Self {
        self.map(T::neg)
    }

    fn same(self, other: Self) -> bool {
        self.into_iter().zip(other).all(|(a, b)| a.same(b))
    }
}

/// What reading may still make of its limit.
struct Budget {
    left: u64,
    limit: u64,
}

impl Budget {
    /// `n` bytes more, refused if they pass the limit.
    fn take(&mut self, n: u64) -> Result<(), VdbError> {
        let length = (self.limit - self.left).saturating_add(n);
        self.left =
            self.left.checked_sub(n).ok_or(VdbError::FileTooLarge { length, limit: self.limit })?;
        Ok(())
    }
}

/// The header (docs/formats.md §9.1, §9.7 rule 1), and the grid count.
fn header(c: &mut Cursor<'_>) -> Result<usize, VdbError> {
    if c.i64("magic")? != MAGIC {
        return Err(VdbError::Malformed("magic"));
    }
    let version = c.u32("file version")?;
    if !VERSIONS.contains(&version) {
        return Err(VdbError::UnsupportedVersion(version));
    }
    c.take(8, "library version")?;
    if c.u8("grid offsets")? != 1 {
        return Err(VdbError::Unsupported("a file without grid offsets"));
    }
    c.take(36, "UUID")?;
    for _ in 0..c.u32("file metadata")? {
        c.string("file metadata")?;
        c.string("file metadata")?;
        c.string("file metadata")?;
    }
    usize::try_from(c.i32("grid count")?).map_err(|_| VdbError::Malformed("grid count"))
}

/// A grid descriptor (docs/formats.md §9.2): its name, type and instance string, and its
/// body's three offsets, its start the descriptor's end and its end within the file.
struct Descriptor {
    name: String,
    kind: Vec<u8>,
    instance: Vec<u8>,
    start: usize,
    buffers: usize,
    end: usize,
}

fn descriptor(c: &mut Cursor<'_>) -> Result<Descriptor, VdbError> {
    let name = utf8(c.string("grid name")?, "grid name")?;
    let kind = c.string("grid type")?.to_vec();
    let instance = c.string("instance")?.to_vec();
    let mut offsets = [0_usize; 3];
    for o in &mut offsets {
        *o = usize::try_from(c.i64("grid offset")?)
            .map_err(|_| VdbError::Malformed("grid offset"))?;
    }
    // An instanced grid states its leaf buffers' offset as 0; it is skipped, unread.
    let [start, buffers, end] = offsets;
    if start != c.at || end < start || end > c.bytes.len() {
        return Err(VdbError::Malformed("grid offset"));
    }
    Ok(Descriptor { name, kind, instance, start, buffers, end })
}

/// A grid's tiles as read: each tile kept, by level and origin. Its leaves' values are read
/// into its field.
struct Tree<T> {
    tiles: BTreeMap<(TileLevel, Coord), T>,
}

/// The grid `d` describes, its field held as an `AnyField` of `T`.
fn vdb_grid<T: Value>(
    bytes: &[u8],
    d: &Descriptor,
    unit: &str,
    budget: &mut Budget,
) -> Result<VdbGrid, VdbError> {
    let (meta, topology, f) = grid::<T>(bytes, d, unit, budget)?;
    Ok(VdbGrid { meta, topology, field: f.into() })
}

/// A grid's body.
fn grid<T: Value>(
    bytes: &[u8],
    d: &Descriptor,
    unit: &str,
    budget: &mut Budget,
) -> Result<(GridMeta, Topology, Field<T>), VdbError> {
    let mut c = Cursor { bytes, at: d.start };
    if d.buffers < d.start || d.end < d.buffers {
        return Err(VdbError::Malformed("grid offset"));
    }
    let flags = c.u32("compression flags")?;
    if flags & ZIP != 0 {
        return Err(VdbError::Unsupported("zip compression"));
    }
    if flags & !(ACTIVE_MASK | BLOSC) != 0 {
        return Err(VdbError::Malformed("compression flags"));
    }
    let extra = metadata(&mut c)?;
    let transform = transform(&mut c)?;
    let mut meta = GridMeta::new(&d.name, voxel_size(&transform), unit)?;
    meta.transform = transform;
    meta.extra = extra;
    meta.check()?;
    let (background, tree, leaves) = topology::<T>(&mut c, flags, budget)?;
    if c.at != d.buffers {
        return Err(VdbError::Malformed("topology's end"));
    }
    let (t, mut f) = build(&leaves, &tree, background)?;
    // The leaves come in place order, so each is found from the regions of the last.
    let mut path = topology::Path::default();
    for (origin, mask) in leaves {
        if c.mask(512, "leaf mask")? != mask {
            return Err(VdbError::Malformed("leaf mask"));
        }
        let Location::Leaf(n) = t.locate_on(&mut path, origin) else {
            return Err(VdbError::Malformed("leaf"));
        };
        let out = f.leaf_mut(&t, n)?;
        values::<T>(&mut c, 512, &mask, flags, background, |p, v| {
            // From OpenVDB's place order, z fastest, to brodo's, x fastest. Each of `p`'s
            // three octal digits is below 8, so in `i32`.
            let [x, y, z] = [p >> 6, (p >> 3) & 7, p & 7].map(|c| i32::try_from(c).unwrap_or(0));
            *out.get_mut(local_index([x, y, z])).ok_or(VdbError::Malformed("leaf"))? = v;
            Ok(())
        })?;
    }
    if c.at != d.end {
        return Err(VdbError::Malformed("leaf buffers' end"));
    }
    if meta.extra.get(CLASS).is_some_and(|c| c == LEVEL_SET)
        && is_sdf(meta.voxel_size, &t, &f, &tree, background)?
    {
        meta.extra.remove(CLASS);
        meta.extra.insert(SDF_KEY.to_owned(), SDF_VERSION.to_owned());
    }
    Ok((meta, t, f))
}

/// Whether a level set meets the conditions under which it is read as stating the SDF
/// convention (ARCHITECTURE.md §4.7): voxel sizes within `SPREAD` of each other, a positive
/// finite background, every leaf value within ±background, and every tile kept ±background.
fn is_sdf<T: Value>(
    size: [f64; 3],
    t: &Topology,
    f: &Field<T>,
    tree: &Tree<T>,
    background: T,
) -> Result<bool, VdbError> {
    let Some(b) = background.distance() else { return Ok(false) };
    let [x, y, z] = size;
    let (least, most) = (x.min(y).min(z), x.max(y).max(z));
    if !(most - least <= SPREAD * least && b > 0.0 && b.is_finite()) {
        return Ok(false);
    }
    for n in t.leaf_numbers() {
        if !f.leaf(t, n)?.iter().all(|v| v.distance().is_some_and(|d| d.abs() <= b)) {
            return Ok(false);
        }
    }
    Ok(tree.tiles.values().all(|v| v.same(background) || v.same(background.neg())))
}

/// The topology of the leaves and tiles read, and a field on it holding the tiles' values,
/// its leaves' values the background until read.
fn build<T: Value>(
    leaves: &[LeafMask],
    tree: &Tree<T>,
    background: T,
) -> Result<(Topology, Field<T>), VdbError> {
    let empty = Topology::new();
    let mut e = empty.edit();
    for (origin, _) in leaves {
        e.activate(*origin)?;
    }
    for (level, origin) in tree.tiles.keys() {
        e.add_tile(*level, *origin)?;
    }
    let (t, _) = e.commit()?;
    let mut f = Field::new(&t, background);
    for n in t.tile_numbers() {
        let value = tree.tiles.get(&t.tile(n)?).ok_or(VdbError::Malformed("tile"))?;
        f.set_tile(&t, n, *value)?;
    }
    Ok((t, f))
}
