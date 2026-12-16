//! An SDF's closed voids (ARCHITECTURE.md §8.7, ADR-0064): the components of the voxels
//! outside the solid, φ ≥ 0, joined across faces, that do not reach the unbounded
//! background, found by `analysis::label`.

use std::collections::BTreeMap;

use brodo::tree::Coord;

use crate::analysis::{Connectivity, Label, Labels, label};
use crate::error::SdfError;
use crate::sdf::{Sdf, world};

/// A closed void: a region outside the solid, φ ≥ 0, that no path across voxel faces
/// joins to the unbounded background.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Void {
    /// Its voxels, of leaves and the background alike: a tile lies inside the solid.
    pub voxels: u64,
    /// Its voxels' volume, in the SDF's unit cubed: their count times h³, whole voxels
    /// with no share at the surface.
    pub volume: f64,
    /// The box its voxels fill, from its least corner to its greatest, in world coordinates.
    pub bounds: [[f64; 3]; 2],
    /// The centre of a voxel of it, in world coordinates.
    pub point: [f64; 3],
}

/// A void's voxels as they are found: their count, the least and greatest voxel, and the
/// first voxel.
struct Found {
    voxels: u64,
    lo: Coord,
    hi: Coord,
    first: Coord,
}

/// Every closed void of `sdf`, in the order of their components (`analysis::label`'s, under
/// 6-connectivity). Refused as labelling refuses.
pub fn voids(sdf: &Sdf) -> Result<Vec<Void>, SdfError> {
    let (t, field) = (sdf.grid().topology(), sdf.grid().field());
    let labels = label(t, field, |v| v >= 0.0, Connectivity::Six)?;
    let mut found = BTreeMap::new();
    for n in t.leaf_numbers() {
        for (v, l) in t.leaf_voxels(n)?.zip(labels.leaf(t, n)?) {
            enclosed(&labels, l, &mut found, v, v, 1);
        }
    }
    background(&labels, &mut found);
    let transform = &sdf.meta().transform;
    let h = sdf.voxel_size();
    let corner = |v: Coord, d: f64| world(transform, v.map(|x| f64::from(x) + d));
    Ok(found
        .into_values()
        .map(|f| Void {
            voxels: f.voxels,
            volume: f.voxels as f64 * h.powi(3),
            bounds: [corner(f.lo, 0.0), corner(f.hi, 1.0)],
            point: corner(f.first, 0.5),
        })
        .collect())
}

/// Counts the box from `lo` to `hi`, `count` voxels labelled `l`, to its void, if `l` is a
/// component that does not reach the outside.
fn enclosed(
    labels: &Labels,
    l: Label,
    found: &mut BTreeMap<u32, Found>,
    lo: Coord,
    hi: Coord,
    count: u64,
) {
    let Label::Component(id) = l else { return };
    if labels.reaches_outside(l) {
        return;
    }
    let f = found.entry(id).or_insert(Found { voxels: 0, lo, hi, first: lo });
    f.voxels += count;
    for a in 0..3 {
        f.lo[a] = f.lo[a].min(lo[a]);
        f.hi[a] = f.hi[a].max(hi[a]);
    }
}

/// Counts to each void the regions of the background in the tree carrying its label, a
/// void of the background alone among them, as a cavity whose walls are leaves holding no
/// voxel outside the solid.
fn background(labels: &Labels, found: &mut BTreeMap<u32, Found>) {
    let voxel = |c: i64| {
        i32::try_from(c.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or_default()
    };
    for (lo, hi, l) in labels.empty_regions() {
        let count = (0..3)
            .fold(1_u64, |n, k| n.saturating_mul(u64::try_from(hi[k] - lo[k] + 1).unwrap_or(0)));
        enclosed(labels, l, found, lo.map(voxel), hi.map(voxel), count);
    }
}
