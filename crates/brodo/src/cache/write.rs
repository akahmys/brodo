//! Writing cache files (ARCHITECTURE.md §4.7, docs/formats.md §3): each entry's metadata
//! encoded, every grid's buffer on a 32-byte boundary, the header first and, for version 3,
//! the directory and the count last, to bytes, a path replaced whole, or any `Write`.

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

/// A cache file's format version (docs/formats.md §3, ADR-0067).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Version {
    /// Version 2, its directory first (§3.5): written only by `to_bytes` and `write`, which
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

/// How a cache file is written (ADR-0035): its version, 3 by `Default`.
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

/// The bytes of a cache file holding `entries`, in order, written by `options`.
pub fn to_bytes(entries: &[CacheEntry], options: &WriteOptions) -> Result<Vec<u8>, CacheError> {
    let out = std::io::Cursor::new(Vec::new());
    Ok(whole(out, entries, options.version)?.into_inner())
}

/// Writes a cache file of `entries` to `out` at `version`: version 2 seeks back to write
/// its directory, version 3 writes it last.
fn whole<W: std::io::Write + std::io::Seek>(
    out: W,
    entries: &[CacheEntry],
    version: Version,
) -> Result<W, CacheError> {
    let first = match version {
        Version::Two => entries.len(),
        Version::Three => 0,
    };
    let mut sink = Sink::begin(out, top(version, first)?, first)?;
    for e in entries {
        push_to(&mut sink, e)?;
    }
    match version {
        Version::Two => sink.end_first(),
        Version::Three => sink.end(),
    }
}

/// An entry as the cache file places it: its metadata's length in bytes, its payload's in
/// blocks, its value type and its kind.
pub(crate) struct Part {
    pub(crate) meta_len: usize,
    pub(crate) grid_blocks: usize,
    pub(crate) value_type: u32,
    pub(crate) kind: u32,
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
fn top(version: Version, count: usize) -> Result<[u32; 8], CacheError> {
    Ok(match version {
        Version::Two => [MAGIC, VERSION_2, u32_of(count)?, 0, 0, 0, 0, 0],
        Version::Three => [MAGIC, VERSION, 0, 0, 0, 0, 0, 0],
    })
}

/// A file being written entry by entry to `out`: its header, then, for version 2, a
/// directory of zeros for the entries it states, then each entry as it comes; the
/// directory is written last, after them or, for version 2, over its zeros.
#[derive(Debug)]
pub(crate) struct Sink<W> {
    out: W,
    /// The directory's entries of the entries written.
    directory: Vec<u8>,
    /// The entries written.
    written: usize,
    /// The block the next entry starts at.
    pub(crate) at: usize,
    /// Whether writing to `out` has failed.
    failed: bool,
    /// Whether the directory follows the entries, version 3's, its room before them none.
    last: bool,
}

impl<W: std::io::Write> Sink<W> {
    /// Writes `header` and `room` blocks of zeros, version 2's directory.
    pub(crate) fn begin(mut out: W, header: [u32; 8], room: usize) -> Result<Self, CacheError> {
        let mut words = Vec::new();
        for x in header {
            put_u32(&mut words, x);
        }
        out.write_all(&words)?;
        zeros(&mut out, room.checked_mul(BLOCK).ok_or(CacheError::TooLarge)?)?;
        let at = room.checked_add(1).ok_or(CacheError::TooLarge)?;
        Ok(Self { out, directory: Vec::new(), written: 0, at, failed: false, last: room == 0 })
    }

    /// The place the next entry takes, refused once writing has failed.
    pub(crate) fn next(&self) -> Result<usize, CacheError> {
        if self.failed {
            return Err(CacheError::WriterFailed);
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
        if self.last {
            // The last block's place, past this entry and the directory, is a block number
            // too: an entry leaving it none is refused before it is written, not at the end.
            let directory = self.written.checked_add(1).ok_or(CacheError::TooLarge)?;
            u32_of(end.checked_add(directory).ok_or(CacheError::TooLarge)?)?;
        }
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

    /// Writes the directory and the last block holding the count, version 3's, and gives
    /// `out`, refused once writing has failed.
    pub(crate) fn end(mut self) -> Result<W, CacheError> {
        if self.failed {
            return Err(CacheError::WriterFailed);
        }
        // The last block's place, past the directory, is a block number as the others are.
        u32_of(self.at.checked_add(self.written).ok_or(CacheError::TooLarge)?)?;
        let mut last = Vec::new();
        for x in [u32_of(self.written)?, 0, 0, 0, 0, 0, 0, 0] {
            put_u32(&mut last, x);
        }
        self.out.write_all(&self.directory)?;
        self.out.write_all(&last)?;
        Ok(self.out)
    }
}

impl<W: std::io::Write + std::io::Seek> Sink<W> {
    /// Writes the directory over its zeros after the header, version 2's, and gives `out`.
    pub(crate) fn end_first(mut self) -> Result<W, CacheError> {
        self.out.seek(std::io::SeekFrom::Start(BLOCK as u64))?;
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
fn push_to<W: std::io::Write>(sink: &mut Sink<W>, e: &CacheEntry) -> Result<(), CacheError> {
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

/// A cache file of version 3 written to `out` entry by entry, each part once and in order
/// with no seek, so that `out` may be a pipe (ADR-0067): its header written when it is
/// made, each entry given in turn by `push`, and its directory and the count of entries by
/// `finish`. Its bytes are those `to_bytes` gives for the same entries.
#[derive(Debug)]
pub struct StreamWriter<W: std::io::Write> {
    sink: Sink<W>,
}

impl<W: std::io::Write> StreamWriter<W> {
    /// Begins a cache file on `out`, written by `options`, its header written. Version 2,
    /// whose directory comes first, is refused, `CacheError::Streamed`.
    pub fn new(out: W, options: &WriteOptions) -> Result<Self, CacheError> {
        streamed(options.version)?;
        Ok(Self { sink: Sink::begin(out, top(Version::Three, 0)?, 0)? })
    }

    /// Writes `entry` as the next entry. An entry refused for itself, too large for the
    /// format's fields, is not written, and the writer goes on; after an error writing,
    /// every call is refused, `WriterFailed`.
    pub fn push(&mut self, entry: &CacheEntry) -> Result<(), CacheError> {
        push_to(&mut self.sink, entry)
    }

    /// Writes the directory and the last block, and gives back `out`, unflushed; a writer
    /// whose writing failed is refused, `WriterFailed`.
    pub fn finish(self) -> Result<W, CacheError> {
        self.sink.end()
    }
}

/// Refuses a version a writer taking entries one by one cannot write.
pub(crate) fn streamed(version: Version) -> Result<(), CacheError> {
    match version {
        Version::Two => Err(CacheError::Streamed(VERSION_2)),
        Version::Three => Ok(()),
    }
}

/// A cache file of version 3 being written at a path entry by entry, each entry's memory
/// needed only while it is written: made with no count of entries, given each in turn by
/// `push`, and ended by `finish`, which replaces the file at the path whole as `write`
/// does. Its bytes are those `to_bytes` gives for the same entries.
///
/// The entries go to a hidden file beside the path as they come. A writer dropped
/// unfinished, or whose `finish` is refused, removes it and leaves the old file.
#[derive(Debug)]
pub struct Writer {
    stream: StreamWriter<std::io::BufWriter<std::fs::File>>,
    file: Hidden,
}

impl Writer {
    /// Begins a cache file at `path`, written by `options`: its hidden file made new and
    /// its header written. Version 2, whose directory comes first, is refused,
    /// `CacheError::Streamed`, before the hidden file is made.
    pub fn create(path: &Path, options: &WriteOptions) -> Result<Self, CacheError> {
        streamed(options.version)?;
        let (file, out) = Hidden::create(path)?;
        Ok(Self { stream: StreamWriter::new(out, options)?, file })
    }

    /// Writes `entry` as the next entry, as `StreamWriter::push` does.
    pub fn push(&mut self, entry: &CacheEntry) -> Result<(), CacheError> {
        self.stream.push(entry)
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

/// The longest a file's name may be, in bytes, on the file systems brodo writes to.
const NAME_MAX: usize = 255;

/// The cache files this process has begun to write, numbering their hidden files.
static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Writes a cache file holding `entries`, by `options`. The bytes go to a hidden file beside `path`,
/// `.<name>.<process id>.<n>.tmp`, n counting the process's writes so that two at once do
/// not share it, or `.<process id>.<n>.tmp` where that would be longer than a file's name
/// may be, 255 bytes, made new, flushed to the disk and then renamed over `path`: a reader,
/// a process mapping the old file among them, sees the old file or the new one whole, and a
/// write that fails leaves the old one. The directory must be writable; a process killed
/// while writing may leave the hidden file behind.
pub fn write(
    path: &Path,
    entries: &[CacheEntry],
    options: &WriteOptions,
) -> Result<(), CacheError> {
    let (file, out) = Hidden::create(path)?;
    let out = whole(out, entries, options.version)?;
    file.commit(out)?;
    Ok(())
}

/// The hidden file's name for a file named `name`: `.`, the name and `suffix`, or `suffix`
/// alone where that would be longer than a name may be.
fn hidden_name(name: &std::ffi::OsStr, suffix: &str) -> std::ffi::OsString {
    let mut hidden = std::ffi::OsString::new();
    if 1 + name.len() + suffix.len() <= NAME_MAX {
        hidden.push(".");
        hidden.push(name);
    }
    hidden.push(suffix);
    hidden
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
        let n = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let suffix = format!(".{}.{n}.tmp", std::process::id());
        let temp = path.with_file_name(hidden_name(name, &suffix));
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
/// `path`, as `write` states (ADR-0055). Hidden, it promises nothing to a user: brodo's
/// writers and colino's share it.
#[doc(hidden)]
pub fn replace_file<E: From<std::io::Error>>(
    path: &Path,
    emit: impl FnOnce(&mut std::io::BufWriter<std::fs::File>) -> Result<(), E>,
) -> Result<(), E> {
    let (file, mut out) = Hidden::create(path)?;
    emit(&mut out)?;
    file.commit(out)?;
    Ok(())
}

#[cfg(test)]
mod tests;
