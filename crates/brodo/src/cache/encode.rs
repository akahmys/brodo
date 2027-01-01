//! A cache file's bytes made (docs/formats.md §3): each entry's metadata, the header, and,
//! for an archive read back as a cache file, its directory.

use super::*;

/// An entry of bytes' metadata as stored: its name, its byte length, its free pairs.
pub(crate) fn encode_bytes_meta(
    name: &str,
    len: usize,
    extra: &BTreeMap<String, String>,
) -> Result<Vec<u8>, CacheError> {
    let mut out = Vec::new();
    put_str(&mut out, name)?;
    out.extend_from_slice(&u64::try_from(len).map_err(|_| CacheError::TooLarge)?.to_le_bytes());
    put_pairs(&mut out, extra)?;
    Ok(out)
}

fn put_pairs(out: &mut Vec<u8>, extra: &BTreeMap<String, String>) -> Result<(), CacheError> {
    put_u32(out, u32_of(extra.len())?);
    for (k, v) in extra {
        put_str(out, k)?;
        put_str(out, v)?;
    }
    Ok(())
}

pub(crate) fn u32_of(n: usize) -> Result<u32, CacheError> {
    u32::try_from(n).map_err(|_| CacheError::TooLarge)
}

pub(crate) fn put_u32(out: &mut Vec<u8>, x: u32) {
    out.extend_from_slice(&x.to_le_bytes());
}

fn put_str(out: &mut Vec<u8>, s: &str) -> Result<(), CacheError> {
    put_u32(out, u32_of(s.len())?);
    out.extend_from_slice(s.as_bytes());
    out.resize(out.len().next_multiple_of(4), 0);
    Ok(())
}

/// A grid's metadata and bounds, as stored.
pub(crate) fn encode_meta(m: &GridMeta, b: Bounds) -> Result<Vec<u8>, CacheError> {
    let mut out = Vec::new();
    put_str(&mut out, &m.name)?;
    put_str(&mut out, &m.unit)?;
    for x in m.voxel_size.iter().chain(m.transform.iter().flatten()) {
        out.extend_from_slice(&x.to_le_bytes());
    }
    let (kind, corners) = match b {
        Bounds::Empty => (0, [[0; 3]; 2]),
        Bounds::Box { min, max } => (1, [min, max]),
    };
    put_u32(&mut out, kind);
    for c in corners.iter().flatten() {
        out.extend_from_slice(&c.to_le_bytes());
    }
    put_pairs(&mut out, &m.extra)?;
    Ok(out)
}

/// An entry as the cache file places it: its metadata's length in bytes, its payload's in
/// blocks, its value type and its kind.
pub(crate) struct Part {
    pub(crate) meta_len: usize,
    pub(crate) grid_blocks: usize,
    pub(crate) value_type: u32,
    pub(crate) kind: u32,
}

/// The directory's row for the entry `p`, its metadata at block `meta_at` and its payload at
/// block `grid_at`.
pub(super) fn row(p: &Part, meta_at: usize, grid_at: usize) -> Result<[u32; 8], CacheError> {
    let (meta_at, grid_at) = (u32_of(meta_at)?, u32_of(grid_at)?);
    let (meta_len, blocks) = (u32_of(p.meta_len)?, u32_of(p.grid_blocks)?);
    Ok([meta_at, meta_len, grid_at, blocks, p.value_type, p.kind, 0, 0])
}

/// A cache file's header, its directory with its last block, and where each payload starts.
#[cfg(feature = "archive")]
pub(crate) type Head = (Vec<u8>, Vec<u8>, Vec<usize>);

/// The header of a cache file of `parts` at version 3, its directory and last block, and
/// the block each payload starts at; each metadata starts at the block after the part
/// before it, the first at block 1.
#[cfg(feature = "archive")]
pub(crate) fn head(parts: &[Part]) -> Result<Head, CacheError> {
    let mut head = Vec::new();
    for x in [MAGIC, VERSION, 0, 0, 0, 0, 0, 0] {
        put_u32(&mut head, x);
    }
    let mut tail = Vec::new();
    let mut at = 1;
    let mut places = Vec::new();
    for p in parts {
        let (meta_at, grid_at) = (at, at + p.meta_len.div_ceil(BLOCK));
        at = grid_at + p.grid_blocks;
        for x in row(p, meta_at, grid_at)? {
            put_u32(&mut tail, x);
        }
        places.push(grid_at);
    }
    for x in [u32_of(parts.len())?, 0, 0, 0, 0, 0, 0, 0] {
        put_u32(&mut tail, x);
    }
    Ok((head, tail, places))
}

/// A cache file's header at `version`, for version 2 stating `count` entries.
pub(super) fn top(version: Version, count: usize) -> Result<[u32; 8], CacheError> {
    Ok(match version {
        Version::Two => [MAGIC, VERSION_2, u32_of(count)?, 0, 0, 0, 0, 0],
        Version::Three => [MAGIC, VERSION, 0, 0, 0, 0, 0, 0],
    })
}
