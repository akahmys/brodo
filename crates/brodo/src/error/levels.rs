//! Why a set of levels was refused (ARCHITECTURE.md §4.10, ADR-0068).

use super::{CacheError, FieldError, FormatError, TreeError};
use crate::tree::Coord;

/// Why a set of levels, an edit of one or a question about one was refused.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum LevelsError {
    /// A topology refused an edit or a lookup by number.
    #[error(transparent)]
    Tree(#[from] TreeError),
    /// The cache file refused a read, or an entry could not be made.
    #[error(transparent)]
    Cache(#[from] CacheError),
    /// A frozen grid refused a read.
    #[error(transparent)]
    Format(#[from] FormatError),
    /// A field given for a level does not belong to its topology.
    #[error(transparent)]
    Field(#[from] FieldError),
    /// The fields given are not one a level.
    #[error("{found} fields for a set of {expected} levels")]
    FieldCount {
        /// The set's levels.
        expected: usize,
        /// The fields given.
        found: usize,
    },
    /// A set of no level was asked for.
    #[error("a set of levels holds at least one")]
    NoLevels,
    /// A level the set has not.
    #[error("the set has no level {0}")]
    UnknownLevel(usize),
    /// An octant's number is past 7.
    #[error("a leaf has no octant {0}")]
    UnknownOctant(usize),
    /// The masks are not one a leaf for each level but the finest.
    #[error("the masks are not one a leaf of each level but the finest")]
    MaskCount,
    /// A level other than the coarsest holds a tile.
    #[error("level {0} holds a tile, which only level 0 may")]
    Tile(usize),
    /// A leaf lies over no marked octant of the level above, nor past one's upper sides.
    #[error("level {level}'s leaf at {leaf:?} refines nothing marked")]
    Unmarked {
        /// The leaf's level.
        level: usize,
        /// The leaf's origin.
        leaf: Coord,
    },
    /// A marked octant lies where the next level's coordinates leave the `i32` range.
    #[error("level {level}'s leaf at {leaf:?} is refined beyond the range of coordinates")]
    OutOfRange {
        /// The marked leaf's level.
        level: usize,
        /// The marked leaf's origin.
        leaf: Coord,
    },
    /// What was asked needs every marked octant to hold its leaf and no leaf elsewhere
    /// (`Levels::is_full`): the first place found that breaks it.
    #[error("level {level} is not full at {leaf:?}")]
    NotFull {
        /// The level whose leaf is missing, or lies past the marks.
        level: usize,
        /// That leaf's origin.
        leaf: Coord,
    },
    /// No leaf of the level holds the voxel to refine or coarsen at.
    #[error("no leaf of level {level} holds voxel {voxel:?}")]
    NotALeaf {
        /// The level.
        level: usize,
        /// The voxel given, of that level.
        voxel: Coord,
    },
    /// The leaf over the octant to coarsen is refined itself, which is coarsened first.
    #[error("the leaf over voxel {voxel:?} of level {level} is refined itself")]
    StillRefined {
        /// The level.
        level: usize,
        /// The voxel given, of that level.
        voxel: Coord,
    },
    /// The file holds no entry of masks for the set, or no grid for a level.
    #[error("the set has no {0} in the file")]
    Missing(String),
    /// The file holds two entries of masks for the set.
    #[error("the set has two entries of masks in the file")]
    TwoMasks,
    /// An entry of the set states a version this build does not read.
    #[error("version {0:?} is not read by this build")]
    UnsupportedVersion(String),
    /// An entry of the set lacks a key its kind has, holds one it has not, or a number not
    /// written plainly.
    #[error("bad key {0:?} in the set")]
    BadKey(String),
    /// The metadata given for an entry holds a key beginning `brodo.`, which brodo's formats
    /// reserve.
    #[error("the metadata already holds the reserved key {0:?}")]
    ReservedKey(String),
    /// The grids of a level hold different leaves or tiles.
    #[error("the grids of level {0} hold different leaves or tiles")]
    OtherTopology(usize),
    /// A level's grids differ in unit, voxel size or transform, or are not half the level
    /// above.
    #[error("level {0} is not half the voxel size of the level above it, corners aligned")]
    Spacing(usize),
}
