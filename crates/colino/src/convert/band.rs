//! The leaves of a conversion's band and their signed distances (ARCHITECTURE.md §5.1,
//! ADR-0027), from the cells that may hold some: every candidate of a mesh, or a region's.

use brodo::error::FieldError;
use brodo::field::{Field, uniform};
use brodo::parallel::par_update;
use brodo::topology::Topology;
use brodo::tree::Coord;

use super::Options;
use crate::distance::Point;
use crate::error::ConvertError;
use crate::inside::{Inside, Voxels};
use crate::winding::Winding;

/// What a band's values are found by.
pub(super) struct Band<'a> {
    winding: &'a Winding,
    signs: &'a Inside<'a>,
    o: &'a Options,
    /// The band's half-width, N·h, as the field holds it.
    pub(super) edge: f32,
}

impl<'a> Band<'a> {
    pub(super) fn new(winding: &'a Winding, signs: &'a Inside<'a>, o: &'a Options) -> Band<'a> {
        let width = f64::from(o.band) * o.voxel_size;
        #[expect(clippy::cast_possible_truncation, reason = "values are stored as f32 (ADR-0027)")]
        let edge = width as f32;
        Band { winding, signs, o, edge }
    }

    /// The leaves among `cells`, those holding a value nearer zero than the band's edge, with
    /// their signed distances. A leaf's values do not depend on which other cells are given.
    pub(super) fn leaves(&self, cells: Vec<Coord>) -> Result<(Topology, Field<f32>), ConvertError> {
        let empty = Topology::new();
        let mut e = empty.edit();
        for c in cells {
            e.activate(c)?;
        }
        let (t, _) = e.commit()?;
        let mut f = Field::new(&t, self.edge);
        let width = f64::from(self.o.band) * self.o.voxel_size;
        par_update(&t, &mut f, |n, values| {
            let voxels = t.leaf_voxels(n).map_err(|_| FieldError::UnknownLeaf(n.get()))?;
            for (v, x) in voxels.zip(values) {
                *x = magnitude(self.winding, self.o, v, width);
            }
            Ok::<(), FieldError>(())
        })?;

        // Each step takes the last one's topology and field, so that they are freed as it ends.
        // Distances first, trimmed on them: a value's magnitude is its distance's but for an
        // inside zero, held as −f32::MIN_POSITIVE, so the leaves kept include every leaf the
        // values keep. Signs are found for those alone, then trimmed again on the values, which
        // drops a leaf only where the band's edge is f32::MIN_POSITIVE.
        let (t, mut f) = trimmed(t, f, self.edge)?;
        par_update(&t, &mut f, |n, values| {
            let mut inside = self.signs.voxels();
            let voxels = t.leaf_voxels(n).map_err(|_| FieldError::UnknownLeaf(n.get()))?;
            for (v, x) in voxels.zip(values) {
                *x = signed(self.winding, &mut inside, self.o, v, *x);
            }
            Ok::<(), FieldError>(())
        })?;
        trimmed(t, f, self.edge)
    }
}

/// A voxel's distance to the mesh, clamped to `width` and stored as `f32`: the magnitude
/// of its value, which `f32`'s rounding to nearest gives alike for either sign.
fn magnitude(winding: &Winding, o: &Options, v: Coord, width: f64) -> f32 {
    let d = winding.nearest(centre(o, v)).unwrap_or(f64::INFINITY);
    #[expect(clippy::cast_possible_truncation, reason = "values are stored as f32 (ADR-0027)")]
    let stored = d.min(width) as f32;
    stored
}

/// A voxel's signed distance from its `magnitude`. An inside voxel whose distance rounds
/// to zero holds −`f32::MIN_POSITIVE`, so that `v < 0` finds it inside.
fn signed(
    winding: &Winding,
    inside: &mut Voxels<'_>,
    o: &Options,
    v: Coord,
    magnitude: f32,
) -> f32 {
    let p = centre(o, v);
    // Only a distance stored as zero may be exactly zero, on the mesh and so inside.
    // On a triangle with area: one with none holds no surface (ADR-0027's amendment of
    // 2026-12-16), as in Hermite data.
    let on_mesh = magnitude == 0.0 && winding.bvh().touches(p, crate::distance::has_area);
    if !(on_mesh || inside.off_mesh(v, p)) {
        magnitude
    } else if magnitude == 0.0 {
        -f32::MIN_POSITIVE
    } else {
        -magnitude
    }
}

/// Voxel `v`'s centre, in the mesh's world coordinates.
fn centre(o: &Options, v: Coord) -> Point {
    o.world(v.map(|c| f64::from(c) + 0.5))
}

/// The topology and field without the candidates holding no value inside the band.
fn trimmed(t: Topology, f: Field<f32>, edge: f32) -> Result<(Topology, Field<f32>), ConvertError> {
    let mut e = t.edit();
    for n in t.leaf_numbers() {
        if f.leaf(&t, n)?.iter().all(|x| x.abs() >= edge) {
            e.deactivate(t.leaf_origin(n)?)?;
        }
    }
    let (t, remap) = e.commit()?;
    let f = f.remap(&remap, &uniform::<f32>)?;
    Ok((t, f))
}
