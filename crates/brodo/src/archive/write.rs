//! Writing an archive (docs/formats.md §8.1 to §8.5, §8.8): each entry's chunks cut,
//! encoded and compressed, written entry by entry to bytes, a path or any `Write`.

use std::path::Path;

use rayon::prelude::*;

use super::{
    BYTES_CHUNK, CHUNK_LEAVES, CODEC, Encoding, EntryOptions, MAGIC, Piece, VERSION, VERSION_2,
    Version, WriteOptions, cuts,
};
use crate::cache::encode::{Part, put_u32, u32_of};
use crate::cache::write::{Hidden, Sink, zeros};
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
            return compress(meta, part, &split(&padded, &raw)?, &raw, None, 0, index);
        }
    };
    let raw = cut(bytes)?;
    let pieces = split(bytes, &raw)?;
    let values = plan(index, value_type, encoding, &pieces)?;
    compress(meta, part, &pieces, &raw, values, encoding.code(), index)
}

/// `bytes` cut into `raw`'s pieces, each with whether it holds leaf values.
fn split<'a>(bytes: &'a [u8], raw: &[Piece]) -> Result<Vec<(&'a [u8], bool)>, CacheError> {
    let mut pieces = Vec::new();
    let mut rest = bytes;
    for (r, leaf) in raw {
        let (piece, after) =
            rest.split_at_checked(r * BLOCK).ok_or(CacheError::Inconsistent("grid"))?;
        pieces.push((piece, *leaf));
        rest = after;
    }
    Ok(pieces)
}

/// The chunks `pieces`, cut as `raw` states, encoded by `values` where they hold leaf
/// values, each compressed: in parallel, collected in order, the same bytes whatever the
/// threads.
fn compress(
    meta: Vec<u8>,
    part: Part,
    pieces: &[(&[u8], bool)],
    raw: &[Piece],
    values: Option<(Kind, Quantised)>,
    encoding: u32,
    index: usize,
) -> Result<Packed, CacheError> {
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

/// An archive's header at `version`, for version 2 stating `count` entries.
fn top(version: Version, count: usize) -> Result<[u32; 8], CacheError> {
    let leaves = u32_of(CHUNK_LEAVES)?;
    Ok(match version {
        Version::Two => [MAGIC, VERSION_2, u32_of(count)?, CODEC, leaves, 0, 0, 0],
        Version::Three => [MAGIC, VERSION, 0, CODEC, leaves, 0, 0, 0],
    })
}

/// Writes `e`, its leaf values stored by `encoding` and its frozen buffer cut by `cut`, as
/// the next entry of `sink`: its metadata, its chunk table and its chunks, each at a block.
fn push_to<W: std::io::Write>(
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

/// The bytes of the archive holding `grids`, each frozen buffer cut by `cut`, at `version`.
pub(super) fn bytes_with(
    grids: &[(&CacheEntry, Encoding)],
    cut: Cut,
    version: Version,
) -> Result<Vec<u8>, CacheError> {
    Ok(whole(std::io::Cursor::new(Vec::new()), grids, cut, version)?.into_inner())
}

/// Writes an archive of `grids` to `out` at `version`: version 2 seeks back to write its
/// directory, version 3 writes it last.
fn whole<W: std::io::Write + std::io::Seek>(
    out: W,
    grids: &[(&CacheEntry, Encoding)],
    cut: Cut,
    version: Version,
) -> Result<W, CacheError> {
    let room = match version {
        Version::Two => grids.len(),
        Version::Three => 0,
    };
    let mut sink = Sink::begin(out, top(version, room)?, room)?;
    for (e, encoding) in grids {
        push_to(&mut sink, e, *encoding, cut)?;
    }
    match version {
        Version::Two => sink.end_first(),
        Version::Three => sink.end(),
    }
}

/// The bytes of an archive holding `grids`, in order, each grid's leaf values stored by its
/// options' encoding, written by `options`. A grid quantised but not of a floating value
/// type is refused, `NotQuantised`, and one holding a value its encoding cannot hold,
/// `Unrepresentable`, both naming its place in `grids`. An entry of bytes is stored exact;
/// another encoding for one is refused, `NotQuantised`.
pub fn to_bytes(
    grids: &[(&CacheEntry, EntryOptions)],
    options: &WriteOptions,
) -> Result<Vec<u8>, CacheError> {
    bytes_with(&encodings(grids), cuts, options.version)
}

/// Each grid with its encoding.
fn encodings<'a>(grids: &[(&'a CacheEntry, EntryOptions)]) -> Vec<(&'a CacheEntry, Encoding)> {
    grids.iter().map(|(e, o)| (*e, o.encoding)).collect()
}

/// Writes an archive holding `grids`, each by its options, as `to_bytes` makes it,
/// replacing `path` whole as `cache::write` does.
pub fn write(
    path: &Path,
    grids: &[(&CacheEntry, EntryOptions)],
    options: &WriteOptions,
) -> Result<(), CacheError> {
    let (file, out) = Hidden::create(path)?;
    let out = whole(out, &encodings(grids), cuts, options.version)?;
    file.commit(out)?;
    Ok(())
}

/// An archive of version 3 written to `out` entry by entry, each part once and in order with
/// no seek, so that `out` may be a pipe (ADR-0067): its header written when it is made,
/// each entry given in turn by `push`, and its directory and the count of entries by
/// `finish`. Its bytes are those `to_bytes` gives for the same entries and options.
#[derive(Debug)]
pub struct StreamWriter<W: std::io::Write> {
    sink: Sink<W>,
}

impl<W: std::io::Write> StreamWriter<W> {
    /// Begins an archive on `out`, written by `options`, its header written. Version 2,
    /// whose directory comes first, is refused, `CacheError::Streamed`.
    pub fn new(out: W, options: &WriteOptions) -> Result<Self, CacheError> {
        streamed(options.version)?;
        Ok(Self { sink: Sink::begin(out, top(Version::Three, 0)?, 0)? })
    }

    /// Writes `entry` as the next entry, a grid's leaf values stored by its options'
    /// encoding. An entry refused for itself, as `to_bytes` refuses one, naming the place
    /// it would take, is not written, and the writer goes on; after an error writing,
    /// every call is refused, `WriterFailed`.
    pub fn push(&mut self, entry: &CacheEntry, options: &EntryOptions) -> Result<(), CacheError> {
        push_to(&mut self.sink, entry, options.encoding, cuts)
    }

    /// Writes the directory and the last block, and gives back `out`, unflushed; a writer
    /// whose writing failed is refused, `WriterFailed`.
    pub fn finish(self) -> Result<W, CacheError> {
        self.sink.end()
    }
}

/// Refuses a version a writer taking entries one by one cannot write.
fn streamed(version: Version) -> Result<(), CacheError> {
    match version {
        Version::Two => Err(CacheError::Streamed(VERSION_2)),
        Version::Three => Ok(()),
    }
}

/// An archive of version 3 being written at a path entry by entry, each entry's memory, its
/// chunks compressed among it, needed only while it is written: made with no count of
/// entries, given each in turn by `push`, and ended by `finish`, which replaces the file at
/// the path whole as `cache::write` does. Its bytes are those `to_bytes` gives for the same
/// entries and options.
///
/// The entries go to a hidden file beside the path as they come. A writer dropped
/// unfinished, or whose `finish` is refused, removes it and leaves the old file.
#[derive(Debug)]
pub struct Writer {
    stream: StreamWriter<std::io::BufWriter<std::fs::File>>,
    file: Hidden,
}

impl Writer {
    /// Begins an archive at `path`, written by `options`: its hidden file made new and its
    /// header written. Version 2, whose directory comes first, is refused,
    /// `CacheError::Streamed`, before the hidden file is made.
    pub fn create(path: &Path, options: &WriteOptions) -> Result<Self, CacheError> {
        streamed(options.version)?;
        let (file, out) = Hidden::create(path)?;
        Ok(Self { stream: StreamWriter::new(out, options)?, file })
    }

    /// Writes `entry` as the next entry, as `StreamWriter::push` does.
    pub fn push(&mut self, entry: &CacheEntry, options: &EntryOptions) -> Result<(), CacheError> {
        self.stream.push(entry, options)
    }

    /// Writes the directory and the last block, flushes the file to the disk and renames
    /// it over the path. A writer whose writing failed is refused, `WriterFailed`, and
    /// leaves the old file.
    pub fn finish(self) -> Result<(), CacheError> {
        let Self { stream, file } = self;
        let out = stream.finish()?;
        file.commit(out)?;
        Ok(())
    }
}
