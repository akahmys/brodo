//! Errors returned by topology analysis and the topology report (ADR-0058, ADR-0063,
//! ADR-0064).

use brodo::error::{FieldError, TreeError};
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
    /// origin, not the grid's, so a conversion that succeeded may be reported on with it.
    #[error("the mesh lies too far from the origin, in voxels, for its thin places to be found")]
    TooFar,
    /// The region at this place in the regions given has a point that is not finite.
    #[error("region {0}'s point is not finite")]
    Region(usize),
}
