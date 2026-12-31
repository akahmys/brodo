//! Listing an archive (docs/formats.md §8.7): its grids and entries of bytes, read from its
//! directory and metadata without decompressing a chunk.

use std::collections::BTreeMap;
use std::path::Path;

use super::check::{find, places};
use super::source::{Pieces, Source};
use super::{Encoding, Version};
use crate::Limits;
use crate::cache::KIND_BYTES;
use crate::cache::parse::{decode_bytes_meta, decode_meta, value_type_of, within_blocks};
use crate::error::CacheError;
use crate::field::ValueType;
use crate::meta::{Bounds, GridMeta};

/// What an archive holds, read from its directory and metadata without decompressing a
/// chunk (`list`, docs/formats.md §8.7): its grids and its entries of bytes, each in the
/// file's order.
#[derive(Debug, Clone)]
pub struct Listing {
    version: u32,
    grids: Vec<ListedGrid>,
    bytes: Vec<ListedBytes>,
}

impl Listing {
    /// The archive's format version (docs/formats.md §8, §8.8), to write it back at.
    pub fn version(&self) -> Version {
        Version::read(self.version)
    }

    /// The grids, in the file's order, numbered among themselves as `GridEntry::index`
    /// numbers them: an entry of bytes is not one.
    pub fn grids(&self) -> &[ListedGrid] {
        &self.grids
    }

    /// The grids named `name`, every one in the file's order; none if no grid is.
    pub fn grids_named(&self, name: &str) -> Vec<&ListedGrid> {
        self.grids.iter().filter(|g| g.meta.name == name).collect()
    }

    /// The entries of bytes, in the file's order.
    pub fn bytes_entries(&self) -> &[ListedBytes] {
        &self.bytes
    }
}

/// A grid an archive lists: what its directory entry and metadata state, its values not
/// read. Its region, or the whole grid as the region of its bounds, is read by
/// `read_region` with its `index`.
#[derive(Debug, Clone)]
pub struct ListedGrid {
    index: usize,
    meta: GridMeta,
    bounds: Bounds,
    value_type: ValueType,
    encoding: Encoding,
}

impl ListedGrid {
    /// Its place among the file's grids, as `GridEntry::index` numbers it.
    pub fn index(&self) -> usize {
        self.index
    }

    /// Its metadata.
    pub fn meta(&self) -> &GridMeta {
        &self.meta
    }

    /// The bounds the file states for it, not checked against its leaves and tiles, which
    /// a listing does not read (docs/formats.md §8.7).
    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    /// The type of its values.
    pub fn value_type(&self) -> ValueType {
        self.value_type
    }

    /// How its leaf values are encoded.
    pub fn encoding(&self) -> Encoding {
        self.encoding
    }
}

/// An entry of bytes an archive lists: its name, its free pairs and its length, its bytes
/// not read.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ListedBytes {
    /// Its name.
    pub name: String,
    /// Its free pairs.
    pub extra: BTreeMap<String, String>,
    /// Its length in bytes.
    pub len: u64,
}

/// Lists the archive at `path` as `list_from_bytes` does, reading its header, at version 3
/// its last block, its directory and every entry's metadata and chunk table, and no chunk,
/// of at most `limits.bytes` bytes in all: more is refused by the lengths the archive
/// states, before it is read (ADR-0016, ADR-0036). The padding of a chunk is not checked
/// (docs/formats.md §8.7). A file that cannot be read at an offset, a pipe among them, is
/// refused by the error reading it gives.
pub fn list(path: &Path, limits: &Limits) -> Result<Listing, CacheError> {
    let limit = limits.bytes;
    list_in(&Pieces::open(path, limit)?)
}

/// Checks an archive's structure and every entry's metadata as docs/formats.md §8.7
/// states and lists its grids and entries of bytes, decompressing no chunk: a file whose
/// chunks a whole read refuses may be listed. Of several broken rules, which is named is
/// not promised.
pub fn list_from_bytes(bytes: &[u8]) -> Result<Listing, CacheError> {
    list_in(&bytes)
}

/// The listing of the archive `all` holds.
fn list_in<S: Source + ?Sized>(all: &S) -> Result<Listing, CacheError> {
    let mut listing =
        Listing { version: places(all)?.version, grids: Vec::new(), bytes: Vec::new() };
    for g in &find(all)? {
        if g.kind == KIND_BYTES {
            let (name, len, extra) = decode_bytes_meta(g.meta)?;
            within_blocks(len, g.grid_blocks)?;
            listing.bytes.push(ListedBytes { name, extra, len });
            continue;
        }
        let index = listing.grids.len();
        let (meta, bounds) = decode_meta(g.meta)?;
        let value_type = value_type_of(g.value_type, index)?;
        let encoding = g.encoding();
        listing.grids.push(ListedGrid { index, meta, bounds, value_type, encoding });
    }
    Ok(listing)
}
