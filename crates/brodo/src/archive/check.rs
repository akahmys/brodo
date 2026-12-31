//! Checking an archive's structure (docs/formats.md §8.4): its header, its directory and
//! each entry's parts, over the bytes a reader holds.

use std::ops::Range;

use super::source::Source;
use super::{CHUNK_LEAVES, CODEC, ENTRY, Encoding, MAGIC, VERSION, VERSION_2};
use crate::cache::encode::u32_of;
use crate::cache::parse::{Cursor, Layout, last_block, layout, magic_and_version, range, zero};
use crate::cache::{KIND_BYTES, KIND_GRID};
use crate::error::CacheError;
use crate::frozen::BLOCK;
use crate::quantise::{self, Kind, Quantised};

/// An entry as read: where its metadata is, its payload's length in blocks, its value
/// type and kind, how its leaf values are quantised, if they are, and its chunks with their
/// lengths in blocks.
pub(super) struct Found<'a> {
    pub(super) meta: &'a [u8],
    pub(super) grid_blocks: usize,
    pub(super) value_type: u32,
    pub(super) kind: u32,
    pub(super) values: Option<(Kind, Quantised)>,
    pub(super) chunks: Vec<(&'a [u8], usize)>,
    /// Where each chunk lies in the file, its padding included.
    pub(super) at: Vec<Range<usize>>,
}

impl Found<'_> {
    /// How the grid's leaf values are encoded.
    pub(super) fn encoding(&self) -> Encoding {
        match self.values {
            None => Encoding::Exact,
            Some((_, Quantised::Binary16)) => Encoding::Binary16,
            Some((_, Quantised::EightBit(_))) => Encoding::EightBit,
        }
    }
}

/// Reads the header block: the magic number, a format version this build reads, codec and
/// chunk size, and unused words of zero. Returns the version and its third word, version
/// 2's count of entries.
pub(super) fn header(c: &mut Cursor<'_>) -> Result<(u32, u32), CacheError> {
    let found = magic_and_version(c, MAGIC, [VERSION, VERSION_2])?;
    if [c.u32()?, c.u32()?] != [CODEC, u32_of(CHUNK_LEAVES)?] || !zero(c.take(BLOCK - 20)?) {
        return Err(CacheError::Inconsistent("header"));
    }
    Ok(found)
}

/// Where the parts of the archive `all` holds lie, from its header and, for version 3, its
/// last block, which `all` must hold.
pub(super) fn places<S: Source + ?Sized>(all: &S) -> Result<Layout, CacheError> {
    if !all.total().is_multiple_of(BLOCK) {
        return Err(CacheError::Inconsistent("length"));
    }
    let top = all.get(0..all.total().min(BLOCK)).unwrap_or(&[]);
    let (version, stated) = header(&mut Cursor { rest: top, what: "header" })?;
    layout(version, stated, all.total(), all.get(last_block(all.total())))
}

/// Checks an archive's parts, each where the writer puts it with padding of zeros between
/// and nothing between the last and the directory: every entry's metadata, chunk table
/// and chunks.
pub(super) fn find<S: Source + ?Sized>(all: &S) -> Result<Vec<Found<'_>>, CacheError> {
    let l = places(all)?;
    let listed = all.get(l.directory.clone()).ok_or(CacheError::Truncated("directory"))?;
    let mut c = Cursor { rest: listed, what: "directory" };
    let mut entries = Vec::new();
    let mut after = l.first;
    for _ in 0..l.count {
        let (g, end) = grid(all, &mut c, after, l.end)?;
        entries.push(g);
        after = end;
    }
    if after != l.end {
        return Err(CacheError::Inconsistent("end"));
    }
    Ok(entries)
}

pub(super) fn size(n: u32) -> Result<usize, CacheError> {
    usize::try_from(n).map_err(|_| CacheError::TooLarge)
}

/// Checks one entry of the directory, a grid's or bytes', read from `c`, and its parts, the
/// first at byte `after` and the last ending by byte `stop`: the entry and the byte after
/// its last part's padding.
pub(super) fn grid<'a, S: Source + ?Sized>(
    all: &'a S,
    c: &mut Cursor<'_>,
    after: usize,
    stop: usize,
) -> Result<(Found<'a>, usize), CacheError> {
    let [meta_at, meta_len, table_at, chunk_count, grid_blocks, value_type, encoding, entry] =
        [(); 8].map(|()| c.u32());
    let (entry, value_type, encoding) = (entry?, value_type?, encoding?);
    let bytes_ok = value_type == 0 && encoding == 0;
    if !(entry == KIND_GRID || (entry == KIND_BYTES && bytes_ok)) {
        return Err(CacheError::Inconsistent("directory"));
    }
    let (kind, components) =
        if entry == KIND_BYTES { (None, 0) } else { encoding_of(value_type, encoding)? };
    let meta = range(meta_at?, size(meta_len?)?, after, stop, "metadata")?;
    let entries = size(chunk_count?)?.checked_mul(ENTRY).ok_or(CacheError::TooLarge)?;
    let table_len =
        entries.checked_add(components * quantise::RANGE).ok_or(CacheError::TooLarge)?;
    let table_start = meta.end.next_multiple_of(BLOCK);
    let table = range(table_at?, table_len, table_start, stop, "chunk table")?;
    let what = "chunk table";
    let (listed, tail) = all
        .get(table.clone())
        .and_then(|t| t.split_at_checked(entries))
        .ok_or(CacheError::Truncated(what))?;
    let values = match kind {
        Some(k) if components > 0 => {
            let r =
                quantise::read_ranges(tail, components).ok_or(CacheError::Inconsistent(what))?;
            Some((k, Quantised::EightBit(r)))
        }
        Some(k) => Some((k, Quantised::Binary16)),
        None => None,
    };
    let mut parts = vec![meta.clone(), table];
    let chunks = chunks(all, listed, &mut parts, stop)?;
    let grid_blocks = size(grid_blocks?)?;
    let sum = chunks.iter().try_fold(0_usize, |s, (_, raw)| s.checked_add(*raw));
    if sum != Some(grid_blocks) {
        return Err(CacheError::Inconsistent(what));
    }
    let at = parts.get(2..).unwrap_or(&[]).iter().map(|p| p.start..p.end.next_multiple_of(BLOCK));
    let at = at.collect();
    let end = parts.last().map_or(after, |p| p.end).next_multiple_of(BLOCK);
    parts.push(end..end);
    padding(all, &parts)?;
    let meta = all.get(meta).ok_or(CacheError::Truncated("metadata"))?;
    Ok((Found { meta, grid_blocks, value_type, kind: entry, values, chunks, at }, end))
}

/// Checks that the bytes between `parts` are zeros, each part starting at the block after the
/// one before and ending within the file, as `range` and `chunks` have checked. Padding not
/// held, of a part a path's read did not take, is not checked (docs/formats.md §8.6 and
/// §8.7, rule 1).
fn padding<S: Source + ?Sized>(all: &S, parts: &[Range<usize>]) -> Result<(), CacheError> {
    for w in parts.windows(2) {
        if let [a, b] = w
            && all.get(a.end..b.start).is_some_and(|pad| !zero(pad))
        {
            return Err(CacheError::Inconsistent("padding"));
        }
    }
    Ok(())
}

/// A grid's value encoding `code`, checked against its value type: the kind of a
/// quantised grid's values, and the ranges its table holds, a component's for 8 bits.
fn encoding_of(value_type: u32, code: u32) -> Result<(Option<Kind>, usize), CacheError> {
    let quantised = || Kind::of(value_type).ok_or(CacheError::Inconsistent("directory"));
    match code {
        0 => Ok((None, 0)),
        1 => Ok((Some(quantised()?), 0)),
        2 => quantised().map(|k| (Some(k), k.components())),
        code => Err(CacheError::UnknownEncoding(code)),
    }
}

/// The chunks an entry's chunk table `listed` lists, each with its length in blocks, none
/// zero, each at the block after the part before it and ending by byte `stop`; their
/// places are added to `parts`.
fn chunks<'a, S: Source + ?Sized>(
    all: &'a S,
    listed: &[u8],
    parts: &mut Vec<Range<usize>>,
    stop: usize,
) -> Result<Vec<(&'a [u8], usize)>, CacheError> {
    let what = "chunk table";
    let mut t = Cursor { rest: listed, what };
    let mut chunks = Vec::new();
    while !t.rest.is_empty() {
        let (raw, len) = (size(t.u32()?)?, size(t.u32()?)?);
        if raw == 0 || raw.checked_mul(BLOCK).is_none() {
            return Err(CacheError::Inconsistent(what));
        }
        let start = parts.last().map_or(0, |p| p.end.next_multiple_of(BLOCK));
        let end = start.checked_add(len).ok_or(CacheError::TooLarge)?;
        if end > stop {
            return Err(CacheError::Truncated("chunk"));
        }
        // A chunk a path's read did not take is held as no bytes, and never decompressed.
        chunks.push((all.get(start..end).unwrap_or(&[]), raw));
        parts.push(start..end);
    }
    Ok(chunks)
}

/// From a directory entry `e`'s metadata to its chunk table's padded end, where that ends
/// by byte `stop`, where the entries end; an entry for which it does not is refused by
/// `find`.
pub(super) fn span(e: &[u8], stop: usize) -> Option<Range<usize>> {
    let mut c = Cursor { rest: e, what: "directory" };
    let [meta_at, _, table_at, count, _, value_type, encoding, kind] =
        [(); 8].map(|()| c.u32().ok().and_then(|w| usize::try_from(w).ok()));
    let components = match (kind?, u32::try_from(value_type?), u32::try_from(encoding?)) {
        (k, Ok(v), Ok(code)) if k == KIND_GRID as usize => {
            encoding_of(v, code).map_or(0, |(_, n)| n)
        }
        _ => 0,
    };
    let start = meta_at?.checked_mul(BLOCK)?;
    let len = count?.checked_mul(ENTRY)?.checked_add(components.checked_mul(quantise::RANGE)?)?;
    let end = table_at?.checked_mul(BLOCK)?.checked_add(len)?.checked_next_multiple_of(BLOCK)?;
    (start <= end && end <= stop).then_some(start..end)
}

/// Refuses `blocks` blocks held beyond `limit` bytes.
pub(super) fn within(blocks: usize, limit: u64) -> Result<(), CacheError> {
    let length = u64::try_from(blocks)
        .ok()
        .and_then(|b| b.checked_mul(BLOCK as u64))
        .ok_or(CacheError::TooLarge)?;
    if length > limit {
        return Err(CacheError::FileTooLarge { length, limit });
    }
    Ok(())
}
