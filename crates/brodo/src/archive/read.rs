//! Reading an archive whole (docs/formats.md §8.4): decompressed into the cache file of the
//! same grids, from bytes or from a path one entry at a time.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek};
use std::ops::Range;
use std::path::Path;

use rayon::prelude::*;
use zerocopy::{FromZeros, IntoBytes};

use super::check::{Found, find, grid, header, places, size, span, within};
use super::source::Source;
use super::{BYTES_CHUNK, Piece, cut};
use crate::Limits;
use crate::cache::read::{
    Cursor, Layout, VERSION_2_LAYOUT, index, last_block, layout, read_within,
};
use crate::cache::write::{Part, head};
use crate::cache::{CacheFile, KIND_BYTES, KIND_GRID, Storage};
use crate::error::CacheError;
use crate::frozen::{BLOCK, Block};
use crate::quantise::{self};

/// Checks an archive's bytes whole, as docs/formats.md §8.4 states, and decompresses it
/// into the cache file of the same grids, of at most `limits.bytes` bytes: a larger one is refused
/// by the lengths the archive states, before any of it is made. Of several broken rules,
/// which is named is not promised.
pub fn from_bytes(bytes: &[u8], limits: &Limits) -> Result<CacheFile, CacheError> {
    let limit = limits.bytes;
    let found = find(&bytes)?;
    let parts: Vec<_> = found
        .iter()
        .map(|g| Part {
            meta_len: g.meta.len(),
            grid_blocks: g.grid_blocks,
            value_type: g.value_type,
            kind: g.kind,
        })
        .collect();
    let (lead, tail, blocks) = cache_head(&parts)?;
    within(blocks, limit)?;
    let out = unpack(&found, (&lead, &tail), blocks)?;
    let mut index = index(out.as_bytes())?;
    index.archive = Some(places(&bytes)?.version);
    let grids = found.iter().filter(|g| g.kind == KIND_GRID);
    for (e, g) in index.grids.iter_mut().zip(grids) {
        e.encoding = g.encoding();
    }
    Ok(CacheFile { storage: Storage::Copied(out), index })
}

/// The header of the cache file of `parts`, of version 3, its directory with its last block,
/// and its length in blocks.
fn cache_head(parts: &[Part]) -> Result<(Vec<u8>, Vec<u8>, usize), CacheError> {
    let (lead, tail, places) = head(parts)?;
    let entries = places
        .last()
        .zip(parts.last())
        .map_or(Some(lead.len() / BLOCK), |(at, p)| at.checked_add(p.grid_blocks));
    let blocks = entries.and_then(|n| n.checked_add(tail.len() / BLOCK));
    Ok((lead, tail, blocks.ok_or(CacheError::TooLarge)?))
}

/// The header and the directory with its last block of a cache file being made.
type Ends<'a> = (&'a [u8], &'a [u8]);

/// A chunk to decompress: its grid's place and its own, its bytes, the room it fills, and
/// whether it holds leaf values.
pub(super) struct Work<'a, 'b> {
    pub(super) grid: usize,
    pub(super) chunk: usize,
    pub(super) bytes: &'a [u8],
    pub(super) room: &'b mut [u8],
    pub(super) leaf: bool,
}

/// The cache file of `blocks` blocks that `found` decompresses into, between its header and
/// its directory with its last block, `ends`.
fn unpack(found: &[Found<'_>], ends: Ends<'_>, blocks: usize) -> Result<Vec<Block>, CacheError> {
    let mut out = vec![Block::new_zeroed(); blocks];
    let mut seen = BTreeMap::new();
    let numbers: Vec<usize> = found
        .iter()
        .map(|g| {
            let n = seen.entry(g.kind).or_insert(0_usize);
            *n += 1;
            *n - 1
        })
        .collect();
    unpack_into(found, &numbers, ends, out.as_mut_bytes())?;
    Ok(out)
}

/// Decompresses `found`, each entry numbered among its kind's entries by `numbers`, into
/// `out`, between `ends`: each entry's metadata, then its chunks. Every entry's first chunk is
/// decompressed first, in parallel, for the frozen header that tells how a grid is cut
/// (docs/formats.md §8.4, rule 6); then the others, in parallel, leaf values restored.
fn unpack_into(
    found: &[Found<'_>],
    numbers: &[usize],
    ends: Ends<'_>,
    out: &mut [u8],
) -> Result<(), CacheError> {
    let numbered = |place: usize| numbers.get(place).copied().unwrap_or(0);
    let mut work = rooms(found, ends, out)?;
    run(found, numbered, work.iter_mut().filter(|w| w.chunk == 0).collect())?;
    // `work` holds each entry's chunks together, in the entries' order, so each entry's are
    // split off in turn: a read takes time in proportion to its entries and chunks, however
    // many there are.
    let mut rest = &mut work[..];
    for ((i, g), n) in found.iter().enumerate().zip(numbers) {
        let k = rest.iter().take_while(|w| w.grid == i).count();
        let (own, after) = std::mem::take(&mut rest).split_at_mut(k);
        rest = after;
        let head = own.first().map_or(&[][..], |w| &*w.room);
        let pieces = pieces(*n, g, head)?;
        for (w, (_, leaf)) in own.iter_mut().zip(pieces) {
            w.leaf = leaf;
        }
    }
    run(found, numbered, work.iter_mut().filter(|w| w.chunk != 0).collect())
}

/// The chunks of entry `index`, numbered among its kind's entries, as §8.3 cuts a grid's
/// frozen buffer, read from the frozen header in `head`, its first chunk decompressed, or
/// as §8.3 cuts an entry of bytes; a table that lists others is refused (§8.4, rule 6).
pub(super) fn pieces(index: usize, g: &Found<'_>, head: &[u8]) -> Result<Vec<Piece>, CacheError> {
    let pieces = if g.kind == KIND_BYTES {
        let blocks = g.grid_blocks;
        (0..blocks).step_by(BYTES_CHUNK).map(|at| ((blocks - at).min(BYTES_CHUNK), false)).collect()
    } else {
        cut(head, g.grid_blocks)?
    };
    let first_leaf = pieces.first().is_some_and(|(_, leaf)| *leaf);
    if first_leaf || pieces.iter().map(|(r, _)| *r).ne(g.chunks.iter().map(|(_, raw)| *raw)) {
        return Err(if g.kind == KIND_BYTES {
            CacheError::BytesChunks(index)
        } else {
            CacheError::Chunks(index)
        });
    }
    Ok(pieces)
}

/// `out` split into the header, copied in, then each grid's metadata, copied in, and the
/// room each of its chunks fills, in order, then the directory with its last block, copied
/// in; `ends` holds the header and the directory, either of which may be empty.
fn rooms<'a, 'b>(
    found: &[Found<'a>],
    (top, tail): Ends<'_>,
    out: &'b mut [u8],
) -> Result<Vec<Work<'a, 'b>>, CacheError> {
    let (lead, mut rest) = out.split_at_mut_checked(top.len()).ok_or(CacheError::TooLarge)?;
    lead.copy_from_slice(top);
    let mut work = Vec::new();
    for (grid, g) in found.iter().enumerate() {
        let (meta, after) = rest.split_at_mut_checked(g.meta.len()).ok_or(CacheError::TooLarge)?;
        meta.copy_from_slice(g.meta);
        let pad = g.meta.len().next_multiple_of(BLOCK) - g.meta.len();
        let (_, mut after) = after.split_at_mut_checked(pad).ok_or(CacheError::TooLarge)?;
        for (chunk, (bytes, raw)) in g.chunks.iter().enumerate() {
            let (room, next) =
                after.split_at_mut_checked(raw * BLOCK).ok_or(CacheError::TooLarge)?;
            work.push(Work { grid, chunk, bytes, room, leaf: false });
            after = next;
        }
        rest = after;
    }
    if rest.len() != tail.len() {
        return Err(CacheError::TooLarge);
    }
    rest.copy_from_slice(tail);
    Ok(work)
}

/// Decompresses `work` in parallel, a leaf chunk of a quantised grid through a scratch
/// buffer and restored; the first chunk in order that fails is named, whatever the threads.
pub(super) fn run(
    found: &[Found<'_>],
    number: impl Fn(usize) -> usize,
    mut work: Vec<&mut Work<'_, '_>>,
) -> Result<(), CacheError> {
    let failed: Vec<_> = work
        .par_iter_mut()
        .map_init(Vec::new, |scratch, w| {
            let values = found.get(w.grid).and_then(|g| g.values.as_ref()).filter(|_| w.leaf);
            let done = match values {
                Some((kind, q)) => q.encoded_len(*kind, w.room.len()).is_some_and(|n| {
                    scratch.resize(n, 0);
                    let filled = lz4_flex::block::decompress_into(w.bytes, scratch).ok();
                    filled == Some(n) && quantise::restore(q, *kind, scratch, w.room)
                }),
                None => {
                    lz4_flex::block::decompress_into(w.bytes, w.room).ok() == Some(w.room.len())
                }
            };
            (!done).then_some((w.grid, w.chunk))
        })
        .collect();
    match failed.into_iter().flatten().next() {
        Some((place, chunk)) => {
            let index = number(place);
            Err(if found.get(place).is_some_and(|g| g.kind == KIND_BYTES) {
                CacheError::BytesDecompress { index, chunk }
            } else {
                CacheError::Decompress { index, chunk }
            })
        }
        None => Ok(()),
    }
}

/// Reads and checks an archive of at most `limits.bytes` bytes, decompressed into a cache file of
/// at most `limits.bytes` bytes: a longer file is refused by its length before any of it is read,
/// or by the bytes read where its length says less than it holds, and a larger cache file
/// by the lengths the archive states, before it is made (ADR-0036). It answers as
/// `from_bytes` does of the file's bytes, but for which rule is named of several broken,
/// and holds the cache file and one entry's compressed bytes, not the file's; a pipe or a
/// device, which states no length, is held whole (ADR-0016's amendment of 2026-11-28).
pub fn read(path: &Path, limits: &Limits) -> Result<CacheFile, CacheError> {
    let limit = limits.bytes;
    let file = File::open(path)?;
    let stated = file.metadata()?;
    if !stated.is_file() {
        // A pipe or a device states no length to read by: read whole, as it gives.
        return from_bytes(&load(path, limit)?, limits);
    }
    let length = stated.len();
    if length > limit {
        return Err(CacheError::FileTooLarge { length, limit });
    }
    let total = usize::try_from(length).map_err(|_| CacheError::TooLarge)?;
    by_entry(Stream { file, total, from: 0, held: Vec::new() }, limit)
}

/// Checks the archive `s` reads and decompresses it into a cache file of at most `limit`
/// bytes, as `from_bytes` does, one entry at a time: each entry's metadata and chunk table
/// read and checked, then its chunks, decompressed in parallel before the next entry is
/// read, so that one entry's compressed bytes are held, not the file's (ADR-0016's
/// amendment of 2026-11-28).
fn by_entry(mut s: Stream, limit: u64) -> Result<CacheFile, CacheError> {
    let (l, listed) = s.directory()?;
    let mut after = l.first;
    let parts = listed.chunks(BLOCK).map(part).collect::<Result<Vec<_>, _>>()?;
    let (cache_top, cache_tail, blocks) = cache_head(&parts)?;
    within(blocks, limit)?;
    let mut out = vec![Block::new_zeroed(); blocks];
    let (lead, mut rest) =
        out.as_mut_bytes().split_at_mut_checked(cache_top.len()).ok_or(CacheError::TooLarge)?;
    lead.copy_from_slice(&cache_top);
    let mut seen = BTreeMap::new();
    let mut encodings = Vec::new();
    for e in listed.chunks(BLOCK) {
        let entry = || Cursor { rest: e, what: "directory" };
        // Its metadata and chunk table, checked, then its chunks, checked with them.
        s.start(after);
        span(e, l.end).map_or(Ok(()), |r| s.fetch(std::slice::from_ref(&r)))?;
        let (_, end) = grid(&s, &mut entry(), after, l.end)?;
        s.fetch(std::slice::from_ref(&(after..end)))?;
        let (g, end) = grid(&s, &mut entry(), after, l.end)?;
        let n = seen.entry(g.kind).or_insert(0_usize);
        let len = g.meta.len().next_multiple_of(BLOCK);
        let len = g.grid_blocks.checked_mul(BLOCK).and_then(|b| b.checked_add(len));
        let (room, next) = std::mem::take(&mut rest)
            .split_at_mut_checked(len.ok_or(CacheError::TooLarge)?)
            .ok_or(CacheError::TooLarge)?;
        unpack_into(std::slice::from_ref(&g), &[*n], (&[], &[]), room)?;
        *n += 1;
        rest = next;
        if g.kind == KIND_GRID {
            encodings.push(g.encoding());
        }
        after = end;
    }
    if after != l.end {
        return Err(CacheError::Inconsistent("end"));
    }
    if rest.len() != cache_tail.len() {
        return Err(CacheError::TooLarge);
    }
    rest.copy_from_slice(&cache_tail);
    let mut index = index(out.as_bytes())?;
    index.archive = Some(l.version);
    for (e, encoding) in index.grids.iter_mut().zip(encodings) {
        e.encoding = encoding;
    }
    Ok(CacheFile { storage: Storage::Copied(out), index })
}

/// What the cache file's directory states of the archive's directory entry `e`, before it
/// is checked.
fn part(e: &[u8]) -> Result<Part, CacheError> {
    let mut c = Cursor { rest: e, what: "directory" };
    let [_, meta_len, _, _, grid_blocks, value_type, _, kind] = [(); 8].map(|()| c.u32());
    Ok(Part {
        meta_len: size(meta_len?)?,
        grid_blocks: size(grid_blocks?)?,
        value_type: value_type?,
        kind: kind?,
    })
}

/// An archive file read entry by entry from the first to the last, its header, last block
/// and directory read first, of `total` bytes as its length states: the bytes of the entry
/// being read, from byte `from`.
struct Stream {
    file: File,
    total: usize,
    from: usize,
    held: Vec<u8>,
}

impl Stream {
    /// Reads the header, for version 3 the last block, and the directory, and goes to the
    /// first entry: where the parts lie, and the directory's bytes.
    fn directory(&mut self) -> Result<(Layout, Vec<u8>), CacheError> {
        let total = self.total;
        if !total.is_multiple_of(BLOCK) {
            return Err(CacheError::Inconsistent("length"));
        }
        let top = self.next(total.min(BLOCK))?;
        let (version, stated) = header(&mut Cursor { rest: &top, what: "header" })?;
        // Version 3's directory comes last: its last block and directory are read first.
        let last = if version != VERSION_2_LAYOUT && total >= 2 * BLOCK {
            Some(self.read_at(last_block(total))?)
        } else {
            None
        };
        let l = layout(version, stated, total, last.as_deref())?;
        let listed = self.read_at(l.directory.clone())?;
        self.seek_to(l.first)?;
        Ok((l, listed))
    }

    /// The file's next `n` bytes, apart from those held.
    fn next(&mut self, n: usize) -> Result<Vec<u8>, CacheError> {
        let mut bytes = Vec::new();
        more(&mut self.file, n, &mut bytes)?;
        Ok(bytes)
    }

    /// The bytes of `r`, read at their place, apart from those held.
    fn read_at(&mut self, r: Range<usize>) -> Result<Vec<u8>, CacheError> {
        self.file.seek(std::io::SeekFrom::Start(
            u64::try_from(r.start).map_err(|_| CacheError::TooLarge)?,
        ))?;
        self.next(r.len())
    }

    /// Reads on from byte `at`, the first entry's start.
    fn seek_to(&mut self, at: usize) -> Result<(), CacheError> {
        self.file
            .seek(std::io::SeekFrom::Start(u64::try_from(at).map_err(|_| CacheError::TooLarge)?))?;
        Ok(())
    }

    /// Holds the bytes from byte `at`, where those read end, dropping the entry before.
    fn start(&mut self, at: usize) {
        self.held.clear();
        self.from = at;
    }

    /// Reads on to byte `to`, if it is not read; the bytes from the entry's start are held.
    fn to(&mut self, to: usize) -> Result<(), CacheError> {
        let at = self.from.checked_add(self.held.len()).ok_or(CacheError::TooLarge)?;
        if to > at {
            more(&mut self.file, to - at, &mut self.held)?;
        }
        Ok(())
    }
}

/// Appends the next `n` bytes of `file` to `bytes`, read as `std::fs::read` reads, into room
/// not zeroed first; a file that ends before them is refused.
fn more(file: &mut File, n: usize, bytes: &mut Vec<u8>) -> Result<(), CacheError> {
    let before = bytes.len();
    bytes.reserve_exact(n);
    file.take(u64::try_from(n).map_err(|_| CacheError::TooLarge)?).read_to_end(bytes)?;
    if bytes.len() - before != n {
        return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into());
    }
    Ok(())
}

impl Source for Stream {
    fn total(&self) -> usize {
        self.total
    }
    fn get(&self, r: Range<usize>) -> Option<&[u8]> {
        self.held.get(r.start.checked_sub(self.from)?..r.end.checked_sub(self.from)?)
    }
    fn fetch(&mut self, ranges: &[Range<usize>]) -> Result<(), CacheError> {
        ranges.iter().map(|r| r.end).max().map_or(Ok(()), |end| self.to(end))
    }
}

/// An archive's bytes, of at most `limit`, refused by its length before any of it is read,
/// or by the bytes read where its length says less than it holds.
fn load(path: &Path, limit: u64) -> Result<Vec<u8>, CacheError> {
    read_within(path, limit, |length, limit| CacheError::FileTooLarge { length, limit })
}
