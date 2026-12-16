//! A narrow-band signed distance field by brodo's SDF convention, version 2
//! (docs/formats.md §5, ARCHITECTURE.md §8.3, ADR-0064): the grid the operations on level
//! sets take and give.

use std::cmp::Ordering::Equal;
use std::sync::Arc;

use brodo::Limits;
use brodo::cache::{CacheEntry, GridEntry};
use brodo::error::CacheError;
use brodo::field::{AnyField, ValueType, uniform};
use brodo::grid::Grid;
use brodo::meta::{GridMeta, SDF_KEY, SDF_VERSION};
use colino::convert::Converted;

use crate::error::{EntryError, SdfError};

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
    /// finite voxel size along each axis and a finite translation, as `Band` when the
    /// background is not finite and positive, and as `Values` when a value is not finite or
    /// a tile, which lies wholly inside, is not below zero. That the values are distances is
    /// taken on the caller's word.
    pub fn from_parts(grid: Grid<f32>, meta: GridMeta) -> Result<Sdf, SdfError> {
        sdf_meta(&meta)?;
        let band = grid.field().background();
        if !(band > 0.0 && band.is_finite()) {
            return Err(SdfError::Band);
        }
        values(&grid)?;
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

    /// A cache file's or an archive's grid read as an SDF, thawed within `limits`
    /// (`GridEntry::thaw`): refused as `ValueType` where its values are not `f32` and as
    /// `Sdf` where [`Sdf::from_parts`] refuses its metadata, both before it is thawed, as
    /// `Cache` where thawing is, and as `Sdf` where `from_parts` refuses its background or
    /// values.
    pub fn from_entry(entry: &GridEntry<'_>, limits: &Limits) -> Result<Sdf, EntryError> {
        if entry.value_type() != ValueType::F32 {
            return Err(EntryError::ValueType(entry.value_type()));
        }
        sdf_meta(entry.meta())?;
        let (topology, field) = entry.thaw(limits)?;
        let AnyField::F32(field) = field else {
            return Err(EntryError::ValueType(field.value_type()));
        };
        let grid = Grid::from_parts(topology, field, Arc::new(uniform)).map_err(SdfError::from)?;
        Ok(Sdf::from_parts(grid, entry.meta().clone())?)
    }

    /// The SDF as a cache file's entry, to write with `brodo::cache::write` or
    /// `brodo::archive::write`, which [`Sdf::from_entry`] reads back.
    pub fn entry(&self) -> Result<CacheEntry, CacheError> {
        CacheEntry::new(&self.meta, self.grid.topology(), self.grid.field())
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

/// Refuses `meta` as [`Sdf::from_parts`] refuses an SDF's metadata: as `Meta`, `NotSdf` or
/// `Transform`.
fn sdf_meta(meta: &GridMeta) -> Result<(), SdfError> {
    meta.check()?;
    if meta.extra.get(SDF_KEY).map(String::as_str) != Some(SDF_VERSION) {
        return Err(SdfError::NotSdf);
    }
    voxel_size(meta)?;
    Ok(())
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

/// The image of `v` under `transform`, `v` given in lattice indices: a voxel's corner at its
/// index, its centre, where the SDF convention samples it, at the index and ½.
pub(crate) fn world(transform: &[[f64; 4]; 3], v: [f64; 3]) -> [f64; 3] {
    transform.map(|[a, b, c, t]| a * v[0] + b * v[1] + c * v[2] + t)
}

#[cfg(test)]
mod tests;

/// Refuses a grid with a value that is not finite or a tile, wholly inside, not below zero:
/// every operation takes a tile for the solid's inside.
fn values(grid: &Grid<f32>) -> Result<(), SdfError> {
    let (t, f) = (grid.topology(), grid.field());
    for n in t.tile_numbers() {
        let v = f.tile(t, n)?;
        if !(v < 0.0 && v.is_finite()) {
            return Err(SdfError::Values);
        }
    }
    for n in t.leaf_numbers() {
        if !f.leaf(t, n)?.iter().all(|v| v.is_finite()) {
            return Err(SdfError::Values);
        }
    }
    Ok(())
}
