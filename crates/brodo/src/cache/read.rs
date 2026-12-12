//! Reading cache files (ARCHITECTURE.md §4.7, docs/formats.md §3): the bytes checked whole
//! before an answer, the directory indexed, each grid's metadata decoded and its buffer
//! checked, from bytes or a path read within a limit.

use super::*;

/// Reads bytes in order, refusing to read past their end.
pub(crate) struct Cursor<'a> {
    pub(crate) rest: &'a [u8],
    pub(crate) what: &'static str,
}

impl<'a> Cursor<'a> {
    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], CacheError> {
        let (a, b) = self.rest.split_at_checked(n).ok_or(CacheError::Truncated(self.what))?;
        self.rest = b;
        Ok(a)
    }

    fn word(&mut self) -> Result<[u8; 4], CacheError> {
        <[u8; 4]>::try_from(self.take(4)?).map_err(|_| CacheError::Truncated(self.what))
    }

    pub(crate) fn u32(&mut self) -> Result<u32, CacheError> {
        Ok(u32::from_le_bytes(self.word()?))
    }

    fn i32(&mut self) -> Result<i32, CacheError> {
        Ok(i32::from_le_bytes(self.word()?))
    }

    fn f64(&mut self) -> Result<f64, CacheError> {
        let b = <[u8; 8]>::try_from(self.take(8)?).map_err(|_| CacheError::Truncated(self.what))?;
        Ok(f64::from_le_bytes(b))
    }

    fn string(&mut self) -> Result<String, CacheError> {
        let len = usize::try_from(self.u32()?).map_err(|_| CacheError::Truncated(self.what))?;
        let bytes = self.take(len)?;
        self.take(len.next_multiple_of(4) - len)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| CacheError::BadText(self.what))
    }
}

pub(crate) fn decode_meta(bytes: &[u8]) -> Result<(GridMeta, Bounds), CacheError> {
    let mut c = Cursor { rest: bytes, what: "metadata" };
    let (name, unit) = (c.string()?, c.string()?);
    let mut floats = [0.0; 15];
    for x in &mut floats {
        *x = c.f64()?;
    }
    let [v0, v1, v2, t @ ..] = floats;
    let [a0, a1, a2, a3, b0, b1, b2, b3, d0, d1, d2, d3] = t;
    let kind = c.u32()?;
    let mut corners = [0_i32; 6];
    for x in &mut corners {
        *x = c.i32()?;
    }
    let [x0, y0, z0, x1, y1, z1] = corners;
    let bounds = match kind {
        0 => Bounds::Empty,
        1 if x0 <= x1 && y0 <= y1 && z0 <= z1 => {
            Bounds::Box { min: [x0, y0, z0], max: [x1, y1, z1] }
        }
        _ => return Err(CacheError::Inconsistent("bounds")),
    };
    let mut extra = std::collections::BTreeMap::new();
    for _ in 0..c.u32()? {
        let (k, v) = (c.string()?, c.string()?);
        if extra.insert(k, v).is_some() {
            return Err(CacheError::Inconsistent("metadata's keys"));
        }
    }
    if !c.rest.is_empty() {
        return Err(CacheError::Inconsistent("metadata"));
    }
    let meta = GridMeta {
        name,
        voxel_size: [v0, v1, v2],
        unit,
        transform: [[a0, a1, a2, a3], [b0, b1, b2, b3], [d0, d1, d2, d3]],
        extra,
    };
    // Only the bytes brodo writes for what was read: string padding and an empty box's
    // corners zero, keys in order.
    if encode_meta(&meta, bounds)? != bytes {
        return Err(CacheError::Inconsistent("metadata"));
    }
    meta.check()?;
    Ok((meta, bounds))
}

/// Checks a grid's frozen buffer with the type its directory names: the bounds its leaves
/// and tiles cover.
fn check_grid(bytes: &[u8], value_type: ValueType) -> Result<Bounds, FormatError> {
    struct Check<'a>(&'a [u8]);
    impl ForType for Check<'_> {
        type Out = Result<Bounds, FormatError>;
        fn run<T: Stored>(self) -> Self::Out {
            GridView::<T>::new(self.0)?.bounds()
        }
    }
    with_type(value_type, Check(bytes))
}

/// A range of `len` bytes from block `at`, which must be byte `expected`, where the writer
/// puts it, and end within `total`.
pub(crate) fn range(
    at: u32,
    len: usize,
    expected: usize,
    total: usize,
    what: &'static str,
) -> Result<std::ops::Range<usize>, CacheError> {
    let start = usize::try_from(at)
        .ok()
        .and_then(|a| a.checked_mul(BLOCK))
        .ok_or(CacheError::Inconsistent(what))?;
    let end = start.checked_add(len).ok_or(CacheError::Inconsistent(what))?;
    if start != expected {
        return Err(CacheError::Inconsistent(what));
    }
    if end > total {
        return Err(CacheError::Truncated(what));
    }
    Ok(start..end)
}

/// Reads a header's first two words, refusing any but `magic` and `version`.
pub(crate) fn magic_and_version(
    c: &mut Cursor<'_>,
    magic: u32,
    version: u32,
) -> Result<(), CacheError> {
    let found = c.u32()?;
    if found != magic {
        return Err(CacheError::BadMagic(found));
    }
    let found = c.u32()?;
    if found != version {
        return Err(CacheError::UnsupportedVersion(found));
    }
    Ok(())
}

/// Reads the header block: the magic number, a format version this build reads, and unused
/// words of zero. Returns the entry count.
fn header(c: &mut Cursor<'_>) -> Result<u32, CacheError> {
    magic_and_version(c, MAGIC, VERSION)?;
    let count = c.u32()?;
    if !zero(c.take(BLOCK - 12)?) {
        return Err(CacheError::Inconsistent("header"));
    }
    Ok(count)
}

/// An entry of bytes' metadata: its name, its byte length and its free pairs, in the bytes
/// brodo writes for them.
pub(crate) fn decode_bytes_meta(
    bytes: &[u8],
) -> Result<(String, u64, BTreeMap<String, String>), CacheError> {
    let mut c = Cursor { rest: bytes, what: "metadata" };
    let name = c.string()?;
    let len = <[u8; 8]>::try_from(c.take(8)?).map_err(|_| CacheError::Truncated("metadata"))?;
    let len = u64::from_le_bytes(len);
    let mut extra = BTreeMap::new();
    for _ in 0..c.u32()? {
        let (k, v) = (c.string()?, c.string()?);
        if extra.insert(k, v).is_some() {
            return Err(CacheError::Inconsistent("metadata's keys"));
        }
    }
    let len_usize = usize::try_from(len).map_err(|_| CacheError::TooLarge)?;
    if !c.rest.is_empty() || encode_bytes_meta(&name, len_usize, &extra)? != bytes {
        return Err(CacheError::Inconsistent("metadata"));
    }
    Ok((name, len, extra))
}

/// Checks a cache file's bytes whole: header, directory, every entry's metadata and
/// payload, each where the writer puts it, with no gap, padding of zeros, and nothing after
/// the last (ADR-0016, docs/formats.md §3.4). The bytes start on a 32-byte
/// boundary.
pub(crate) fn index(all: &[u8]) -> Result<Index, CacheError> {
    if all.as_ptr().align_offset(BLOCK) != 0 {
        return Err(CacheError::Inconsistent("alignment"));
    }
    let mut c = Cursor { rest: all, what: "header" };
    let count = header(&mut c)?;
    c.what = "directory";
    let mut after = usize::try_from(count)
        .ok()
        .and_then(|n| n.checked_add(1))
        .and_then(|n| n.checked_mul(BLOCK))
        .ok_or(CacheError::Truncated("directory"))?;
    let mut index = Index { version: VERSION, grids: Vec::new(), bytes: Vec::new() };
    for _ in 0..count {
        let [meta_at, meta_len, at, blocks, value_type, kind, r1, r2] = [(); 8].map(|()| c.u32());
        let kind = kind?;
        let kind_ok = kind == KIND_GRID || kind == KIND_BYTES;
        if [r1?, r2?] != [0; 2] || !kind_ok {
            return Err(CacheError::Inconsistent("directory"));
        }
        let meta_len =
            usize::try_from(meta_len?).map_err(|_| CacheError::Inconsistent("directory"))?;
        let meta = range(meta_at?, meta_len, after, all.len(), "metadata")?;
        let len = usize::try_from(blocks?)
            .ok()
            .and_then(|b| b.checked_mul(BLOCK))
            .ok_or(CacheError::Inconsistent("directory"))?;
        let payload = range(at?, len, meta.end.next_multiple_of(BLOCK), all.len(), "grid")?;
        if !zero(all.get(meta.end..payload.start).ok_or(CacheError::Truncated("metadata"))?) {
            return Err(CacheError::Inconsistent("padding"));
        }
        let meta = all.get(meta).ok_or(CacheError::Truncated("metadata"))?;
        after = payload.end;
        if kind == KIND_BYTES {
            index.bytes.push(bytes_entry(all, meta, payload, value_type?)?);
            continue;
        }
        let number = index.grids.len();
        index.grids.push(grid_entry(all, meta, payload, value_type?, number)?);
    }
    if after != all.len() {
        return Err(CacheError::Inconsistent("end"));
    }
    Ok(index)
}

/// The value type `code` names, or the refusal naming grid `index` among the grids.
pub(crate) fn value_type_of(code: u32, index: usize) -> Result<ValueType, CacheError> {
    ValueType::from_code(code)
        .ok_or(CacheError::Grid { index, error: FormatError::UnknownValueType(code) })
}

/// The grid at `payload`, numbered `index` among the file's grids, its metadata `meta`,
/// checked as docs/formats.md §3.4 states, its bounds those its leaves and tiles cover.
fn grid_entry(
    all: &[u8],
    meta: &[u8],
    payload: std::ops::Range<usize>,
    value_type: u32,
    index: usize,
) -> Result<Entry, CacheError> {
    let (meta, bounds) = decode_meta(meta)?;
    let grid = all.get(payload.clone()).ok_or(CacheError::Truncated("grid"))?;
    let refused = |error| CacheError::Grid { index, error };
    let value_type = value_type_of(value_type, index)?;
    let found = check_grid(grid, value_type).map_err(refused)?;
    if found != bounds {
        return Err(CacheError::Inconsistent("bounds"));
    }
    Ok(Entry {
        meta,
        bounds,
        value_type,
        grid: payload,
        #[cfg(feature = "archive")]
        encoding: crate::archive::Encoding::Exact,
    })
}

/// An entry of bytes at `payload`, checked as docs/formats.md §3.4, rule 7, states.
fn bytes_entry(
    all: &[u8],
    meta: &[u8],
    payload: std::ops::Range<usize>,
    value_type: u32,
) -> Result<BytesIndex, CacheError> {
    let (name, len, extra) = decode_bytes_meta(meta)?;
    if value_type != 0 {
        return Err(CacheError::Inconsistent("entry of bytes"));
    }
    let len = within_blocks(len, payload.len() / BLOCK)?;
    let end = payload.start + len;
    if !zero(all.get(end..payload.end).ok_or(CacheError::Truncated("entry of bytes"))?) {
        return Err(CacheError::Inconsistent("padding"));
    }
    Ok(BytesIndex { name, extra, range: payload.start..end })
}

/// An entry of bytes' length `len`, refused unless it lies within the last of its payload's
/// `blocks` blocks (docs/formats.md §3.4, rule 7).
pub(crate) fn within_blocks(len: u64, blocks: usize) -> Result<usize, CacheError> {
    let len = usize::try_from(len).map_err(|_| CacheError::TooLarge)?;
    let room = blocks.checked_mul(BLOCK).ok_or(CacheError::TooLarge)?;
    if len > room || room - len >= BLOCK {
        return Err(CacheError::Inconsistent("entry of bytes"));
    }
    Ok(len)
}

pub(crate) fn zero(bytes: &[u8]) -> bool {
    bytes.iter().all(|b| *b == 0)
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
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
    let read = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if read > limit {
        return Err(too_large(read, limit));
    }
    Ok(bytes)
}

/// The length rule every reader of a cache file holds before it reads one: whole blocks,
/// and at least the header's (docs/formats.md §3.4 rules 1 and 2). `CacheFile::map` holds
/// it before mapping, so that a file of no bytes is refused as the others refuse it rather
/// than by the mapping.
pub(crate) fn whole_blocks(length: u64) -> Result<(), CacheError> {
    if !length.is_multiple_of(BLOCK as u64) {
        return Err(CacheError::Inconsistent("length"));
    }
    if length == 0 {
        return Err(CacheError::Truncated("header"));
    }
    Ok(())
}

/// Reads `source` to its end into `blocks`, from their start, growing them as it needs, a
/// block at least: the bytes read. A read interrupted is tried again.
fn fill(source: &mut impl Read, blocks: &mut Vec<Block>) -> std::io::Result<usize> {
    let mut filled = 0_usize;
    loop {
        if filled == blocks.len() * BLOCK {
            blocks.resize((blocks.len() * 2).max(1), Block::new_zeroed());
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

/// Reads and checks a cache file of at most `limit` bytes; a longer one is refused by
/// its length before any of it is read, and by the bytes read where its length says
/// less than it holds, as a device's, a pipe's or a growing file's can: no more than
/// `limit` + 1 bytes are read (ADR-0036). A read interrupted is tried again; another
/// error ends it as `CacheError::Io`. The bytes are checked as `from_bytes` checks them;
/// of several broken rules, which is named is not promised.
pub fn read(path: &Path, limit: u64) -> Result<CacheFile, CacheError> {
    let file = std::fs::File::open(path)?;
    let length = file.metadata()?.len();
    if length > limit {
        return Err(CacheError::FileTooLarge { length, limit });
    }
    // Read into aligned blocks, so that the file is held once, not copied to align it:
    // room for the length it reports and a block more, grown should it hold more, as a
    // device, a pipe or a growing file may, up to the limit and one byte.
    let room = usize::try_from(length).unwrap_or(0).div_ceil(BLOCK) + 1;
    let mut blocks = vec![Block::new_zeroed(); room];
    let filled = fill(&mut file.take(limit.saturating_add(1)), &mut blocks)?;
    let read = u64::try_from(filled).unwrap_or(u64::MAX);
    if read > limit {
        return Err(CacheError::FileTooLarge { length: read, limit });
    }
    whole_blocks(read)?;
    blocks.truncate(filled / BLOCK);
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
mod tests {
    use super::*;

    /// A source that gives `parts` in turn, each bytes or an error of a kind, then its end.
    struct Parts(Vec<Result<Vec<u8>, std::io::ErrorKind>>);

    impl Read for Parts {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.0.is_empty() {
                return Ok(0);
            }
            match self.0.remove(0) {
                Ok(b) => {
                    buf[..b.len()].copy_from_slice(&b);
                    Ok(b.len())
                }
                Err(kind) => Err(kind.into()),
            }
        }
    }

    /// `read`'s promise, held through the loop it reads with: a read
    /// interrupted is tried again, another error ends it.
    #[test]
    fn a_read_interrupted_is_tried_again_and_another_error_ends_it() {
        use std::io::ErrorKind::{Interrupted, Other};
        let mut blocks = vec![Block::new_zeroed(); 1];
        let mut source = Parts(vec![Ok(vec![1; 16]), Err(Interrupted), Ok(vec![2; 16])]);
        assert_eq!(fill(&mut source, &mut blocks).unwrap(), 32);
        assert_eq!(&blocks.as_bytes()[..32], [[1; 16], [2; 16]].concat());
        let mut source = Parts(vec![Ok(vec![1; 16]), Err(Other), Ok(vec![2; 16])]);
        assert_eq!(fill(&mut source, &mut blocks).map_err(|e| e.kind()), Err(Other));
    }
}
