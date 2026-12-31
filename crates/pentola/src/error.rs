//! Errors returned by topology analysis, the topology report and the operations on signed
//! distance fields (ADR-0058, ADR-0063, ADR-0064).

use brodo::error::{CacheError, FieldError, TreeError};
use brodo::field::ValueType;
use brodo::tree::Coord;

/// Why an analysis failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AnalysisError {
    /// The field does not belong to the topology.
    #[error(transparent)]
    Field(#[from] FieldError),
    /// The topology refused a lookup by number.
    #[error(transparent)]
    Tree(#[from] TreeError),
    /// More units than a `u32` numbers.
    #[error("too many voxels, tiles and empty regions to label")]
    TooLarge,
    /// A voxel no unit stands for: the labels and topology disagree.
    #[error("voxel {0:?} has no unit")]
    Unlabelled(Coord),
    /// The voxels meeting the condition include the background, so are unbounded and have
    /// no Euler characteristic (ADR-0024).
    #[error("the background meets the condition: the set is unbounded")]
    Unbounded,
}

/// Why a topology report could not be made.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum ReportError {
    /// The mesh names a vertex it lacks, holds one that is not finite, or its groups do not
    /// fit it.
    #[error(transparent)]
    Mesh(#[from] colino::error::MeshError),
    /// Labelling or the Euler characteristic was refused.
    #[error(transparent)]
    Analysis(#[from] AnalysisError),
    /// The grid's transform is not the axis-aligned one conversion writes.
    #[error("the grid's transform is not axis-aligned with positive voxel sizes")]
    Transform,
    /// The mesh lies farther than 2³¹ voxels from the world's origin, where the third
    /// layer's rays could not tell a thin place from rounding. Measured from the world's
    /// origin, not the grid's, so a conversion that succeeded may still be refused a
    /// report.
    #[error("the mesh lies too far from the origin, in voxels, for its thin places to be found")]
    TooFar,
    /// The region at this place in the regions given has a point that is not finite.
    #[error("region {0}'s point is not finite")]
    Region(usize),
}

/// Why a grid is not taken as a signed distance field, or an operation on one failed
/// (ADR-0064).
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum SdfError {
    /// The metadata's `extra` does not hold `brodo::meta::SDF_KEY` at
    /// `brodo::meta::SDF_VERSION`.
    #[error("the grid is not marked as brodo's SDF convention, version 2")]
    NotSdf,
    /// The transform is not a uniform scale by one voxel size along x, y and z and a
    /// translation, each finite and the size positive.
    #[error("the transform is not one voxel size along each axis and a translation")]
    Transform,
    /// The background, the band's half-width, is not finite and positive.
    #[error("the background is not a finite, positive band")]
    Band,
    /// A value is not finite, or a tile, all inside, is not below zero.
    #[error("a value is not finite, or a tile is not below zero")]
    Values,
    /// A mesh outgrows its `u32` indices, or a cell lies past brodo's coordinates.
    #[error("the mesh outgrows its u32 indices or brodo's coordinates")]
    MeshTooLarge,
    /// Two SDFs on different lattices: their transforms, units or bands differ.
    #[error("the SDFs lie on different lattices or bands")]
    Apart,
    /// A tile of the root's size, which Booleans do not take.
    #[error("a root-sized tile at {0:?}: Booleans take tiles up to an upper node's size")]
    UnsupportedTile(brodo::tree::Coord),
    /// A setting out of its range, named.
    #[error("bad option: {0}")]
    BadOption(&'static str),
    /// The band is narrower than a blend's or a chamfer's reach.
    #[error("the band is narrower than the join's reach")]
    NarrowBand,
    /// An offset would make more leaf-sized regions leaves than its options allow, or reach
    /// past brodo's coordinates.
    #[error("an offset makes at least {regions} regions leaves, past the {most} allowed")]
    OverBudget {
        /// The regions counted, at least.
        regions: u64,
        /// The most allowed.
        most: u64,
    },
    /// The surface between an opening's or a closing's offsets, made as Hermite data, broke
    /// its format: a band too narrow to hold the offset's sign beside a tile.
    #[error("the surface between two offsets broke the Hermite format")]
    Rebuilt,
    /// An operation's Hermite data broke their format: its operands' SDFs and Hermite data
    /// are not of one surface, or the surface lies nearer a tile or the background than an
    /// edge of the lattice.
    #[error("an operation's Hermite data broke their format: an SDF and its data disagree")]
    Hermite,
    /// The SDF holds nothing inside, so has no centroid.
    #[error("the SDF holds nothing inside")]
    Empty,
    /// Labelling the voxels outside the solid was refused.
    #[error(transparent)]
    Analysis(#[from] AnalysisError),
    /// The mesh to search names a vertex it lacks, or one that is not finite.
    #[error(transparent)]
    Mesh(#[from] colino::error::MeshError),
    /// brodo refused the metadata.
    #[error(transparent)]
    Meta(#[from] brodo::error::MetaError),
    /// brodo refused an edit of the grid.
    #[error(transparent)]
    Grid(#[from] brodo::error::GridError),
    /// brodo refused an access to the field, or the field belongs to another topology.
    #[error(transparent)]
    Field(#[from] FieldError),
    /// brodo refused an access to the topology.
    #[error(transparent)]
    Tree(#[from] TreeError),
}

/// Why a cache file's grid was not read as an SDF (`pentola::sdf::Sdf::from_entry`).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum EntryError {
    /// Thawing the grid was refused, or passed its limit.
    #[error(transparent)]
    Cache(#[from] CacheError),
    /// The grid's values are not `f32`, an SDF's.
    #[error("an SDF holds f32 values, not {0}")]
    ValueType(ValueType),
    /// The grid is not an SDF.
    #[error(transparent)]
    Sdf(#[from] SdfError),
}
