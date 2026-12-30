//! The errors of brodo's operations (CODING.md Rule 8).

use crate::field::ValueType;
use crate::topology::Location;
use crate::tree::{Coord, TileLevel};

mod format;
mod levels;

pub use format::{CacheError, FormatError, MetaError, Rule};
pub use levels::LevelsError;

/// The kinds of node a tree keeps in arenas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// Internal nodes of 32³ children.
    Upper,
    /// Internal nodes of 16³ children.
    Lower,
    /// Leaves of 8³ voxels.
    Leaf,
}

/// Why an edit of the tree was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TreeError {
    /// No tile contains the voxel to split or remove at.
    #[error("no tile contains voxel {0:?}")]
    NotATile(Coord),
    /// A tile holds the voxel to deactivate; it must be split or removed first (ADR-0025).
    #[error("a {level:?} tile holds voxel {voxel:?}; split or remove it before deactivating")]
    InTile {
        /// The tile's level.
        level: TileLevel,
        /// The voxel given.
        voxel: Coord,
    },
    /// The region a tile was to fill already holds a tile, a node or a leaf, or lies in a
    /// tile.
    #[error("the {level:?} region containing voxel {voxel:?} is not empty")]
    Occupied {
        /// The level of the tile asked for.
        level: TileLevel,
        /// The voxel given.
        voxel: Coord,
    },
    /// An arena would hold more nodes than a `u32` counts.
    #[error("more {0:?} nodes than a u32 counts")]
    ArenaFull(NodeKind),
    /// A leaf number the tree or topology did not give.
    #[error("no leaf numbered {0}")]
    UnknownLeaf(u32),
    /// A tile number the topology did not give.
    #[error("no tile numbered {0}")]
    UnknownTile(u32),
    /// More tiles than a `u32` numbers.
    #[error("more tiles than a u32 numbers")]
    TooManyTiles,
    /// More merged parts in one commit than a `u32` numbers.
    #[error("more merged parts than a u32 numbers")]
    TooManyParts,
    /// No child holds the voxel where a merge into a tile at this level was asked for.
    #[error("nothing to merge into a {level:?} tile at voxel {voxel:?}")]
    NotMergeable {
        /// The level of the tile asked for.
        level: TileLevel,
        /// The voxel given.
        voxel: Coord,
    },
    /// The node to merge holds a place with nothing in it (ADR-0014).
    #[error("the node merging into a {level:?} tile at voxel {voxel:?} holds an empty place")]
    HoldsEmpty {
        /// The level of the tile asked for.
        level: TileLevel,
        /// The voxel given.
        voxel: Coord,
    },
    /// Merging into a tile at this level is not built (ADR-0014).
    #[error("merging into a {0:?} tile is not built")]
    MergeUnsupported(TileLevel),
}

/// Why a field refused an access or a remap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum FieldError {
    /// The field belongs to another topology: it was not remapped after a commit, or the
    /// remap is not from its topology (ADR-0014).
    #[error("the field belongs to another topology")]
    StaleField,
    /// A leaf number its topology did not give.
    #[error("no leaf numbered {0}")]
    UnknownLeaf(u32),
    /// A tile number its topology did not give.
    #[error("no tile numbered {0}")]
    UnknownTile(u32),
    /// The merge rule refused the values of the new tile with this number.
    #[error("the merge rule refused new tile {0}")]
    MergeRefused(u32),
    /// A write to a voxel no leaf holds: values change only in leaves (ADR-0015).
    #[error("voxel {voxel:?} is not in a leaf but in {location:?}")]
    NotALeaf {
        /// The voxel written.
        voxel: Coord,
        /// What holds it.
        location: Location,
    },
}

/// Why an edit of a grid was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum GridError {
    /// The edit of the topology was refused.
    #[error(transparent)]
    Tree(#[from] TreeError),
    /// The field could not be remapped.
    #[error(transparent)]
    Field(#[from] FieldError),
}

/// Why a grid could not be frozen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum FreezeError {
    /// The field does not belong to the topology.
    #[error(transparent)]
    Field(#[from] FieldError),
    /// The topology refused a lookup by number.
    #[error(transparent)]
    Tree(#[from] TreeError),
    /// A count or offset does not fit the layout's `u32` words, or a value its header's
    /// background: a buffer is at most 2³² blocks of 32 bytes, 128 GiB, some 60 million
    /// leaves of `f32` (docs/formats.md §2).
    #[error("the grid is too large for the frozen layout")]
    TooLarge,
}

/// Why a set of Hermite data was refused (ARCHITECTURE.md §4.9, ADR-0032).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum HermiteError {
    /// A field refused an access.
    #[error(transparent)]
    Field(#[from] FieldError),
    /// The topology refused a lookup by number.
    #[error(transparent)]
    Tree(#[from] TreeError),
    /// The cache file refused a read, or an entry could not be made.
    #[error(transparent)]
    Cache(#[from] CacheError),
    /// A frozen grid refused a read.
    #[error(transparent)]
    Format(FormatError),
    /// The set breaks a rule of the format, at a point, on an axis's edge, or at the
    /// background when neither is given.
    #[error("{rule:?} broken at {at:?}, axis {axis:?}")]
    Violation {
        /// The point, or the tile's origin; none for the background.
        at: Option<Coord>,
        /// The axis of the edge, when an edge's values break it.
        axis: Option<crate::tree::Axis>,
        /// The rule broken.
        rule: Rule,
    },
    /// A field of the set is on another topology.
    #[error("the {0} field is on another topology")]
    OtherTopology(&'static str),
    /// A field of the set is not in the file.
    #[error("no {0} grid in the set")]
    Missing(&'static str),
    /// A field of the set is in the file twice.
    #[error("two {0} grids in the set")]
    Twice(&'static str),
    /// A grid names a field the format does not.
    #[error("a grid names field {0:?}, which the format does not")]
    UnknownField(String),
    /// A grid states a format version this build does not read.
    #[error("version {0:?} is not read by this build")]
    UnsupportedVersion(String),
    /// A group's name is empty, repeated, or missing from the ids' run, or group 0 is named.
    #[error("group {0} has no name of its own")]
    BadGroupName(u32),
    /// A group key whose id is not a number from 1 written plainly.
    #[error("bad group key {0:?}")]
    BadGroupKey(String),
    /// The metadata given for the entries holds a key beginning `brodo.`, which brodo's
    /// formats reserve, or an entry of the set's crossings holds one of the format's
    /// besides its own.
    #[error("the metadata already holds the reserved key {0:?}")]
    ReservedKey(String),
    /// The metadata given for the entries states the SDF convention, `SDF_KEY`: a set
    /// written with it would be taken for an SDF.
    #[error("the metadata states the SDF convention, which a Hermite set does not keep")]
    ClaimsSdf,
    /// The levels a set lies on were refused, or have not the level asked for.
    #[error(transparent)]
    Levels(#[from] LevelsError),
    /// A level's part of a set on levels was refused, a point named in it being that level's.
    #[error("level {level}: {source}")]
    OnLevel {
        /// The level.
        level: usize,
        /// Why.
        source: Box<HermiteError>,
    },
    /// A set's crossings were built out of the builder's order: leaves in number order,
    /// each once, places below 512 and ascending on each axis (`CrossingsBuilder`).
    #[error("the crossings were built with {0}")]
    Build(&'static str),
}

/// Why a slice could not be drawn or encoded (ARCHITECTURE.md §6.1).
#[cfg(feature = "slice-png")]
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SliceError {
    /// The field does not belong to the topology.
    #[error(transparent)]
    Field(#[from] FieldError),
    /// The range drawn holds no pixel.
    #[error("the slice's range holds no pixel")]
    EmptyRange,
    /// The range drawn is wider or higher than a `u32` counts, or its image does not fit in
    /// memory.
    #[error("the slice's range holds more pixels than an image can")]
    TooLarge,
    /// The colour map's range is not finite, or is empty (ARCHITECTURE.md §6.1).
    #[error("the colour map {0:?} has no finite, non-empty range")]
    BadColorMap(crate::slice::ColorMap),
    /// The PNG encoder refused the image: its own error inside, by `io::Error::other`, so
    /// that the encoder's crate is not a public dependency.
    #[error(transparent)]
    Encode(std::io::Error),
    /// Writing the file failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// Why grids could not be read or written as an OpenVDB file (ARCHITECTURE.md §4.7, ADR-0046).
#[cfg(feature = "vdb")]
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum VdbError {
    /// Reading or writing the file failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// A grid's metadata was refused.
    #[error(transparent)]
    Meta(#[from] MetaError),
    /// The field does not belong to the topology.
    #[error(transparent)]
    Field(#[from] FieldError),
    /// The topology refused a lookup by number.
    #[error(transparent)]
    Tree(#[from] TreeError),
    /// Two grids share a name, by which OpenVDB tells a file's grids apart.
    #[error("two grids are named {0:?}")]
    DuplicateName(String),
    /// A count, length or offset does not fit the format's field for it.
    #[error("the {0} does not fit the file format")]
    TooLarge(&'static str),
    /// A file version this build does not read (docs/formats.md §9.7).
    #[error("version {0} is not read by this build")]
    UnsupportedVersion(u32),
    /// The file holds what brodo does not read, named (docs/formats.md §9.7, ADR-0047).
    #[error("{0} is not read")]
    Unsupported(&'static str),
    /// A grid's transform is a map brodo does not read, named.
    #[error("the map {0:?} is not read")]
    Map(String),
    /// The file breaks docs/formats.md §9.7 or §9.8 at the part named.
    #[error("the file is malformed at its {0}")]
    Malformed(&'static str),
    /// The file is longer than the limit it was read under, and was not read beyond it, or
    /// its grids would make more than it, and were not (ARCHITECTURE.md §4.7).
    #[error("the file holds or makes {length} bytes or more, more than the limit of {limit}")]
    FileTooLarge {
        /// The file's length, or the bytes read past the limit, or what its grids were
        /// counted to make when the count passed the limit.
        length: u64,
        /// The limit.
        limit: u64,
    },
}

/// Why a field could not be written as `.vtu` (ARCHITECTURE.md §6.1).
#[cfg(feature = "vtk")]
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum VtkError {
    /// The field does not belong to the topology.
    #[error(transparent)]
    Field(#[from] FieldError),
    /// The topology refused a lookup by number.
    #[error(transparent)]
    Tree(#[from] TreeError),
    /// The name is empty, or holds a character other than printable ASCII and space, or one
    /// of `<>&"'`.
    #[error("the name {0:?} is not one or more printable ASCII characters, none of <>&\"'")]
    Name(String),
    /// A cell's value is infinite, which VTK does not read back as written (ADR-0018).
    #[error("the cell at {origin:?} holds an infinite value, which VTK reads back wrongly")]
    Infinite {
        /// The cell's lowest corner.
        origin: Coord,
    },
    /// A cell's corner was not among the shared points.
    #[error("a cell's corner is missing from the shared points")]
    Inconsistent,
    /// Writing failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
