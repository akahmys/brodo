//! The bytes of an archive as a reader holds them: whole, or the parts of a file read at an
//! offset.

use std::collections::BTreeMap;
use std::fs::File;
use std::ops::Range;
use std::path::Path;

use rayon::prelude::*;

use super::check::{header, places, span};
use crate::cache::read::Cursor;
use crate::cache::read::{VERSION_2_LAYOUT, last_block};
use crate::error::CacheError;
use crate::frozen::BLOCK;

/// An archive's bytes as a reader holds them: the file whole, or the parts of it read.
pub(super) trait Source {
    /// The file's length in bytes.
    fn total(&self) -> usize;
    /// The bytes of `r`, if they are held.
    fn get(&self, r: Range<usize>) -> Option<&[u8]>;
    /// Takes the bytes of `ranges` in, each within the file; held whole, a no-op.
    fn fetch(&mut self, ranges: &[Range<usize>]) -> Result<(), CacheError>;
}

impl Source for &[u8] {
    fn total(&self) -> usize {
        self.len()
    }
    fn get(&self, r: Range<usize>) -> Option<&[u8]> {
        <[u8]>::get(self, r)
    }
    fn fetch(&mut self, _: &[Range<usize>]) -> Result<(), CacheError> {
        Ok(())
    }
}

/// The parts of an archive file read so far, by where each starts, at most `limit` bytes
/// in all (ADR-0016's amendment of 2026-11-16).
pub(super) struct Pieces {
    file: File,
    total: usize,
    held: BTreeMap<usize, Vec<u8>>,
    read: u64,
    limit: u64,
}

impl Pieces {
    /// The file at `path` with its header, its last block, its directory and every entry's
    /// metadata and chunk table read: what checking its structure takes (docs/formats.md
    /// §8.6, rule 1).
    pub(super) fn open(path: &Path, limit: u64) -> Result<Self, CacheError> {
        let file = File::open(path)?;
        let total = usize::try_from(file.metadata()?.len()).map_err(|_| CacheError::TooLarge)?;
        if !total.is_multiple_of(BLOCK) {
            // As `places` refuses it, before the header, so that a file cut inside its
            // header is refused at a path as its bytes are.
            return Err(CacheError::Inconsistent("length"));
        }
        let mut p = Self { file, total, held: BTreeMap::new(), read: 0, limit };
        p.fetch(std::slice::from_ref(&(0..total.min(BLOCK))))?;
        let top = p.get(0..BLOCK).ok_or(CacheError::Truncated("header"))?;
        let (version, _) = header(&mut Cursor { rest: top, what: "header" })?;
        if version != VERSION_2_LAYOUT {
            p.fetch(std::slice::from_ref(&last_block(total)))?;
        }
        let l = places(&p)?;
        p.fetch(std::slice::from_ref(&l.directory))?;
        let listed = p.get(l.directory.clone()).ok_or(CacheError::Truncated("directory"))?;
        let spans = listed.chunks(BLOCK).filter_map(|e| span(e, l.end)).collect::<Vec<_>>();
        p.fetch(&spans)?;
        Ok(p)
    }
}

impl Source for Pieces {
    fn total(&self) -> usize {
        self.total
    }
    fn get(&self, r: Range<usize>) -> Option<&[u8]> {
        let (start, bytes) = self.held.range(..=r.start).next_back()?;
        bytes.get(r.start.checked_sub(*start)?..r.end.checked_sub(*start)?)
    }
    /// Reads each range not yet held, one call each, in parallel; more than `limit` bytes
    /// read in all is refused before any of them is read.
    fn fetch(&mut self, ranges: &[Range<usize>]) -> Result<(), CacheError> {
        let new: Vec<_> = ranges.iter().filter(|r| self.get((*r).clone()).is_none()).collect();
        let more = new.iter().map(|r| u64::try_from(r.len()).unwrap_or(u64::MAX));
        let length = more.fold(self.read, u64::saturating_add);
        if length > self.limit {
            return Err(CacheError::FileTooLarge { length, limit: self.limit });
        }
        let file = &self.file;
        let got: Result<Vec<_>, std::io::Error> = new
            .par_iter()
            .map(|r| {
                let mut bytes = vec![0; r.len()];
                read_at(file, &mut bytes, u64::try_from(r.start).unwrap_or(u64::MAX))?;
                Ok((r.start, bytes))
            })
            .collect();
        self.held.extend(got?);
        self.read = length;
        Ok(())
    }
}

/// Fills `buf` from `file` at byte `at`, without moving a cursor shared between threads
/// where the platform reads at an offset.
fn read_at(file: &File, buf: &mut [u8], at: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    let read = <File as std::os::unix::fs::FileExt>::read_exact_at;
    #[cfg(windows)]
    let read = seek_read;
    #[cfg(not(any(unix, windows)))]
    let read = cursor_read;
    read(file, buf, at)
}

/// `read_at` on Windows, whose reads at an offset may return fewer bytes than asked for.
#[cfg(windows)]
fn seek_read(file: &File, buf: &mut [u8], at: u64) -> std::io::Result<()> {
    let (mut done, mut at) = (0, at);
    while let Some(rest) = buf.get_mut(done..).filter(|r| !r.is_empty()) {
        let n = std::os::windows::fs::FileExt::seek_read(file, rest, at)?;
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        done += n;
        at += n as u64;
    }
    Ok(())
}

/// `read_at` elsewhere, through a cursor of its own.
#[cfg(not(any(unix, windows)))]
fn cursor_read(file: &File, buf: &mut [u8], at: u64) -> std::io::Result<()> {
    use std::io::{Read, Seek};
    let mut f = file.try_clone()?;
    f.seek(std::io::SeekFrom::Start(at))?;
    f.read_exact(buf)
}
