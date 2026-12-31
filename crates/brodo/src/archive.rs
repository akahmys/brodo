//! The archive profile (ARCHITECTURE.md §4.7, ADR-0016): grids with their metadata in one
//! file, each frozen buffer cut into chunks compressed apart by `lz4_flex`'s block format,
//! read back as the cache file of the same grids. This module parses untrusted bytes: it is
//! listed in `UNTRUSTED_INPUT`, indexes nothing (CODING.md Rule 3), checks what it reads
//! before it answers, and is fuzzed (TESTING.md T6).
//!
//! The bytes are in `docs/formats.md` §8, which this code follows: version 3, which puts
//! its directory last so that an archive is written in one pass (ADR-0067), and version 2
//! before it, read and written on request (§8.8); both hold entries of bytes beside grids
//! (ADR-0051); version 1 is neither read nor written (ADR-0054). A region's read (§8.6)
//! checks the archive's structure and only the chunks it decompresses; a listing (§8.7)
//! checks the structure and every entry's metadata, and decompresses nothing. Both, at a
//! path, read only what they check (`Pieces`); a whole read at a path reads one entry at a
//! time (`Stream`); and the structure's checks run over the bytes held (`Source`), whole or
//! read in part.

use zerocopy::FromBytes;

use crate::error::CacheError;
use crate::frozen::{BLOCK, Header};

mod check;
mod list;
mod read;
mod region;
mod source;
mod write;

pub use list::{ListedBytes, ListedGrid, Listing, list, list_from_bytes};
pub use read::{from_bytes, read};
pub use region::{Region, RegionView, read_region, region_from_bytes};
pub use write::{StreamWriter, Writer, to_bytes, write};

use crate::kind::ARCHIVE_MAGIC as MAGIC;
/// The newest format version, written unless another is asked for.
const VERSION: u32 = 3;
/// The version before, still read and written on request (docs/formats.md §8.8).
const VERSION_2: u32 = 2;
/// Blocks a chunk of an entry of bytes holds, 512 × 512 bytes, but its last (§8.3).
const BYTES_CHUNK: usize = 512 * 512 / BLOCK;
/// The LZ4 block format, the only codec (ADR-0016).
const CODEC: u32 = 1;
/// Leaves a chunk (ADR-0016).
const CHUNK_LEAVES: usize = 512;
/// Bytes a chunk table entry.
const ENTRY: usize = 8;

/// How a grid's leaf values are stored in an archive (docs/formats.md §8.5, ADR-0016). The
/// background and the tiles are stored exact whatever the encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Encoding {
    /// As they are, read back bit for bit.
    #[default]
    Exact,
    /// Each scalar as the IEEE 754 binary16 nearest it, ties to even, byte-shuffled: read
    /// back within 2⁻¹¹ × |x| + 2⁻²⁵ of x. For floating value types only; a NaN or a value
    /// beyond ±65504 is refused.
    Binary16,
    /// Each scalar as 8 bits over its component's range across the grid's leaf values:
    /// read back within a 510th of the range, to rounding. For floating value types only; a
    /// NaN, an infinity or a range wider than an `f64` holds is refused.
    EightBit,
}

/// How an entry is written in an archive (ADR-0035): its encoding, `Exact` by default.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct EntryOptions {
    /// How a grid's leaf values are stored; an entry of bytes is stored exact, and another
    /// encoding for one is refused, `NotQuantised`.
    pub encoding: Encoding,
}

impl EntryOptions {
    /// The entry stored by `encoding`.
    pub const fn new(encoding: Encoding) -> EntryOptions {
        EntryOptions { encoding }
    }

    /// The same options, stored by `encoding`.
    #[must_use]
    pub const fn with_encoding(self, encoding: Encoding) -> EntryOptions {
        EntryOptions { encoding, ..self }
    }
}

/// An archive's format version (docs/formats.md §8, ADR-0067).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Version {
    /// Version 2, its directory first (§8.8): written only by `to_bytes` and `write`, which
    /// are given every entry at once.
    Two,
    /// Version 3, its directory last.
    #[default]
    Three,
}

impl Version {
    /// The number docs/formats.md writes for the version.
    pub const fn number(self) -> u32 {
        match self {
            Version::Two => VERSION_2,
            Version::Three => VERSION,
        }
    }

    /// The version a file's header names, read as 2 or 3: a reader refuses any other.
    pub(crate) const fn read(number: u32) -> Version {
        if number == VERSION_2 { Version::Two } else { Version::Three }
    }
}

/// How an archive is written (ADR-0035): its version, 3 by `Default`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct WriteOptions {
    /// The format version written.
    pub version: Version,
}

impl WriteOptions {
    /// The options as they are by default.
    pub const fn new() -> WriteOptions {
        WriteOptions { version: Version::Three }
    }

    /// The same options, writing `version`.
    #[must_use]
    pub const fn with_version(self, version: Version) -> WriteOptions {
        WriteOptions { version, ..self }
    }
}

impl Encoding {
    /// Its code in a directory entry.
    fn code(self) -> u32 {
        match self {
            Self::Exact => 0,
            Self::Binary16 => 1,
            Self::EightBit => 2,
        }
    }
}

/// A chunk: its length in blocks of the frozen buffer, and whether it holds leaf values.
type Piece = (usize, bool);

/// Each chunk of a frozen buffer, as docs/formats.md §8.3 cuts it: at its leaf values'
/// start, every `CHUNK_LEAVES` leaves within them and at their end, leaving out a piece of
/// no bytes. The buffer is one `GridView::new` accepts.
fn cuts(frozen: &[u8]) -> Result<Vec<Piece>, CacheError> {
    cut(frozen, frozen.len() / BLOCK)
}

/// The chunks of a frozen buffer of `total` blocks whose header begins `head`.
fn cut(head: &[u8], total: usize) -> Result<Vec<Piece>, CacheError> {
    let bad = || CacheError::Inconsistent("grid");
    let (h, _) = Header::ref_from_prefix(head).map_err(|_| bad())?;
    let [_, _, _, leaves, _] = h.counts.map(|c| usize::try_from(c.get()).unwrap_or(usize::MAX));
    let [_, _, _, start, _] = h.offsets.map(|c| usize::try_from(c.get()).unwrap_or(usize::MAX));
    let leaf = usize::try_from(h.value_size.get())
        .map_err(|_| bad())?
        .checked_mul(512 / BLOCK)
        .ok_or_else(bad)?;
    let chunk = leaf.checked_mul(CHUNK_LEAVES).ok_or_else(bad)?;
    let end = leaves.checked_mul(leaf).and_then(|n| n.checked_add(start)).ok_or_else(bad)?;
    if end > total || chunk == 0 {
        return Err(bad());
    }
    let mut marks = vec![0];
    marks.extend((start..end).step_by(chunk));
    marks.extend([end, total]);
    Ok(marks
        .windows(2)
        .filter_map(|w| match w {
            [a, b] if b > a => Some((b - a, *a >= start && *b <= end)),
            _ => None,
        })
        .collect())
}

#[cfg(test)]
mod tests;
