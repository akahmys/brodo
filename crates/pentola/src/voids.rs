//! An SDF's closed voids (ARCHITECTURE.md §8.7, ADR-0064): the components of the voxels
//! outside the solid, φ ≥ 0, joined across faces, that do not reach the unbounded
//! background, found by `analysis::label`.

use std::collections::BTreeMap;

use brodo::topology::{Location, Topology};
use brodo::tree::Coord;

use crate::analysis::{Connectivity, Label, Labels, label};
use crate::error::SdfError;
use crate::offset::{LEAF_EDGE, world};
use crate::sdf::Sdf;

/// A closed void: a region outside the solid, φ ≥ 0, that no path across voxel faces
/// joins to the unbounded background.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Void {
    /// Its voxels, of leaves, tiles and the background alike.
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
    for n in t.tile_numbers() {
        let (level, lo) = t.tile(n)?;
        let edge = level.edge();
        let hi = lo.map(|c| c.saturating_add(edge - 1));
        let count = u64::try_from(edge).map_or(0, |e| e * e * e);
        enclosed(&labels, labels.tile(t, n)?, &mut found, lo, hi, count);
    }
    background(t, &labels, &mut found)?;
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

/// Counts to each void the leaf-sized regions of the background within its box that carry
/// its label: a void's background lies within the surface's leaves around it.
fn background(
    t: &Topology,
    labels: &Labels,
    found: &mut BTreeMap<u32, Found>,
) -> Result<(), SdfError> {
    let step = LEAF_EDGE;
    for (id, f) in found.iter_mut() {
        let lo = f.lo.map(|c| i64::from(c).div_euclid(step) * step);
        let hi = f.hi.map(|c| i64::from(c).div_euclid(step) * step);
        let mut z = lo[2];
        while z <= hi[2] {
            let mut y = lo[1];
            while y <= hi[1] {
                let mut x = lo[0];
                while x <= hi[0] {
                    let o = [x, y, z].map(i32::try_from);
                    if let [Ok(ox), Ok(oy), Ok(oz)] = o
                        && matches!(t.locate([ox, oy, oz]), Location::Background)
                        && labels.label_at(t, [ox, oy, oz])? == Label::Component(*id)
                    {
                        f.voxels += 512;
                    }
                    x += step;
                }
                y += step;
            }
            z += step;
        }
    }
    Ok(())
}
