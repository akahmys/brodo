//! A file read whole, through brodo's readers alone, its kind told by its first bytes
//! (ADR-0050): a cache file, an archive or a `.vdb`, each grid thawed into a topology and
//! a field. A cache file's or an archive's grids are counted before they are thawed, by
//! what brodo counts thawing to make, and refused if they pass the limit.

use std::io::Read;
use std::path::Path;

use brodo::Limits;
use brodo::archive::Encoding;
use brodo::cache::CacheFile;
use brodo::error::{CacheError, VdbError};
use brodo::field::AnyField;
use brodo::hermite::HermiteView;
use brodo::kind::FileKind;
use brodo::meta::GridMeta;
use brodo::topology::Topology;
use brodo::vdb::{Options, VdbFile};

use crate::args::Input;
use crate::error::MestoloError;

/// The unit a `.vdb`'s grids are given, since OpenVDB states none.
pub const VDB_UNIT: &str = "unstated";

/// What kind of file was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    /// brodo's cache profile.
    Cache,
    /// brodo's archive profile.
    Archive,
    /// An OpenVDB file.
    Vdb,
}

impl Kind {
    /// Its name, as `info` writes it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Cache => "cache file",
            Kind::Archive => "archive",
            Kind::Vdb => "OpenVDB file",
        }
    }
}

/// A grid read.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Grid {
    /// Its metadata.
    pub meta: GridMeta,
    /// Its leaves and tiles.
    pub topology: Topology,
    /// Its values on them.
    pub field: AnyField,
    /// How an archive stores its leaf values; none for a cache file's or a `.vdb`'s.
    pub encoding: Option<Encoding>,
}

/// A set of Hermite data a cache file or an archive holds (docs/formats.md §4).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Set {
    /// Its name.
    pub name: String,
    /// What reading it found.
    pub read: SetRead,
}

/// What reading a set of Hermite data found.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SetRead {
    /// The set, checked whole: its crossings and its groups' names, by id.
    Read {
        /// How many crossings it holds.
        crossings: usize,
        /// Each group's name, by id; empty where every crossing is of group 0.
        groups: Vec<String>,
    },
    /// The set refused, and why, as brodo's error writes it.
    Refused(String),
}

/// A file read.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Loaded {
    /// What kind of file it is.
    pub kind: Kind,
    /// A cache file's or an archive's format version, as the file states it; none for a
    /// `.vdb`'s.
    pub version: Option<u32>,
    /// Its grids, in its order.
    pub grids: Vec<Grid>,
    /// The names of a `.vdb`'s grids brodo does not read (`brodo::vdb::VdbFile::skipped`).
    pub skipped: Vec<String>,
    /// A cache file's or an archive's entries of bytes, each its name and length.
    pub bytes: Vec<(String, usize)>,
    /// A cache file's or an archive's sets of Hermite data, in the order of the first entry
    /// naming each.
    pub sets: Vec<Set>,
}

impl Loaded {
    /// The grid named `name`, the first of that name; or, with no name, the only grid.
    pub fn grid(&self, name: Option<&str>) -> Result<&Grid, MestoloError> {
        match name {
            Some(n) => self
                .grids
                .iter()
                .find(|g| g.meta.name == n)
                .ok_or_else(|| MestoloError::NoGrid(n.to_owned())),
            None => match self.grids.as_slice() {
                [g] => Ok(g),
                all => Err(MestoloError::WhichGrid(all.len())),
            },
        }
    }
}

/// A file read, its grids not thawed.
#[derive(Debug)]
#[non_exhaustive]
pub enum Opened {
    /// A cache file or an archive, read as a cache file.
    Cache {
        /// Which of the two.
        kind: Kind,
        /// Its entries.
        file: CacheFile,
    },
    /// An OpenVDB file.
    Vdb(VdbFile),
}

/// Reads `input` whole, within its limit, by the kind its first bytes name, its grids not
/// thawed. Its kind is told from the first bytes of the handle that reads it: a regular
/// file is then read at its path by brodo's reader, which reads no more than it needs; a
/// pipe, a device, or standard input, named `-`, is read whole from that handle, its first
/// bytes kept, and its bytes given to brodo's reader (ADR-0050's amendment of 2026-12-14).
pub fn open(input: &Input) -> Result<Opened, MestoloError> {
    let path = input.path.as_path();
    let limits = Limits::new(input.limit);
    let (bytes, read) = if path.as_os_str() == "-" {
        within(std::io::stdin().lock(), input.limit, path)?
    } else {
        let mut file = std::fs::File::open(path)?;
        if file.metadata()?.is_file() {
            let mut head = Vec::new();
            (&mut file).take(FileKind::HEAD as u64).read_to_end(&mut head)?;
            return by_path(path, &head, input);
        }
        within(file, input.limit, path)?
    };
    let (length, limit) = (read, input.limit);
    let head = bytes.get(..FileKind::HEAD.min(bytes.len())).unwrap_or(&[]);
    match FileKind::of(head) {
        Some(FileKind::Cache | FileKind::Archive) if read > limit => {
            Err(CacheError::FileTooLarge { length, limit }.into())
        }
        Some(FileKind::Vdb) if read > limit => Err(VdbError::FileTooLarge { length, limit }.into()),
        Some(FileKind::Cache) => {
            Ok(Opened::Cache { kind: Kind::Cache, file: brodo::cache::from_bytes(&bytes)? })
        }
        Some(FileKind::Archive) => Ok(Opened::Cache {
            kind: Kind::Archive,
            file: brodo::archive::from_bytes(&bytes, &limits)?,
        }),
        Some(FileKind::Vdb) => {
            Ok(Opened::Vdb(brodo::vdb::from_bytes(&bytes, &Options::new(VDB_UNIT, limits))?))
        }
        Some(FileKind::Grid) => Err(MestoloError::BareGrid(path.to_path_buf())),
        _ => Err(MestoloError::UnknownKind(path.to_path_buf())),
    }
}

/// A regular file whose first bytes are `head`, read at its path by the kind they name.
fn by_path(path: &Path, head: &[u8], input: &Input) -> Result<Opened, MestoloError> {
    let limits = Limits::new(input.limit);
    match FileKind::of(head) {
        Some(FileKind::Cache) => {
            Ok(Opened::Cache { kind: Kind::Cache, file: brodo::cache::read(path, &limits)? })
        }
        Some(FileKind::Archive) => {
            Ok(Opened::Cache { kind: Kind::Archive, file: brodo::archive::read(path, &limits)? })
        }
        Some(FileKind::Vdb) => {
            Ok(Opened::Vdb(brodo::vdb::read(path, &Options::new(VDB_UNIT, limits))?))
        }
        Some(FileKind::Grid) => Err(MestoloError::BareGrid(path.to_path_buf())),
        _ => Err(MestoloError::UnknownKind(path.to_path_buf())),
    }
}

/// What `source` gives, up to `limit` bytes, or the bytes naming a kind where they are more,
/// and one more, so that a longer source is told by what was read: the bytes, and how many
/// were read. Its first bytes are read first, and a source they name no kind of, or a bare
/// grid, is refused then, as `UnknownKind` or `BareGrid` naming `path`, not read on.
fn within(mut source: impl Read, limit: u64, path: &Path) -> Result<(Vec<u8>, u64), MestoloError> {
    let mut bytes = Vec::new();
    let head = u64::try_from(FileKind::HEAD).unwrap_or(u64::MAX);
    (&mut source).take(head).read_to_end(&mut bytes)?;
    match FileKind::of(&bytes) {
        Some(FileKind::Grid) => return Err(MestoloError::BareGrid(path.to_path_buf())),
        Some(FileKind::Cache | FileKind::Archive | FileKind::Vdb) => {}
        _ => return Err(MestoloError::UnknownKind(path.to_path_buf())),
    }
    let more = limit.max(head).saturating_add(1).saturating_sub(head);
    source.take(more).read_to_end(&mut bytes)?;
    let read = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    Ok((bytes, read))
}

/// Reads `input` whole, within its limit, by the kind its first bytes name, each grid
/// thawed.
pub fn load(input: &Input) -> Result<Loaded, MestoloError> {
    match open(input)? {
        Opened::Cache { kind, file } => from_cache(file, kind, input.limit),
        Opened::Vdb(file) => Ok(from_vdb(file)),
    }
}

/// Each grid thawed, refused once what thawing the grids is counted to make
/// (`GridEntry::thaw_size`) passes `limit` (ADR-0050).
fn from_cache(file: CacheFile, kind: Kind, limit: u64) -> Result<Loaded, MestoloError> {
    let mut grids = Vec::new();
    let mut left = limit;
    for g in file.grids() {
        let need = g.thaw_size()?;
        left = left.checked_sub(need).ok_or(MestoloError::TooMuchToThaw {
            counted: (limit - left).saturating_add(need),
            limit,
        })?;
        let (topology, field) = g.thaw(&Limits::new(need))?;
        let encoding = (kind == Kind::Archive).then(|| g.encoding());
        grids.push(Grid { meta: g.meta().clone(), topology, field, encoding });
    }
    let bytes = file.bytes_entries().iter().map(|b| (b.name.to_owned(), b.bytes.len())).collect();
    let sets = HermiteView::names(&file)
        .into_iter()
        .map(|name| {
            let read = match HermiteView::find(&file, &name) {
                Ok(v) => SetRead::Read { crossings: v.len(), groups: v.group_names().to_vec() },
                Err(e) => SetRead::Refused(e.to_string()),
            };
            Set { name, read }
        })
        .collect();
    let version = file
        .version()
        .map(brodo::cache::Version::number)
        .or_else(|| file.archive_version().map(brodo::archive::Version::number));
    Ok(Loaded { kind, version, grids, skipped: Vec::new(), bytes, sets })
}

fn from_vdb(file: VdbFile) -> Loaded {
    let grids = file
        .grids
        .into_iter()
        .map(|g| Grid { meta: g.meta, topology: g.topology, field: g.field, encoding: None })
        .collect();
    Loaded {
        kind: Kind::Vdb,
        version: None,
        grids,
        skipped: file.skipped,
        bytes: Vec::new(),
        sets: Vec::new(),
    }
}
