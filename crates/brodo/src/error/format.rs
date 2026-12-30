//! The errors of reading brodo's files: a frozen grid's bytes, a grid's metadata and a
//! cache file (CODING.md Rule 8).

use super::*;

/// Why bytes were refused as a frozen grid (ARCHITECTURE.md §4.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum FormatError {
    /// The bytes do not start on a 32-byte boundary, or are not whole blocks.
    #[error("the bytes are not 32-byte aligned whole blocks")]
    Misaligned,
    /// Too few bytes for the header or a section.
    #[error("the bytes end before the {0} section does")]
    Truncated(&'static str),
    /// Not a frozen grid.
    #[error("magic number {0:#010x} is not a frozen grid's")]
    BadMagic(u32),
    /// A layout version this build does not read (ADR-0016).
    #[error("version {0} is not read by this build")]
    UnsupportedVersion(u32),
    /// The values are of a type no brodo type code names.
    #[error("the values are of type {0}, which this brodo does not know")]
    UnknownValueType(u32),
    /// The values are of another type.
    #[error("the values are of type {found}, not {expected}")]
    WrongValueType {
        /// The type asked for.
        expected: ValueType,
        /// The type found.
        found: ValueType,
    },
    /// A count, offset or index points outside its section, or contradicts another.
    #[error("the {0} section is inconsistent")]
    Inconsistent(&'static str),
    /// A topology asked to hold a view's values does not hold the view's leaves and tiles.
    #[error("the topology does not hold the view's leaves and tiles")]
    OtherTopology,
    /// A region's view was asked for a voxel outside its box, or a leaf that does not meet
    /// it (docs/formats.md §8.6).
    #[error("the voxel or leaf lies outside the region read")]
    OutsideRegion,
}

/// Why a grid's metadata was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MetaError {
    /// The unit is empty: a file always stores its physical size (ADR-0016).
    #[error("the unit is empty")]
    EmptyUnit,
    /// A voxel size is not finite and positive.
    #[error("a voxel size is not finite and positive")]
    BadVoxelSize,
    /// A transform entry is not finite.
    #[error("a transform entry is not finite")]
    BadTransform,
}

/// Why a cache file could not be written or read (ARCHITECTURE.md §4.7).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CacheError {
    /// Reading or writing the file failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// A grid could not be frozen.
    #[error(transparent)]
    Freeze(#[from] FreezeError),
    /// A grid's metadata was refused.
    #[error(transparent)]
    Meta(#[from] MetaError),
    /// The topology refused a lookup by number.
    #[error(transparent)]
    Tree(#[from] TreeError),
    /// Not a file of the kind read: a cache file, or an archive.
    #[error("magic number {0:#010x} is not that of the kind of file read")]
    BadMagic(u32),
    /// A format version this build does not read (ADR-0016).
    #[error("version {0} is not read by this build")]
    UnsupportedVersion(u32),
    /// The file ends before a part of it does.
    #[error("the file ends before its {0} does")]
    Truncated(&'static str),
    /// A part of the file contradicts another, or overlaps one.
    #[error("the file's {0} is inconsistent")]
    Inconsistent(&'static str),
    /// A string is not UTF-8.
    #[error("a string in the {0} is not UTF-8")]
    BadText(&'static str),
    /// A grid's frozen buffer was refused.
    #[error("grid {index}: {error}")]
    Grid {
        /// The grid's place among the file's grids, as `GridEntry::index` numbers it.
        index: usize,
        /// Why its buffer was refused.
        error: FormatError,
    },
    /// No grid has this place in the file.
    #[error("no grid numbered {0}")]
    NoGrid(usize),
    /// A length does not fit the format's `u32` fields: a file is at most 2³² blocks of 32
    /// bytes, 128 GiB (docs/formats.md §3).
    #[error("the file is too large for its u32 fields")]
    TooLarge,
    /// The file is longer than the reader's limit, and was not read beyond it, or an
    /// archive would decompress to a cache file longer than it, and was not (ADR-0036).
    #[error("the file holds {length} bytes or more, more than the limit of {limit}")]
    FileTooLarge {
        /// The file's length, or, where it reported less, the bytes read before the limit
        /// stopped the reading, or, for an archive, the length of the cache file it would
        /// decompress to.
        length: u64,
        /// The limit given.
        limit: u64,
    },
    /// An archive's chunk does not decompress to the length its table states.
    #[cfg(feature = "archive")]
    #[error("grid {index}'s chunk {chunk} does not decompress to its length")]
    Decompress {
        /// The grid's place among the file's grids, as `GridEntry::index` numbers it.
        index: usize,
        /// The chunk's place in the grid's table.
        chunk: usize,
    },
    /// An archive's grid, by its place among the file's grids as `GridEntry::index` numbers
    /// it, is not cut into chunks as its writer cuts it (docs/formats.md §8.3).
    #[cfg(feature = "archive")]
    #[error("grid {0} is not cut into chunks as the format cuts it")]
    Chunks(usize),
    /// An archive's entry of bytes' chunk does not decompress to the length its table states.
    #[cfg(feature = "archive")]
    #[error("entry of bytes {index}'s chunk {chunk} does not decompress to its length")]
    BytesDecompress {
        /// The entry's place among the file's entries of bytes, as `CacheFile::bytes_entries`
        /// lists them.
        index: usize,
        /// The chunk's place in the entry's table.
        chunk: usize,
    },
    /// An archive's entry of bytes, by its place among the file's entries of bytes as
    /// `CacheFile::bytes_entries` lists them, is not cut into chunks as its writer cuts it
    /// (docs/formats.md §8.3).
    #[cfg(feature = "archive")]
    #[error("entry of bytes {0} is not cut into chunks as the format cuts it")]
    BytesChunks(usize),
    /// An archive's value encoding this build does not know (docs/formats.md §8.5).
    #[cfg(feature = "archive")]
    #[error("value encoding {0} is not read by this build")]
    UnknownEncoding(u32),
    /// An entry asked to be quantised holds values of a type that is not, or bytes: only
    /// floating values are (docs/formats.md §8.5).
    #[cfg(feature = "archive")]
    #[error("entry {index}'s values, of type {}, are not quantised", value_type.map_or("bytes", ValueType::name))]
    NotQuantised {
        /// The entry's place in what was written.
        index: usize,
        /// Its value type; none for an entry of bytes.
        value_type: Option<ValueType>,
    },
    /// A grid's leaf value is one its encoding cannot hold: a NaN, a value beyond ±65504 in
    /// binary16, an infinity or a range wider than an `f64` holds in 8 bits.
    #[cfg(feature = "archive")]
    #[error("grid {0} holds a leaf value its encoding cannot hold")]
    Unrepresentable(usize),
    /// Thawing a grid is counted to make more bytes than the limit given
    /// (`GridEntry::thaw`), and it was not thawed.
    #[error("grid {index} would thaw to {need} bytes or more, more than the limit of {limit}")]
    ThawTooLarge {
        /// The grid's place in the file.
        index: usize,
        /// The bytes thawing it is counted to make (`GridEntry::thaw_size`).
        need: u64,
        /// The limit given.
        limit: u64,
    },
    /// The metadata holds a key beginning `brodo.`, which `CacheEntry::new` leaves to
    /// brodo's formats built on the cache profile.
    #[error("the metadata holds the key {0:?}, which brodo's formats reserve")]
    ReservedKey(String),
    /// A writer taking entries one by one was asked for a version it cannot write, one
    /// whose directory comes before the entries: version 2 (docs/formats.md §3.5, §8.8).
    #[error("a writer taking entries one by one cannot write version {0}")]
    Streamed(u32),
    /// A writer's writing failed earlier, and it writes no more.
    #[error("the writer failed earlier, and writes no more")]
    WriterFailed,
}

/// Which rule of the Hermite data format a set breaks (ADR-0032).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Rule {
    /// A sign other than 0 or 1, or a background sign other than 0.
    Sign,
    /// An edge holding a crossing where its ends' signs agree, or none where they differ.
    NoCrossing,
    /// A crossing's fraction outside [0, 1].
    Fraction,
    /// A crossing's normal not of unit length.
    NormalLength,
    /// A crossing's normal pointing from the outside end to the inside end.
    NormalInward,
    /// A crossing's group with no name in the table.
    UnnamedGroup,
    /// Signs that differ across an edge whose owner is not a leaf point.
    Owner,
    /// Signs of two levels that differ at a point both have (ADR-0068).
    Shared,
    /// A leaf refined itself that lies past the octants the level above has refined
    /// (ADR-0068).
    Refined,
}
