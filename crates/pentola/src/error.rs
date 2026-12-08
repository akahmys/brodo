//! Errors returned by topology analysis (ADR-0058, ADR-0063).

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
