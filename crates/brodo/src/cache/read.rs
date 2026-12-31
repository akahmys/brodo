//! Reading cache files (ARCHITECTURE.md §4.7, docs/formats.md §3): a path or bytes taken in,
//! within a limit, and checked whole by `parse.rs` before an answer.

use super::parse::{index, whole_blocks};
use super::*;
use crate::Limits;

/// What `source` holds, read to its end, room made for `hint` bytes first and grown by
/// doubling, never past `most`, so that a source holding more than it reports makes no more
/// than `most` bytes of room; `source` gives no more than `most`. A read interrupted is
/// tried again.
fn read_most(mut source: impl Read, hint: usize, most: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(hint);
    let mut chunk = vec![0_u8; 1 << 16];
    loop {
        let n = match source.read(&mut chunk) {
            Ok(0) => return Ok(bytes),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        let got = chunk.get(..n).unwrap_or_default();
        if bytes.capacity() - bytes.len() < n {
            let grown = bytes
                .capacity()
                .saturating_mul(2)
                .max(bytes.len() + n)
                .min(most.max(bytes.len() + n));
            bytes.reserve_exact(grown - bytes.len());
        }
        bytes.extend_from_slice(got);
    }
}

/// A file's bytes, of at most `limit`: a longer file is refused by its length before any of
/// it is read, or by the bytes read where its length says less than it holds, as a
/// device's, a pipe's or a growing file's can, as `too_large(length, limit)`; no more than
/// `limit` + 1 bytes are read (ADR-0036). Hidden, it promises nothing to a user: brodo's
/// readers and colino's share it.
#[doc(hidden)]
pub fn read_within<E: From<std::io::Error>>(
    path: &Path,
    limit: u64,
    too_large: impl Fn(u64, u64) -> E,
) -> Result<Vec<u8>, E> {
    let file = std::fs::File::open(path)?;
    let length = file.metadata()?.len();
    if length > limit {
        return Err(too_large(length, limit));
    }
    let most = usize::try_from(limit.saturating_add(1)).unwrap_or(usize::MAX);
    let hint = usize::try_from(length).unwrap_or(0).saturating_add(1).min(most);
    let bytes = read_most(file.take(limit.saturating_add(1)), hint, most)?;
    let read = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if read > limit {
        return Err(too_large(read, limit));
    }
    Ok(bytes)
}

/// Reads `source` to its end into `blocks`, from their start, growing them as it needs, a
/// block at least and never past `most` blocks, so that what a source holding more than it
/// reports makes stays near the limit: the bytes read. A read interrupted is tried again.
fn fill(source: &mut impl Read, blocks: &mut Vec<Block>, most: usize) -> std::io::Result<usize> {
    let mut filled = 0_usize;
    loop {
        if filled == blocks.len() * BLOCK {
            // At `most` blocks this resizes to the length they have.
            blocks.resize((blocks.len() * 2).clamp(1, most), Block::new_zeroed());
        }
        let Some(free) = blocks.as_mut_bytes().get_mut(filled..) else { return Ok(filled) };
        match source.read(free) {
            Ok(0) => return Ok(filled),
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// Whether room of `capacity` blocks holding `len` was grown past them, by a source holding
/// more than it reported, and is given back: the block more a file's room holds is not
/// worth copying the file for.
fn grown_past(len: usize, capacity: usize) -> bool {
    capacity - len > 1
}

/// Reads and checks a cache file of at most `limits.bytes` bytes; a longer one is refused by
/// its length before any of it is read, and by the bytes read where its length says
/// less than it holds, as a device's, a pipe's or a growing file's can: no more than
/// `limits.bytes` + 1 bytes are read (ADR-0036). A read interrupted is tried again; another
/// error ends it as `CacheError::Io`. The bytes are checked as `from_bytes` checks them;
/// of several broken rules, which is named is not promised.
pub fn read(path: &Path, limits: &Limits) -> Result<CacheFile, CacheError> {
    let limit = limits.bytes;
    let file = std::fs::File::open(path)?;
    let length = file.metadata()?.len();
    if length > limit {
        return Err(CacheError::FileTooLarge { length, limit });
    }
    // Read into aligned blocks, so that the file is held once, not copied to align it:
    // room for the length it reports and a block more, grown should it hold more, as a
    // device, a pipe or a growing file may, up to the limit and one byte.
    let most =
        usize::try_from(limit.saturating_add(1).div_ceil(BLOCK as u64)).unwrap_or(usize::MAX);
    let room = (usize::try_from(length).unwrap_or(0).div_ceil(BLOCK) + 1).min(most);
    let mut blocks = vec![Block::new_zeroed(); room];
    let filled = fill(&mut file.take(limit.saturating_add(1)), &mut blocks, most)?;
    let read = u64::try_from(filled).unwrap_or(u64::MAX);
    if read > limit {
        return Err(CacheError::FileTooLarge { length: read, limit });
    }
    whole_blocks(read)?;
    blocks.truncate(filled / BLOCK);
    if grown_past(blocks.len(), blocks.capacity()) {
        blocks.shrink_to_fit();
    }
    let index = index(blocks.as_bytes())?;
    Ok(CacheFile { storage: Storage::Copied(blocks), index })
}

/// Checks bytes whole as a cache file, copying them to an aligned buffer, as
/// docs/formats.md §3.4 states; of several broken rules, which is named is not
/// promised.
pub fn from_bytes(bytes: &[u8]) -> Result<CacheFile, CacheError> {
    whole_blocks(u64::try_from(bytes.len()).unwrap_or(u64::MAX))?;
    let blocks = aligned(bytes);
    let index = index(blocks.as_bytes())?;
    Ok(CacheFile { storage: Storage::Copied(blocks), index })
}

#[cfg(test)]
mod tests;
