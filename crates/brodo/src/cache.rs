//! The cache profile (ARCHITECTURE.md §4.7, ADR-0016): grids with their metadata in one
//! file, each grid's frozen buffer on a 32-byte boundary. This module parses untrusted
//! bytes: it is listed in `UNTRUSTED_INPUT`, indexes nothing (CODING.md Rule 3), checks the
//! whole file before it answers, and is fuzzed (TESTING.md T6).
//!
//! The bytes are in `docs/formats.md` §3, which this code follows: version 3, which puts
//! its directory last so that a file is written in one pass (ADR-0067), and version 2
//! before it, read and written on request (§3.5); both hold entries of bytes beside grids
//! and have their bounds checked (ADR-0051, ADR-0052). Version 1 is neither read nor
//! written (ADR-0054).

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use zerocopy::{FromZeros, IntoBytes};

use crate::error::{CacheError, FormatError};
use crate::field::{AnyField, Field, ForType, LEAF_VOXELS, Stored, ValueType, with_type};
use crate::frozen::{BLOCK, Block, FrozenGrid, aligned, freeze};
use crate::meta::{Bounds, GridMeta, SDF_KEY};
use crate::topology::Topology;
use crate::view::GridView;

use crate::Limits;
use crate::kind::CACHE_MAGIC as MAGIC;

pub(crate) mod encode;
pub(crate) mod parse;
pub(crate) mod read;
pub(crate) mod write;

pub use read::{from_bytes, read, read_within};
#[doc(hidden)]
pub use write::replace_file;
pub use write::{StreamWriter, Version, WriteOptions, Writer, to_bytes, write};

use encode::{Part, encode_bytes_meta, encode_meta};

/// The format version this build reads and writes.
pub(crate) const VERSION: u32 = 3;
/// The version before, still read and written on request (docs/formats.md §3.5).
pub(crate) const VERSION_2: u32 = 2;
/// A directory entry's kinds (docs/formats.md §3.2).
pub(crate) const KIND_GRID: u32 = 0;
pub(crate) const KIND_BYTES: u32 = 1;

/// An entry ready to be written: a grid, with its metadata, bounds, value type and frozen
/// buffer; or, from version 2, an entry of bytes, with its name and free pairs.
#[derive(Debug, Clone)]
pub struct CacheEntry {
    pub(crate) payload: Payload,
}

/// What an entry holds.
#[derive(Debug, Clone)]
pub(crate) enum Payload {
    Grid { meta: GridMeta, bounds: Bounds, value_type: u32, frozen: FrozenGrid },
    Bytes { name: String, extra: BTreeMap<String, String>, bytes: Vec<u8> },
}

/// The prefix of the keys brodo's formats on the cache profile keep: Hermite data's, the
/// SDF convention's, and those of formats to come (docs/formats.md §3.3, ADR-0053).
pub const RESERVED_PREFIX: &str = "brodo.";

/// Whether `key` is one brodo's formats keep.
pub(crate) fn reserved(key: &str) -> bool {
    key.starts_with(RESERVED_PREFIX)
}

impl CacheEntry {
    /// Freezes a topology and a field on it, with its metadata, for a cache file. The
    /// metadata may hold no key beginning `brodo.` (`RESERVED_PREFIX`) but the SDF
    /// convention's, `SDF_KEY`: the others are brodo's formats', a Hermite set's written by
    /// `Hermite::entries`, so that a grid is not taken for one by mistake.
    pub fn new<T: Stored>(meta: &GridMeta, t: &Topology, f: &Field<T>) -> Result<Self, CacheError> {
        if let Some(key) = meta.extra.keys().find(|k| reserved(k) && *k != SDF_KEY) {
            return Err(CacheError::ReservedKey(key.clone()));
        }
        Self::with_reserved_keys(meta, t, f)
    }

    /// As `new`, the metadata free to hold keys beginning `brodo.`: for a Hermite set's own
    /// grids, or a file made on purpose to break its format, as a test of a reader. Hidden,
    /// it promises nothing to a user (ADR-0057).
    #[doc(hidden)]
    pub fn with_reserved_keys<T: Stored>(
        meta: &GridMeta,
        t: &Topology,
        f: &Field<T>,
    ) -> Result<Self, CacheError> {
        meta.check()?;
        Ok(Self {
            payload: Payload::Grid {
                meta: meta.clone(),
                bounds: Bounds::of(t)?,
                value_type: T::VALUE_TYPE.code(),
                frozen: freeze(t, f)?,
            },
        })
    }

    /// An entry of bytes, named, with free pairs, which a file of version 2 or 3 holds
    /// beside its grids for a format built on it (docs/formats.md §3); the pairs may hold no
    /// key beginning `brodo.`, as `new`'s may not, the SDF convention's included.
    pub fn bytes(
        name: &str,
        extra: BTreeMap<String, String>,
        bytes: Vec<u8>,
    ) -> Result<Self, CacheError> {
        if let Some(key) = extra.keys().find(|k| reserved(k)) {
            return Err(CacheError::ReservedKey(key.clone()));
        }
        Ok(Self::bytes_with_reserved_keys(name, extra, bytes))
    }

    /// As `bytes`, the pairs free to hold keys beginning `brodo.`: for a Hermite set's own
    /// entry, or a file made on purpose to break its format, as a test of a reader. Hidden,
    /// it promises nothing to a user (ADR-0057).
    #[doc(hidden)]
    pub fn bytes_with_reserved_keys(
        name: &str,
        extra: BTreeMap<String, String>,
        bytes: Vec<u8>,
    ) -> Self {
        Self { payload: Payload::Bytes { name: name.to_owned(), extra, bytes } }
    }

    /// A grid a file read holds (`CacheFile::grids`), to be written again as it was: its
    /// metadata, keys beginning `brodo.` among them, its bounds, its value type and its
    /// frozen buffer, copied, not thawed nor frozen again. A Hermite set's sign grid or an
    /// SDF read from a cache file or an archive is so written to another whole.
    pub fn copy(grid: GridEntry<'_>) -> Self {
        Self {
            payload: Payload::Grid {
                meta: grid.meta.clone(),
                bounds: grid.bounds,
                value_type: grid.value_type.code(),
                frozen: FrozenGrid::of_blocks(aligned(grid.bytes)),
            },
        }
    }

    /// An entry of bytes a file read holds (`CacheFile::bytes_entries`), to be written again
    /// as it was: its name, its free pairs, keys beginning `brodo.` among them, and its
    /// bytes, copied. A Hermite set's crossings are so written to another file whole.
    pub fn copy_bytes(entry: BytesEntry<'_>) -> Self {
        Self::bytes_with_reserved_keys(entry.name, entry.extra.clone(), entry.bytes.to_vec())
    }

    /// The entry as a file places it: its metadata as stored, and its part.
    pub(crate) fn part(&self) -> Result<(Vec<u8>, Part), CacheError> {
        let (meta, value_type, kind, len) = match &self.payload {
            Payload::Grid { meta, bounds, value_type, frozen } => {
                (encode_meta(meta, *bounds)?, *value_type, KIND_GRID, frozen.as_bytes().len())
            }
            Payload::Bytes { name, extra, bytes } => {
                (encode_bytes_meta(name, bytes.len(), extra)?, 0, KIND_BYTES, bytes.len())
            }
        };
        let part =
            Part { meta_len: meta.len(), grid_blocks: len.div_ceil(BLOCK), value_type, kind };
        Ok((meta, part))
    }

    /// Writes the entry's payload to `out` as a file holds it: a grid's frozen buffer, or
    /// bytes, zero-padded to a block. The bytes written.
    pub(crate) fn write_payload(&self, out: &mut impl std::io::Write) -> std::io::Result<usize> {
        match &self.payload {
            Payload::Grid { frozen, .. } => {
                out.write_all(frozen.as_bytes())?;
                Ok(frozen.as_bytes().len())
            }
            Payload::Bytes { bytes, .. } => {
                let padded = bytes.len().next_multiple_of(BLOCK);
                out.write_all(bytes)?;
                out.write_all([0; BLOCK].get(..padded - bytes.len()).unwrap_or_default())?;
                Ok(padded)
            }
        }
    }
}

/// One entry of bytes of a read file.
#[derive(Debug, Clone)]
pub(crate) struct BytesIndex {
    name: String,
    extra: BTreeMap<String, String>,
    /// The bytes' range in the file, padding left out.
    range: std::ops::Range<usize>,
}

/// An entry of bytes a cache file holds beside its grids (docs/formats.md §3).
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct BytesEntry<'a> {
    /// Its name.
    pub name: &'a str,
    /// Its free pairs.
    pub extra: &'a BTreeMap<String, String>,
    /// Its bytes.
    pub bytes: &'a [u8],
}

/// What thawing a tile is counted to make, and a leaf beside its values (ADR-0050, measured
/// in `spikes/thawmemory/`, 2026-11-03).
const THAW_TILE: u64 = 256;
const THAW_LEAF: u64 = 1024;

/// One grid of a read file.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    meta: GridMeta,
    bounds: Bounds,
    value_type: ValueType,
    /// The frozen buffer's byte range in the file.
    pub(crate) grid: std::ops::Range<usize>,
    /// How the archive it was read from encoded its leaf values; `Exact` in a cache file.
    #[cfg(feature = "archive")]
    pub(crate) encoding: crate::archive::Encoding,
}

/// A cache file read into a 32-byte aligned buffer and checked whole.
#[derive(Debug)]
pub struct CacheFile {
    pub(crate) storage: Storage,
    pub(crate) index: Index,
}

/// What a file holds, found by checking it whole.
#[derive(Debug, Clone)]
pub(crate) struct Index {
    /// The cache file's version.
    pub(crate) version: u32,
    /// The version of the archive the cache file was read from, if it was.
    pub(crate) archive: Option<u32>,
    pub(crate) grids: Vec<Entry>,
    pub(crate) bytes: Vec<BytesIndex>,
}

/// Where a read file's bytes are: copied into an aligned buffer, or mapped.
#[derive(Debug)]
pub(crate) enum Storage {
    Copied(Vec<Block>),
    #[cfg(feature = "mmap")]
    Mapped(memmap2::Mmap),
}

impl Storage {
    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Storage::Copied(blocks) => blocks.as_bytes(),
            #[cfg(feature = "mmap")]
            Storage::Mapped(map) => map,
        }
    }
}

impl CacheFile {
    /// The format version of the cache file read (docs/formats.md §3, §3.5), to write it
    /// back at; none for the cache file an archive is read into, whose version is
    /// `archive_version`'s.
    pub fn version(&self) -> Option<Version> {
        match self.index.archive {
            None => Some(Version::read(self.index.version)),
            Some(_) => None,
        }
    }

    /// The format version of the archive read into this cache file (docs/formats.md §8,
    /// §8.8), to write it back at; none for a cache file read as one.
    #[cfg(feature = "archive")]
    pub fn archive_version(&self) -> Option<crate::archive::Version> {
        self.index.archive.map(crate::archive::Version::read)
    }

    /// The grids, in the file's order, numbered among themselves: an entry of bytes is not
    /// one.
    pub fn grids(&self) -> Vec<GridEntry<'_>> {
        let all = self.storage.bytes();
        self.index
            .grids
            .iter()
            .enumerate()
            .map(|(index, e)| GridEntry {
                index,
                meta: &e.meta,
                bounds: e.bounds,
                value_type: e.value_type,
                bytes: all.get(e.grid.clone()).unwrap_or_default(),
                #[cfg(feature = "archive")]
                encoding: e.encoding,
            })
            .collect()
    }

    /// The grids named `name`, every one in the file's order, numbered as `grids` numbers
    /// them; none if no grid is.
    pub fn grids_named(&self, name: &str) -> Vec<GridEntry<'_>> {
        self.grids().into_iter().filter(|g| g.meta.name == name).collect()
    }

    /// What the file's entries state under the free key `key`, each text once, in the order
    /// of the first entry stating it, the grids before the entries of bytes.
    pub(crate) fn stated(&self, key: &str) -> Vec<String> {
        let grids = self.grids().into_iter().map(|g| &g.meta.extra);
        let bytes = self.bytes_entries().into_iter().map(|b| b.extra);
        let mut texts: Vec<String> = Vec::new();
        for text in grids.chain(bytes).filter_map(|extra| extra.get(key)) {
            if !texts.contains(text) {
                texts.push(text.clone());
            }
        }
        texts
    }

    /// The entries of bytes, in the file's order.
    pub fn bytes_entries(&self) -> Vec<BytesEntry<'_>> {
        let all = self.storage.bytes();
        self.index
            .bytes
            .iter()
            .map(|b| BytesEntry {
                name: &b.name,
                extra: &b.extra,
                bytes: all.get(b.range.clone()).unwrap_or_default(),
            })
            .collect()
    }
}

/// A grid a cache file holds (`CacheFile::grids`), checked whole when the file was read.
#[derive(Debug, Clone, Copy)]
pub struct GridEntry<'a> {
    index: usize,
    meta: &'a GridMeta,
    bounds: Bounds,
    value_type: ValueType,
    bytes: &'a [u8],
    #[cfg(feature = "archive")]
    encoding: crate::archive::Encoding,
}

impl<'a> GridEntry<'a> {
    /// Its place among the file's grids, which `CacheError::Grid` names.
    pub fn index(&self) -> usize {
        self.index
    }

    /// Its metadata.
    pub fn meta(&self) -> &'a GridMeta {
        self.meta
    }

    /// The bounds the file states for it: the box of the voxels its leaves and tiles cover,
    /// checked against them (docs/formats.md §3.4).
    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    /// The type of its values.
    pub fn value_type(&self) -> ValueType {
        self.value_type
    }

    /// How its leaf values were encoded in the archive the file was read from, the values
    /// now held as that encoding read them back; `Exact` for a grid of a cache file.
    #[cfg(feature = "archive")]
    pub fn encoding(&self) -> crate::archive::Encoding {
        self.encoding
    }

    /// A view of its values of type `T`; another type is refused as `CacheError::Grid` with
    /// `FormatError::WrongValueType`.
    pub fn view<T: Stored>(&self) -> Result<GridView<'a, T>, CacheError> {
        GridView::new(self.bytes).map_err(|error| CacheError::Grid { index: self.index, error })
    }

    /// The bytes thawing it is counted to make (ARCHITECTURE.md §4.7): each leaf its values'
    /// bytes and 1024 more, each tile 256. Its nodes are not counted.
    pub fn thaw_size(&self) -> Result<u64, CacheError> {
        struct Size<'a>(GridEntry<'a>);
        impl ForType for Size<'_> {
            type Out = Result<u64, CacheError>;
            fn run<T: Stored>(self) -> Self::Out {
                let view = self.0.view::<T>()?;
                let values = u64::try_from(LEAF_VOXELS * size_of::<T>()).unwrap_or(u64::MAX);
                let count =
                    |n: usize, each: u64| u64::try_from(n).unwrap_or(u64::MAX).saturating_mul(each);
                Ok(count(view.leaf_count(), values.saturating_add(THAW_LEAF))
                    .saturating_add(count(view.tile_count(), THAW_TILE)))
            }
        }
        with_type(self.value_type, Size(*self))
    }

    /// It thawed into its topology and a field of the type the file states, refused as
    /// `CacheError::ThawTooLarge` if thawing it is counted (`thaw_size`) to make more than
    /// `limits.bytes` bytes.
    pub fn thaw(&self, limits: &Limits) -> Result<(Topology, AnyField), CacheError> {
        let limit = limits.bytes;
        struct Thaw<'a>(GridEntry<'a>);
        impl ForType for Thaw<'_> {
            type Out = Result<(Topology, AnyField), CacheError>;
            fn run<T: Stored>(self) -> Self::Out {
                let (t, f) = self
                    .0
                    .view::<T>()?
                    .thaw()
                    .map_err(|error| CacheError::Grid { index: self.0.index, error })?;
                Ok((t, f.into()))
            }
        }
        let need = self.thaw_size()?;
        if need > limit {
            return Err(CacheError::ThawTooLarge { index: self.index, need, limit });
        }
        with_type(self.value_type, Thaw(*self))
    }
}
