//! Reading one grid's region of an archive (docs/formats.md §8.6): the chunks it needs,
//! and a view of the values within its box.

use std::ops::Range;
use std::path::Path;

use zerocopy::{FromBytes, FromZeros, IntoBytes};

use super::check::{Found, find, within};
use super::read::{Work, pieces, run};
use super::source::{Pieces, Source};
use super::{CHUNK_LEAVES, Encoding};
use crate::Limits;
use crate::cache::KIND_GRID;
use crate::cache::parse::{decode_meta, value_type_of};
use crate::error::{CacheError, FormatError};
use crate::field::local_index;
use crate::field::{ForType, LEAF_VOXELS, Stored, ValueType, with_type};
use crate::frozen::{BLOCK, Block};
use crate::meta::{Bounds, GridMeta};
use crate::topology::LeafNumber;
use crate::tree::Coord;
use crate::view::{GridView, ViewLocation};

/// One grid's region of an archive, a box of voxels, read without the leaf chunks it does
/// not need (docs/formats.md §8.6, ADR-0016): the grid's first chunk, its tile chunk, and
/// each leaf chunk holding a leaf that meets the box, each decompressed into a buffer of
/// its own. Its view answers within the box (`Region::view`).
#[derive(Debug)]
pub struct Region {
    index: usize,
    meta: GridMeta,
    bounds: Bounds,
    /// The type of the grid's values, and how they are encoded.
    values: (ValueType, Encoding),
    extent: Bounds,
    /// The frozen buffer's length in bytes.
    len: usize,
    head: Vec<Block>,
    tail: Vec<Block>,
    /// Each leaf chunk held, by its place among the grid's leaf chunks.
    chunks: Vec<(usize, Vec<Block>)>,
    /// The number and origin of each leaf meeting the box, in number order.
    leaves: Vec<(u32, Coord)>,
}

/// Reads grid `index`'s region `extent` from the archive at `path` as `region_from_bytes`
/// reads it from bytes, reading only the header, at version 3 the last block, the
/// directory, every entry's metadata and chunk table and the chunks it decompresses, of at
/// most `limits.bytes` bytes in all, and holding at most `limits.bytes` bytes decompressed:
/// more of either is refused by the lengths the archive states, before it is read or made
/// (ADR-0016, ADR-0036). The padding of a part it does not read is not checked, nor a chunk
/// it does not decompress (docs/formats.md §8.6). A file that cannot be read at an offset,
/// a pipe among them, is refused by the error reading it gives.
pub fn read_region(
    path: &Path,
    index: usize,
    extent: Bounds,
    limits: &Limits,
) -> Result<Region, CacheError> {
    let limit = limits.bytes;
    region_in(&mut Pieces::open(path, limit)?, index, extent, limit)
}

/// Checks an archive's bytes as docs/formats.md §8.6 states and reads grid `index`'s region
/// `extent`, holding at most `limits.bytes` bytes decompressed: more is refused by the
/// lengths the archive states, before it is made. Of several broken rules, which is named
/// is not promised.
pub fn region_from_bytes(
    bytes: &[u8],
    index: usize,
    extent: Bounds,
    limits: &Limits,
) -> Result<Region, CacheError> {
    let limit = limits.bytes;
    let mut all = bytes;
    region_in(&mut all, index, extent, limit)
}

/// Grid `index`'s region `extent` of the archive `src` holds, each chunk taken in before it
/// is decompressed: the first, for the nodes, then the tile chunk, then the leaf chunks
/// meeting the box; the structure is checked again over what each step took in.
fn region_in<S: Source + ?Sized>(
    src: &mut S,
    index: usize,
    extent: Bounds,
    limit: u64,
) -> Result<Region, CacheError> {
    let first = chunk_at(&find(src)?, index, 0)?;
    src.fetch(std::slice::from_ref(&first))?;
    let found = find(src)?;
    let (place, g) = grid_at(&found, index)?;
    let (meta, bounds) = decode_meta(g.meta)?;
    let value_type = value_type_of(g.value_type, index)?;
    let encoding = g.encoding();
    let len = g.grid_blocks.checked_mul(BLOCK).ok_or(CacheError::TooLarge)?;
    let (first, raw) = g.chunks.first().copied().ok_or(CacheError::Chunks(index))?;
    within(raw, limit)?;
    let head = decompress(&found, place, 0, first, raw, false)?;
    let pieces = pieces(index, g, head.as_bytes())?;
    let last = pieces.len().checked_sub(1).filter(|k| *k > 0);
    let last = last.filter(|k| pieces.get(*k).is_some_and(|(_, leaf)| !leaf));
    let tail_at = last.map(|k| chunk_at(&found, index, k)).transpose()?;
    src.fetch(tail_at.as_slice())?;
    let found = find(src)?;
    let (_, g) = grid_at(&found, index)?;
    let chunk = |k: usize| g.chunks.get(k).copied().ok_or(CacheError::Chunks(index));
    let tail = match last {
        Some(k) => {
            let (bytes, raw) = chunk(k)?;
            within(head.len().saturating_add(raw), limit)?;
            decompress(&found, place, k, bytes, raw, false)?
        }
        None => Vec::new(),
    };
    let refused = |error| CacheError::Grid { index, error };
    let leaves =
        meeting(value_type, head.as_bytes(), tail.as_bytes(), len, extent).map_err(refused)?;
    let mut wanted: Vec<usize> = leaves.iter().map(|(n, _)| *n as usize / CHUNK_LEAVES).collect();
    wanted.dedup();
    let (mut sizes, mut ranges) = (Vec::new(), Vec::new());
    let mut held = head.len().saturating_add(tail.len());
    for k in wanted {
        let c = k.checked_add(1).ok_or(CacheError::TooLarge)?;
        let (_, raw) = chunk(c)?;
        held = held.saturating_add(raw);
        sizes.push((k, raw));
        ranges.push(chunk_at(&found, index, c)?);
    }
    within(held, limit)?;
    let chunks = leaf_chunks(src, (index, place), sizes, &ranges)?;
    let values = (value_type, encoding);
    Ok(Region { index, meta, bounds, values, extent, len, head, tail, chunks, leaves })
}

/// Leaf chunks `sizes`, each by its place among the leaf chunks with its length in blocks,
/// of the grid numbered `index` at directory place `place`, taken in from `ranges` and
/// decompressed in parallel, each into a buffer of its own.
fn leaf_chunks<S: Source + ?Sized>(
    src: &mut S,
    (index, place): (usize, usize),
    sizes: Vec<(usize, usize)>,
    ranges: &[Range<usize>],
) -> Result<Vec<(usize, Vec<Block>)>, CacheError> {
    src.fetch(ranges)?;
    let found = find(src)?;
    let (_, g) = grid_at(&found, index)?;
    let mut chunks: Vec<_> =
        sizes.into_iter().map(|(k, raw)| (k, vec![Block::new_zeroed(); raw])).collect();
    let mut work = Vec::new();
    for (k, room) in &mut chunks {
        let (bytes, _) = g.chunks.get(*k + 1).copied().ok_or(CacheError::Chunks(index))?;
        work.push(Work {
            entry: place,
            chunk: *k + 1,
            bytes,
            room: room.as_mut_bytes(),
            leaf: true,
        });
    }
    run(&found, |place| number(&found, place), work.iter_mut().collect())?;
    Ok(chunks)
}

/// Where chunk `k` of grid `index` lies in the file, its padding included.
fn chunk_at(found: &[Found<'_>], index: usize, k: usize) -> Result<Range<usize>, CacheError> {
    let (_, g) = grid_at(found, index)?;
    g.at.get(k).cloned().ok_or(CacheError::Chunks(index))
}

/// The entry at `place` in the directory numbered among the entries of its kind, as
/// `GridEntry::index` numbers a grid (ADR-0057).
fn number(found: &[Found<'_>], place: usize) -> usize {
    let kind = found.get(place).map(|g| g.kind);
    found.iter().take(place).filter(|g| Some(g.kind) == kind).count()
}

/// The directory place of grid `index`, numbered among the grids alone, and the grid.
fn grid_at<'f, 'a>(
    found: &'f [Found<'a>],
    index: usize,
) -> Result<(usize, &'f Found<'a>), CacheError> {
    found
        .iter()
        .enumerate()
        .filter(|(_, g)| g.kind == KIND_GRID)
        .nth(index)
        .ok_or(CacheError::NoGrid(index))
}

/// Chunk `chunk` of the entry at directory place `place`, `raw` blocks, decompressed alone
/// into a buffer of its own.
fn decompress(
    found: &[Found<'_>],
    place: usize,
    chunk: usize,
    bytes: &[u8],
    raw: usize,
    leaf: bool,
) -> Result<Vec<Block>, CacheError> {
    let mut out = vec![Block::new_zeroed(); raw];
    let mut w = Work { entry: place, chunk, bytes, room: out.as_mut_bytes(), leaf };
    run(found, |entry| number(found, entry), vec![&mut w])?;
    Ok(out)
}

/// Checks a frozen buffer of `len` bytes held as `head` and `tail`, its leaf values left
/// out, as a view of type `value_type`: the leaves meeting `extent`.
fn meeting(
    value_type: ValueType,
    head: &[u8],
    tail: &[u8],
    len: usize,
    extent: Bounds,
) -> Result<Vec<(u32, Coord)>, FormatError> {
    struct Walk<'a> {
        head: &'a [u8],
        tail: &'a [u8],
        len: usize,
        extent: Bounds,
    }
    impl ForType for Walk<'_> {
        type Out = Result<Vec<(u32, Coord)>, FormatError>;
        fn run<T: Stored>(self) -> Self::Out {
            let view = GridView::<T>::nodes(self.head, self.tail, self.len)?;
            match self.extent {
                Bounds::Empty => Ok(Vec::new()),
                Bounds::Box { min, max } => view.leaves_meeting(min, max),
            }
        }
    }
    with_type(value_type, Walk { head, tail, len, extent })
}

impl Region {
    /// The grid's metadata.
    pub fn meta(&self) -> &GridMeta {
        &self.meta
    }

    /// The bounds the archive states for the grid, not checked against it, as
    /// `GridEntry::bounds` gives them.
    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    /// The type of the grid's values.
    pub fn value_type(&self) -> ValueType {
        self.values.0
    }

    /// How the grid's leaf values are encoded, as `GridEntry::encoding` gives it.
    pub fn encoding(&self) -> Encoding {
        self.values.1
    }

    /// The box read.
    pub fn extent(&self) -> Bounds {
        self.extent
    }

    /// A view of the region's values of type `T`; another type is refused as
    /// `CacheError::Grid` with `FormatError::WrongValueType`.
    pub fn view<T: Stored>(&self) -> Result<RegionView<'_, T>, CacheError> {
        let grid = |error| CacheError::Grid { index: self.index, error };
        let nodes = GridView::<T>::nodes(self.head.as_bytes(), self.tail.as_bytes(), self.len)
            .map_err(grid)?;
        let mut chunks = Vec::new();
        for (k, blocks) in &self.chunks {
            let leaves = <[[T; LEAF_VOXELS]]>::ref_from_bytes(blocks.as_bytes())
                .map_err(|_| grid(FormatError::Inconsistent("leaf value")))?;
            chunks.push((*k, leaves));
        }
        Ok(RegionView { nodes, chunks, leaves: &self.leaves, extent: self.extent })
    }
}

/// A region's values read in place (`Region::view`): every voxel within its box answered as
/// the grid's frozen buffer answers it, and every other refused as
/// `FormatError::OutsideRegion`, whatever the chunks held cover (docs/formats.md §8.6).
#[derive(Debug, Clone)]
pub struct RegionView<'a, T> {
    nodes: GridView<'a, T>,
    chunks: Vec<(usize, &'a [[T; LEAF_VOXELS]])>,
    leaves: &'a [(u32, Coord)],
    extent: Bounds,
}

impl<'a, T: Stored> RegionView<'a, T> {
    /// The box read.
    pub fn extent(&self) -> Bounds {
        self.extent
    }

    /// The value outside the tree.
    pub fn background(&self) -> T {
        self.nodes.background()
    }

    /// The number and origin of every leaf whose voxels meet the box, in number order.
    pub fn leaves(&self) -> impl Iterator<Item = (LeafNumber, Coord)> + '_ {
        self.leaves.iter().map(|&(n, o)| (LeafNumber(n), o))
    }

    /// What holds a voxel within the box.
    pub fn locate(&self, v: Coord) -> Result<ViewLocation, FormatError> {
        let inside = match self.extent {
            Bounds::Empty => false,
            Bounds::Box { min, max } => (0..3).all(|k| {
                v.get(k)
                    .zip(min.get(k))
                    .zip(max.get(k))
                    .is_some_and(|((c, lo), hi)| lo <= c && c <= hi)
            }),
        };
        if !inside {
            return Err(FormatError::OutsideRegion);
        }
        self.nodes.locate(v)
    }

    /// The value at a voxel within the box: its leaf's, its tile's, or the background.
    pub fn get(&self, v: Coord) -> Result<T, FormatError> {
        match self.locate(v)? {
            ViewLocation::Leaf(n) => self
                .values(n.0)?
                .get(local_index(v))
                .copied()
                .ok_or(FormatError::Inconsistent("leaf value")),
            ViewLocation::Tile(t, _) => self.nodes.tile_value(t.get()),
            ViewLocation::Background => Ok(self.nodes.background()),
        }
    }

    /// A leaf's 512 values, x fastest, for a leaf meeting the box; another is refused as
    /// `FormatError::OutsideRegion`.
    pub fn leaf(&self, n: LeafNumber) -> Result<&'a [T; LEAF_VOXELS], FormatError> {
        self.leaves
            .binary_search_by_key(&n.0, |(m, _)| *m)
            .map_err(|_| FormatError::OutsideRegion)?;
        self.values(n.0)
    }

    /// A leaf's 512 values from its chunk, for a leaf known to meet the box: one that holds
    /// a voxel within it, as `get` finds.
    fn values(&self, n: u32) -> Result<&'a [T; LEAF_VOXELS], FormatError> {
        let n = n as usize;
        let lost = FormatError::Inconsistent("leaf value");
        let i =
            self.chunks.binary_search_by_key(&(n / CHUNK_LEAVES), |(k, _)| *k).map_err(|_| lost)?;
        self.chunks.get(i).and_then(|(_, l)| l.get(n % CHUNK_LEAVES)).ok_or(lost)
    }
}
