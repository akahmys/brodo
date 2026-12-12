//! Writing cache files (ARCHITECTURE.md §4.7, docs/formats.md §3): each entry's metadata
//! encoded, the header and directory first, every grid's buffer on a 32-byte boundary, to
//! bytes or a path replaced whole.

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

/// The bytes of a cache file holding `entries`, in order.
pub fn to_bytes(entries: &[CacheEntry]) -> Result<Vec<u8>, CacheError> {
    let mut sink = Sink::begin(std::io::Cursor::new(Vec::new()), top(entries.len())?)?;
    for e in entries {
        push_to(&mut sink, e)?;
    }
    Ok(sink.end()?.into_inner())
}

/// An entry as the cache file places it: its metadata's length in bytes, its payload's in
/// blocks, its value type and its kind.
pub(crate) struct Part {
    pub(crate) meta_len: usize,
    pub(crate) grid_blocks: usize,
    pub(crate) value_type: u32,
    pub(crate) kind: u32,
}

/// The header and directory of a cache file of `parts`, and the block each payload starts
/// at; each metadata starts at the block after the part before it.
#[cfg(feature = "archive")]
pub(crate) fn head(parts: &[Part]) -> Result<(Vec<u8>, Vec<usize>), CacheError> {
    let mut head = Vec::new();
    for x in [MAGIC, VERSION, u32_of(parts.len())?, 0, 0, 0, 0, 0] {
        put_u32(&mut head, x);
    }
    let mut at = 1 + parts.len();
    let mut places = Vec::new();
    for p in parts {
        let (meta_at, grid_at) = (at, at + p.meta_len.div_ceil(BLOCK));
        at = grid_at + p.grid_blocks;
        for x in [
            u32_of(meta_at)?,
            u32_of(p.meta_len)?,
            u32_of(grid_at)?,
            u32_of(p.grid_blocks)?,
            p.value_type,
            p.kind,
            0,
            0,
        ] {
            put_u32(&mut head, x);
        }
        places.push(grid_at);
    }
    u32_of(at)?;
    Ok((head, places))
}

/// A cache file's header for `count` entries.
fn top(count: usize) -> Result<[u32; 8], CacheError> {
    Ok([MAGIC, VERSION, u32_of(count)?, 0, 0, 0, 0, 0])
}

/// A file being written entry by entry to `out`: its header and a directory of zeros for
/// the entries stated, then each entry as it comes, the directory written last.
#[derive(Debug)]
pub(crate) struct Sink<W> {
    out: W,
    /// The entries the directory has room for.
    stated: usize,
    /// The directory's entries of the entries written.
    directory: Vec<u8>,
    /// The entries written.
    written: usize,
    /// The block the next entry starts at.
    pub(crate) at: usize,
    /// Whether writing to `out` has failed.
    failed: bool,
}

impl<W: std::io::Write + std::io::Seek> Sink<W> {
    /// Writes `header` and a directory of zeros for the entries it counts, its third word.
    pub(crate) fn begin(mut out: W, header: [u32; 8]) -> Result<Self, CacheError> {
        let [_, _, count, ..] = header;
        let stated = usize::try_from(count).map_err(|_| CacheError::TooLarge)?;
        let mut words = Vec::new();
        for x in header {
            put_u32(&mut words, x);
        }
        out.write_all(&words)?;
        let zeros = u64::try_from(stated.checked_mul(BLOCK).ok_or(CacheError::TooLarge)?)
            .map_err(|_| CacheError::TooLarge)?;
        std::io::copy(&mut std::io::Read::take(std::io::repeat(0), zeros), &mut out)?;
        let at = stated.checked_add(1).ok_or(CacheError::TooLarge)?;
        Ok(Self { out, stated, directory: Vec::new(), written: 0, at, failed: false })
    }

    /// The place the next entry takes, refused once writing has failed or every entry
    /// stated is written.
    pub(crate) fn next(&self) -> Result<usize, CacheError> {
        if self.failed {
            return Err(CacheError::WriterFailed);
        }
        if self.written == self.stated {
            let written = self.stated.saturating_add(1);
            return Err(CacheError::EntryCount { stated: self.stated, written });
        }
        Ok(self.written)
    }

    /// Writes an entry by `write`, its directory entry `row` and the block after it `end`:
    /// an error from `out` fails the sink.
    pub(crate) fn put(
        &mut self,
        row: [u32; 8],
        end: usize,
        write: impl FnOnce(&mut W) -> std::io::Result<()>,
    ) -> Result<(), CacheError> {
        if let Err(e) = write(&mut self.out) {
            self.failed = true;
            return Err(e.into());
        }
        for x in row {
            put_u32(&mut self.directory, x);
        }
        self.written += 1;
        self.at = end;
        Ok(())
    }

    /// Writes the directory over its zeros and gives `out`, refused once writing has
    /// failed or short of the entries stated.
    pub(crate) fn end(mut self) -> Result<W, CacheError> {
        if self.failed {
            return Err(CacheError::WriterFailed);
        }
        if self.written != self.stated {
            return Err(CacheError::EntryCount { stated: self.stated, written: self.written });
        }
        self.out.seek(std::io::SeekFrom::Start(32))?;
        self.out.write_all(&self.directory)?;
        Ok(self.out)
    }
}

/// Writes zeros to `out`, `n` of them.
pub(crate) fn zeros(out: &mut impl std::io::Write, n: usize) -> std::io::Result<()> {
    let n = u64::try_from(n).map_err(std::io::Error::other)?;
    std::io::copy(&mut std::io::Read::take(std::io::repeat(0), n), out).map(drop)
}

/// Writes `e` as the next entry of `sink`: its metadata, at the block the part before it
/// ends at, then its payload at the next block.
fn push_to<W: std::io::Write + std::io::Seek>(
    sink: &mut Sink<W>,
    e: &CacheEntry,
) -> Result<(), CacheError> {
    sink.next()?;
    let (meta, p) = e.part()?;
    let meta_at = sink.at;
    let grid_at = meta_at + p.meta_len.div_ceil(BLOCK);
    let end = grid_at.checked_add(p.grid_blocks).ok_or(CacheError::TooLarge)?;
    u32_of(end)?;
    let row = [
        u32_of(meta_at)?,
        u32_of(p.meta_len)?,
        u32_of(grid_at)?,
        u32_of(p.grid_blocks)?,
        p.value_type,
        p.kind,
        0,
        0,
    ];
    let pad = (grid_at - meta_at) * BLOCK - meta.len();
    sink.put(row, end, |out| {
        out.write_all(&meta)?;
        zeros(out, pad)?;
        e.write_payload(out).map(drop)
    })
}

/// A cache file being written at a path entry by entry, each entry's memory needed only
/// while it is written: made for a count of entries, given each in turn by
/// `push`, and ended by `finish`, which replaces the file at the path whole as `write`
/// does. Its bytes are those `to_bytes` gives for the same entries.
///
/// The entries go to a hidden file beside the path as they come. A writer dropped
/// unfinished, or whose `finish` is refused, removes it and leaves the old file.
#[derive(Debug)]
pub struct Writer {
    sink: Sink<std::io::BufWriter<std::fs::File>>,
    file: Hidden,
}

impl Writer {
    /// Begins a cache file at `path` for `count` entries: its hidden file made new, its
    /// header and a directory of zeros written.
    pub fn create(path: &Path, count: usize) -> Result<Self, CacheError> {
        let (file, out) = Hidden::create(path)?;
        Ok(Self { sink: Sink::begin(out, top(count)?)?, file })
    }

    /// Writes `entry` as the next entry. An entry refused for itself, too large for the
    /// format's fields, is not written, and the writer goes on; one past the count stated
    /// is refused, `EntryCount`; after an error writing, every call is refused,
    /// `WriterFailed`.
    pub fn push(&mut self, entry: &CacheEntry) -> Result<(), CacheError> {
        push_to(&mut self.sink, entry)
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

/// The cache files this process has begun to write, numbering their hidden files.
static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Writes a cache file holding `entries`. The bytes go to a hidden file beside `path`,
/// `.<name>.<process id>.<n>.tmp`, n counting the process's writes so that two at once do
/// not share it, made new, flushed to the disk and then renamed over `path`: a reader,
/// a process mapping the old file among them, sees the old file or the new one whole, and a
/// write that fails leaves the old one. The directory must be writable; a process killed
/// while writing may leave the hidden file behind.
pub fn write(path: &Path, entries: &[CacheEntry]) -> Result<(), CacheError> {
    let mut w = Writer::create(path, entries.len())?;
    for e in entries {
        w.push(e)?;
    }
    w.finish()
}

/// A hidden file beside a path, being written to replace it as `write` states: removed
/// when dropped unless renamed over the path.
#[derive(Debug)]
pub(crate) struct Hidden {
    temp: std::path::PathBuf,
    path: std::path::PathBuf,
    renamed: bool,
}

impl Hidden {
    /// Makes the hidden file for `path` new, and gives it with a buffer to write it by.
    pub(crate) fn create(
        path: &Path,
    ) -> std::io::Result<(Self, std::io::BufWriter<std::fs::File>)> {
        let name = path.file_name().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "the path names no file")
        })?;
        let mut hidden = std::ffi::OsString::from(".");
        hidden.push(name);
        let n = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        hidden.push(format!(".{}.{n}.tmp", std::process::id()));
        let temp = path.with_file_name(hidden);
        let made = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        let file = Self { temp, path: path.to_path_buf(), renamed: false };
        Ok((file, std::io::BufWriter::new(made)))
    }

    /// Flushes `out`, the hidden file, to the disk, closes it and renames it over the path.
    pub(crate) fn commit(
        mut self,
        mut out: std::io::BufWriter<std::fs::File>,
    ) -> std::io::Result<()> {
        use std::io::Write;
        out.flush()?;
        out.get_ref().sync_all()?;
        drop(out);
        std::fs::rename(&self.temp, &self.path)?;
        self.renamed = true;
        Ok(())
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        if !self.renamed {
            // The hidden file may hold part of the bytes; the old file is untouched.
            let _ignored = std::fs::remove_file(&self.temp);
        }
    }
}

/// Writes the bytes `emit` gives to a hidden file beside `path` and renames it over
/// `path`, as `write` states.
#[cfg(any(feature = "slice-png", feature = "vdb", feature = "vtk"))]
pub(crate) fn replace<E: From<std::io::Error>>(
    path: &Path,
    emit: impl FnOnce(&mut std::io::BufWriter<std::fs::File>) -> Result<(), E>,
) -> Result<(), E> {
    let (file, mut out) = Hidden::create(path)?;
    emit(&mut out)?;
    file.commit(out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sink that takes `room` bytes, then fails every write; it seeks nowhere.
    struct Full {
        room: usize,
    }

    impl std::io::Write for Full {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if self.room < buf.len() {
                return Err(std::io::ErrorKind::StorageFull.into());
            }
            self.room -= buf.len();
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl std::io::Seek for Full {
        fn seek(&mut self, _: std::io::SeekFrom) -> std::io::Result<u64> {
            Ok(0)
        }
    }

    /// `Writer`'s promise, held by the sink it writes through: an entry whose writing
    /// fails fails the writer, which refuses every later entry and its end.
    #[test]
    fn a_sink_whose_writing_failed_writes_no_more() {
        let e = CacheEntry::bytes("b", BTreeMap::new(), vec![1; 64]).unwrap();
        let mut sink = Sink::begin(Full { room: 3 * BLOCK }, top(2).unwrap()).unwrap();
        assert!(matches!(push_to(&mut sink, &e), Err(CacheError::Io(_))));
        assert!(matches!(push_to(&mut sink, &e), Err(CacheError::WriterFailed)));
        assert!(matches!(sink.end(), Err(CacheError::WriterFailed)));
        let mut sink = Sink::begin(Full { room: 6 * BLOCK }, top(1).unwrap()).unwrap();
        push_to(&mut sink, &e).unwrap();
        assert!(sink.end().is_ok());
    }
}
