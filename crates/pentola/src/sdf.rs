//! A narrow-band signed distance field by brodo's SDF convention, version 2
//! (docs/formats.md §5, ARCHITECTURE.md §8.3, ADR-0064): the grid the operations on level
//! sets take and give.

use std::cmp::Ordering::Equal;
use std::sync::Arc;

use brodo::field::uniform;
use brodo::grid::Grid;
use brodo::meta::{GridMeta, SDF_KEY, SDF_VERSION};
use colino::convert::Converted;

use crate::error::SdfError;

/// A narrow-band SDF: its grid of `f32` distances, negative inside, and its metadata, whose
/// transform is one voxel size along x, y and z and a translation, and whose background is
/// the band's half-width.
#[derive(Debug, Clone)]
pub struct Sdf {
    grid: Grid<f32>,
    meta: GridMeta,
}

impl Sdf {
    /// A grid and its metadata taken as an SDF. Refused as `Meta` when
    /// [`GridMeta::check`] refuses the metadata, as `NotSdf` when its `extra` does not hold
    /// [`SDF_KEY`] at [`SDF_VERSION`], as `Transform` when the transform is not one positive,
    /// finite voxel size along each axis and a finite translation, and as `Band` when the
    /// background is not finite and positive. That the values are distances is taken on the
    /// caller's word.
    pub fn from_parts(grid: Grid<f32>, meta: GridMeta) -> Result<Sdf, SdfError> {
        meta.check()?;
        if meta.extra.get(SDF_KEY).map(String::as_str) != Some(SDF_VERSION) {
            return Err(SdfError::NotSdf);
        }
        voxel_size(&meta)?;
        let band = grid.field().background();
        if !(band > 0.0 && band.is_finite()) {
            return Err(SdfError::Band);
        }
        Ok(Sdf { grid, meta })
    }

    /// A grid and metadata an operation made from SDFs, kept as they were checked.
    pub(crate) fn kept(grid: Grid<f32>, meta: GridMeta) -> Sdf {
        Sdf { grid, meta }
    }

    /// A `colino` conversion taken as an SDF, refused as [`Sdf::from_parts`] refuses.
    pub fn from_converted(converted: Converted) -> Result<Sdf, SdfError> {
        let grid = Grid::from_parts(converted.topology, converted.field, Arc::new(uniform))?;
        Sdf::from_parts(grid, converted.meta)
    }

    /// Its grid.
    pub fn grid(&self) -> &Grid<f32> {
        &self.grid
    }

    /// Its metadata.
    pub fn meta(&self) -> &GridMeta {
        &self.meta
    }

    /// Its grid and metadata, the SDF given up.
    pub fn into_parts(self) -> (Grid<f32>, GridMeta) {
        (self.grid, self.meta)
    }

    /// The voxel size h, in the metadata's unit.
    pub fn voxel_size(&self) -> f64 {
        self.meta.transform.first().and_then(|row| row.first()).copied().unwrap_or(0.0)
    }

    /// The band's half-width, the background's value, in the metadata's unit.
    pub fn band(&self) -> f64 {
        f64::from(self.grid.field().background())
    }
}

/// The voxel size of `meta`'s transform, refused as `Transform` unless it is one positive,
/// finite size along each axis and a finite translation.
pub(crate) fn voxel_size(meta: &GridMeta) -> Result<f64, SdfError> {
    let h = meta.transform.first().and_then(|row| row.first()).copied().unwrap_or(0.0);
    let uniform = meta.transform.iter().enumerate().all(|(k, row)| {
        row.iter()
            .take(3)
            .enumerate()
            .all(|(j, x)| if j == k { x.partial_cmp(&h) == Some(Equal) } else { *x == 0.0 })
    });
    let translated = meta.transform.iter().all(|row| row.get(3).is_some_and(|t| t.is_finite()));
    if uniform && translated && h > 0.0 && h.is_finite() { Ok(h) } else { Err(SdfError::Transform) }
}
