//! Writing an archive (docs/formats.md §8.2 to §8.5): each entry's chunks cut, encoded and
//! compressed, written entry by entry to bytes or to a path.

use std::path::Path;

use rayon::prelude::*;

use super::{BYTES_CHUNK, CHUNK_LEAVES, CODEC, Encoding, MAGIC, Piece, VERSION, cuts};
use crate::cache::write::{Hidden, Part, Sink, put_u32, u32_of, zeros};
use crate::cache::{CacheEntry, Payload};
use crate::error::CacheError;
use crate::field::ValueType;
use crate::frozen::BLOCK;
use crate::quantise::{self, Kind, Quantised};

/// An entry as written: its metadata and place, its encoding's code and ranges' bytes, its
/// chunks' lengths in blocks, and its chunks compressed.
pub(super) struct Packed {
    meta: Vec<u8>,
    part: Part,
    encoding: u32,
    ranges: Vec<u8>,
    raw: Vec<usize>,
    chunks: Vec<Vec<u8>>,
}

/// How grid `index`, of `pieces`, is quantised by `encoding`, if it is.
fn plan(
    index: usize,
    value_type: u32,
    encoding: Encoding,
    pieces: &[(&[u8], bool)],
) -> Result<Option<(Kind, Quantised)>, CacheError> {
    let eight = match encoding {
        Encoding::Exact => return Ok(None),
        Encoding::Binary16 => false,
        Encoding::EightBit => true,
    };
    let kind = Kind::of(value_type)
        .ok_or(CacheError::NotQuantised { index, value_type: ValueType::from_code(value_type) })?;
    let q = if eight {
        let leaves: Vec<_> = pieces.iter().filter(|(_, leaf)| *leaf).map(|(p, _)| *p).collect();
        Quantised::EightBit(
            quantise::ranges(kind, &leaves).ok_or(CacheError::Unrepresentable(index))?,
        )
    } else {
        Quantised::Binary16
    };
    Ok(Some((kind, q)))
}

/// Entry `index`'s chunks: a grid's frozen buffer cut by `cut` and
/// its leaf values encoded by `encoding`; an entry of bytes cut every `BYTES_CHUNK` blocks,
/// exact.
fn pack(index: usize, e: &CacheEntry, encoding: Encoding, cut: Cut) -> Result<Packed, CacheError> {
    let (meta, part) = e.part()?;
    let (bytes, value_type) = match &e.payload {
        Payload::Grid { frozen, value_type, .. } => (frozen.as_bytes(), *value_type),
        Payload::Bytes { .. } if encoding != Encoding::Exact => {
            return Err(CacheError::NotQuantised { index, value_type: None });
        }
        Payload::Bytes { bytes, .. } => {
            let mut padded = bytes.clone();
            padded.resize(bytes.len().next_multiple_of(BLOCK), 0);
            let blocks = padded.len() / BLOCK;
            let raw: Vec<Piece> = (0..blocks)
                .step_by(BYTES_CHUNK)
                .map(|at| ((blocks - at).min(BYTES_CHUNK), false))
                .collect();
            return compress(meta, part, &padded, &raw, None, 0, index);
        }
    };
    let raw = cut(bytes)?;
    let mut pieces = Vec::new();
    let mut rest = bytes;
    for (r, leaf) in &raw {
        let (piece, after) =
            rest.split_at_checked(r * BLOCK).ok_or(CacheError::Inconsistent("grid"))?;
        pieces.push((piece, *leaf));
        rest = after;
    }
    let values = plan(index, value_type, encoding, &pieces)?;
    compress(meta, part, bytes, &raw, values, encoding.code(), index)
}

/// The chunks of `bytes`, cut into `raw`, encoded by `values` where they hold leaf values,
/// each compressed: in parallel, collected in order, the same bytes whatever the threads.
fn compress(
    meta: Vec<u8>,
    part: Part,
    bytes: &[u8],
    raw: &[Piece],
    values: Option<(Kind, Quantised)>,
    encoding: u32,
    index: usize,
) -> Result<Packed, CacheError> {
    let mut pieces = Vec::new();
    let mut rest = bytes;
    for (r, leaf) in raw {
        let (piece, after) =
            rest.split_at_checked(r * BLOCK).ok_or(CacheError::Inconsistent("grid"))?;
        pieces.push((piece, *leaf));
        rest = after;
    }
    let chunks = pieces
        .par_iter()
        .map(|(p, leaf)| match &values {
            Some((kind, q)) if *leaf => {
                quantise::encode(q, *kind, p).map(|b| lz4_flex::block::compress(&b))
            }
            Some(_) | None => Some(lz4_flex::block::compress(p)),
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(CacheError::Unrepresentable(index))?;
    let ranges = match &values {
        Some((_, Quantised::EightBit(r))) => quantise::range_bytes(r),
        Some((_, Quantised::Binary16)) | None => Vec::new(),
    };
    let raw = raw.iter().map(|(r, _)| *r).collect();
    Ok(Packed { meta, part, encoding, ranges, raw, chunks })
}

/// How a frozen buffer is cut into chunks: `cuts`, but for a test of the reader.
type Cut = fn(&[u8]) -> Result<Vec<Piece>, CacheError>;

/// An archive's header for `count` entries.
fn top(count: usize) -> Result<[u32; 8], CacheError> {
    Ok([MAGIC, VERSION, u32_of(count)?, CODEC, u32_of(CHUNK_LEAVES)?, 0, 0, 0])
}

/// Writes `e`, its leaf values stored by `encoding` and its frozen buffer cut by `cut`, as
/// the next entry of `sink`: its metadata, its chunk table and its chunks, each at a block.
fn push_to<W: std::io::Write + std::io::Seek>(
    sink: &mut Sink<W>,
    e: &CacheEntry,
    encoding: Encoding,
    cut: Cut,
) -> Result<(), CacheError> {
    let index = sink.next()?;
    let p = pack(index, e, encoding, cut)?;
    let mut table = Vec::new();
    for (r, c) in p.raw.iter().zip(&p.chunks) {
        put_u32(&mut table, u32_of(*r)?);
        put_u32(&mut table, u32_of(c.len())?);
    }
    table.extend_from_slice(&p.ranges);
    let meta_at = sink.at;
    let table_at = meta_at + p.meta.len().div_ceil(BLOCK);
    let first = table_at + table.len().div_ceil(BLOCK);
    let end = p
        .chunks
        .iter()
        .try_fold(first, |at, c| at.checked_add(c.len().div_ceil(BLOCK)))
        .ok_or(CacheError::TooLarge)?;
    u32_of(end)?;
    let row = [
        u32_of(meta_at)?,
        u32_of(p.meta.len())?,
        u32_of(table_at)?,
        u32_of(p.chunks.len())?,
        u32_of(p.part.grid_blocks)?,
        p.part.value_type,
        p.encoding,
        p.part.kind,
    ];
    sink.put(row, end, |out| {
        for part in std::iter::once(&p.meta).chain([&table]).chain(&p.chunks) {
            out.write_all(part)?;
            zeros(out, part.len().next_multiple_of(BLOCK) - part.len())?;
        }
        Ok(())
    })
}

/// The bytes of the archive holding `grids`, each frozen buffer cut by `cut`.
pub(super) fn bytes_with(
    grids: &[(&CacheEntry, Encoding)],
    cut: Cut,
) -> Result<Vec<u8>, CacheError> {
    let mut sink = Sink::begin(std::io::Cursor::new(Vec::new()), top(grids.len())?)?;
    for (e, encoding) in grids {
        push_to(&mut sink, e, *encoding, cut)?;
    }
    Ok(sink.end()?.into_inner())
}

/// Every grid of `entries`, exact.
pub(super) fn exact(entries: &[CacheEntry]) -> Vec<(&CacheEntry, Encoding)> {
    entries.iter().map(|e| (e, Encoding::Exact)).collect()
}

/// The bytes of an archive holding `entries`, in order, their values exact.
pub fn to_bytes(entries: &[CacheEntry]) -> Result<Vec<u8>, CacheError> {
    to_bytes_with(&exact(entries))
}

/// The bytes of an archive holding `grids`, in order, each grid's leaf values stored by its
/// encoding. A grid quantised but not of a floating value type is refused, `NotQuantised`,
/// and one holding a value its encoding cannot hold, `Unrepresentable`, both naming its
/// place in `grids`. An entry of bytes is stored exact; another encoding for one is
/// refused, `NotQuantised`.
pub fn to_bytes_with(grids: &[(&CacheEntry, Encoding)]) -> Result<Vec<u8>, CacheError> {
    bytes_with(grids, cuts)
}

/// Writes an archive holding `entries`, their values exact, replacing `path` whole as
/// `cache::write` does.
pub fn write(path: &Path, entries: &[CacheEntry]) -> Result<(), CacheError> {
    write_with(path, &exact(entries))
}

/// Writes an archive holding `grids`, each by its encoding, as `to_bytes_with` makes it,
/// replacing `path` whole as `cache::write` does.
pub fn write_with(path: &Path, grids: &[(&CacheEntry, Encoding)]) -> Result<(), CacheError> {
    let mut w = Writer::create(path, grids.len())?;
    for (e, encoding) in grids {
        w.push_with(e, *encoding)?;
    }
    w.finish()
}

/// An archive being written at a path entry by entry, each entry's memory, its chunks
/// compressed among it, needed only while it is written: made for a count of
/// entries, given each in turn by `push` or `push_with`, and ended by `finish`, which
/// replaces the file at the path whole as `cache::write` does. Its bytes are those
/// `to_bytes_with` gives for the same entries and encodings.
///
/// The entries go to a hidden file beside the path as they come. A writer dropped
/// unfinished, or whose `finish` is refused, removes it and leaves the old file.
#[derive(Debug)]
pub struct Writer {
    sink: Sink<std::io::BufWriter<std::fs::File>>,
    file: Hidden,
}

impl Writer {
    /// Begins an archive at `path` for `count` entries: its hidden file made new, its
    /// header and a directory of zeros written.
    pub fn create(path: &Path, count: usize) -> Result<Self, CacheError> {
        let (file, out) = Hidden::create(path)?;
        Ok(Self { sink: Sink::begin(out, top(count)?)?, file })
    }

    /// Writes `entry` as the next entry, its values exact, as `push_with` does.
    pub fn push(&mut self, entry: &CacheEntry) -> Result<(), CacheError> {
        self.push_with(entry, Encoding::Exact)
    }

    /// Writes `entry` as the next entry, a grid's leaf values stored by `encoding`. An
    /// entry refused for itself, as `to_bytes_with` refuses one, naming the place it would
    /// take, is not written, and the writer goes on; one past the count stated is refused,
    /// `EntryCount`; after an error writing, every call is refused, `WriterFailed`.
    pub fn push_with(&mut self, entry: &CacheEntry, encoding: Encoding) -> Result<(), CacheError> {
        push_to(&mut self.sink, entry, encoding, cuts)
    }

    /// Writes the directory, flushes the file to the disk and renames it over the path. A
    /// writer given fewer entries than its count is refused, `EntryCount`, and one whose
    /// writing failed, `WriterFailed`; either leaves the old file.
    pub fn finish(self) -> Result<(), CacheError> {
        let Self { sink, file } = self;
        let out = sink.end()?;
        file.commit(out)?;
        Ok(())
    }
}
