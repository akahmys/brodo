//! A file read whole, through brodo's readers alone, its kind told by its first bytes
//! (ADR-0050): a cache file, an archive or a `.vdb`, each grid thawed into a topology and
//! a field. A cache file's or an archive's grids are counted before they are thawed, by
//! what brodo counts thawing to make, and refused if they pass the limit.

use std::io::Read;

use brodo::Limits;
use brodo::archive::Encoding;
use brodo::cache::CacheFile;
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
/// thawed.
pub fn open(input: &Input) -> Result<Opened, MestoloError> {
    let path = input.path.as_path();
    let mut head = Vec::new();
    std::fs::File::open(path)?.take(FileKind::HEAD as u64).read_to_end(&mut head)?;
    match FileKind::of(&head) {
        Some(FileKind::Cache) => Ok(Opened::Cache {
            kind: Kind::Cache,
            file: brodo::cache::read(path, Limits::new(input.limit))?,
        }),
        Some(FileKind::Archive) => Ok(Opened::Cache {
            kind: Kind::Archive,
            file: brodo::archive::read(path, Limits::new(input.limit))?,
        }),
        Some(FileKind::Vdb) => Ok(Opened::Vdb(brodo::vdb::read(
            path,
            &Options::new(VDB_UNIT, Limits::new(input.limit)),
        )?)),
        Some(FileKind::Grid) => Err(MestoloError::BareGrid(path.to_path_buf())),
        _ => Err(MestoloError::UnknownKind(path.to_path_buf())),
    }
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
        let (topology, field) = g.thaw(Limits::new(need))?;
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
    Ok(Loaded { kind, grids, skipped: Vec::new(), bytes, sets })
}

fn from_vdb(file: VdbFile) -> Loaded {
    let grids = file
        .grids
        .into_iter()
        .map(|g| Grid { meta: g.meta, topology: g.topology, field: g.field, encoding: None })
        .collect();
    Loaded { kind: Kind::Vdb, grids, skipped: file.skipped, bytes: Vec::new(), sets: Vec::new() }
}
