//! Offsets, openings, closings and shells of SDFs (ARCHITECTURE.md §8.6, ADR-0064).
//!
//! An offset by r gives each voxel s·d − r, d the Euclidean distance from its centre to a
//! mesh of the operand's surface and s the operand's sign there: Dual Contouring's mesh of
//! Hermite data, unrepaired, when it is given (`dual_contour_with`), the SDF's surface nets mesh otherwise
//! (`surface_nets`). The regions within |r| and the band of the operand's leaves are made
//! leaves, background regions outwards and tiles inwards, and a leaf holding no voxel within
//! the band is made a tile inside or left to the background.
//!
//! An opening is an offset by −r and one by +r, a closing the two the other way round.
//! Between them the first's surface is meshed again: by Hermite data made from its distance
//! (`rebuilt`) when the operand's was given, by surface nets otherwise.
//!
//! A shell by t is max(d, −d − t), the surface and its inward offset by t, with the
//! regions an inward offset by t makes leaves, and the tiles left farther in removed.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::Arc;

use brodo::accessor::ValueAccessor;
use brodo::field::{Field, uniform};
use brodo::grid::Grid;
use brodo::hermite::Hermite;
use brodo::topology::{Location, Topology};
use brodo::tree::Coord;
use colino::mesh::Mesh;

use crate::contour::{self, dual_contour_with, surface_nets};
use crate::edit::{Edit, apply};
use crate::error::SdfError;
use crate::nearest::Nearest;
use crate::rebuild::rebuilt;
use crate::sdf::{Sdf, voxel_size, world};

/// A leaf's edge, in voxels: brodo's `TileLevel::Lower.edge()`, which is no `const`.
pub(crate) const LEAF_EDGE: i64 = 8;

/// The most leaf-sized regions an offset makes leaves by default: 2¹⁸, a leaf of `f32`
/// taking 2 KiB, 512 MiB of values.
const DEFAULT_MAX_REGIONS: u64 = 1 << 18;

/// An offset's settings: the most leaf-sized regions it may make leaves.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Options {
    max_regions: u64,
}

impl Default for Options {
    fn default() -> Self {
        Options { max_regions: DEFAULT_MAX_REGIONS }
    }
}

impl Options {
    /// The default settings: at most 2¹⁸ regions made leaves.
    pub fn new() -> Options {
        Options::default()
    }

    /// At most `regions` leaf-sized regions made leaves by each offset.
    #[must_use]
    pub fn with_max_regions(self, regions: u64) -> Options {
        Options { max_regions: regions }
    }
}

/// `sdf` offset by `distance`, in its unit, outwards when positive: at every voxel s·d −
/// `distance`, d the distance from the voxel's centre to the surface and s the sign of
/// `sdf`'s value there, clamped to the band, on `sdf`'s metadata.
///
/// The surface is `hermite`'s Dual Contouring mesh without its repair, which would move it
/// off the planes `hermite` gives, when it is given, so that a sharp edge or corner it
/// describes is kept, and `sdf`'s surface nets mesh otherwise. That `hermite`
/// is `sdf`'s surface on its lattice is taken on the caller's word. An offset by zero gives
/// each voxel its distance to that mesh, an inside voxel's at least `f32::MIN_POSITIVE`, so
/// that it changes no voxel's side.
///
/// Refused as `BadOption` when `distance` is not finite, as `OverBudget` when more regions
/// would be made leaves than `options` allows, and as [`dual_contour_with`] and
/// [`surface_nets`] refuse.
pub fn offset(
    sdf: Sdf,
    hermite: Option<&Hermite>,
    distance: f64,
    options: &Options,
) -> Result<Sdf, SdfError> {
    let distance = finite(distance)?;
    let near = surface(&sdf, hermite)?;
    shifted(sdf, &near, distance, options.max_regions)
}

/// `sdf` offset by `distance` as [`offset`] does, from the surface `near` searches: for a
/// caller who searches it too, or offsets more than once from it, made once. That `near`
/// is over `sdf`'s surface, in its unit, is taken on the caller's word; over the mesh
/// [`offset`] measures from, the result is [`offset`]'s.
///
/// Refused as `BadOption` when `distance` is not finite, and as `OverBudget` when more
/// regions would be made leaves than `options` allows.
pub fn offset_from(
    sdf: Sdf,
    near: &Nearest,
    distance: f64,
    options: &Options,
) -> Result<Sdf, SdfError> {
    shifted(sdf, near, finite(distance)?, options.max_regions)
}

/// `distance`, refused unless finite.
fn finite(distance: f64) -> Result<f64, SdfError> {
    if distance.is_finite() {
        Ok(distance)
    } else {
        Err(SdfError::BadOption("an offset's distance is finite"))
    }
}

/// `sdf` opened by `radius`: offset by −`radius`, then by `radius`, so that what a ball of
/// the radius cannot reach from inside is taken away and a convex edge is rounded. Refused
/// as `BadOption` when `radius` is not finite and positive, and as [`offset`] refuses.
///
/// With `hermite`, the first offset's surface is meshed again from crossings found by
/// halving each edge 24 times (ARCHITECTURE.md §8.6); where a crossing falls within its
/// last halving, and so where the mesh between the offsets lies within that, is not
/// promised. So for [`closing`].
pub fn opening(
    sdf: Sdf,
    hermite: Option<&Hermite>,
    radius: f64,
    options: &Options,
) -> Result<Sdf, SdfError> {
    twice(sdf, hermite, -checked(radius)?, options)
}

/// `sdf` closed by `radius`: offset by `radius`, then by −`radius`, so that a gap a ball of
/// the radius cannot enter from outside is filled and a concave edge is rounded. Refused
/// as [`opening`] is.
pub fn closing(
    sdf: Sdf,
    hermite: Option<&Hermite>,
    radius: f64,
    options: &Options,
) -> Result<Sdf, SdfError> {
    twice(sdf, hermite, checked(radius)?, options)
}

/// `radius`, refused unless finite and positive.
fn checked(radius: f64) -> Result<f64, SdfError> {
    if radius.is_finite() && radius > 0.0 {
        Ok(radius)
    } else {
        Err(SdfError::BadOption("a radius is finite and positive"))
    }
}

/// `sdf` offset by `first`, then by −`first`, the first's surface meshed again between.
fn twice(
    sdf: Sdf,
    hermite: Option<&Hermite>,
    first: f64,
    options: &Options,
) -> Result<Sdf, SdfError> {
    let near = surface(&sdf, hermite)?;
    let operand = hermite.map(|_| sdf.grid().clone());
    let once = shifted(sdf, &near, first, options.max_regions)?;
    let again = match operand {
        Some(operand) => {
            let set = rebuilt(&once, &operand, &near, first)?;
            contoured(&set, &once)?
        }
        None => surface(&once, None)?,
    };
    shifted(once, &again, -first, options.max_regions)
}

/// How far inside its surface, as a part of the thickness, a shell keeps the operand's value
/// rather than the mesh's distance: where the mesh lies more than t/2 inside the surface,
/// the wall would jump there from the surface to the inner wall. A thousandth of t changed
/// no wall's value deeper in the brought-in code's tests (ADR-0064).
const SOLID_LAYER: f64 = 1e-3;

/// `sdf` hollowed to a closed wall `thickness` thick, in its unit, inwards from its
/// surface: at every voxel max(d, −d − t), d the signed distance to the surface as
/// [`offset`] finds it and t the thickness, clamped to the band, on `sdf`'s metadata.
/// Within a thousandth of t inside the surface, the operand's value is kept.
///
/// The regions within t and the band of the operand's leaves are made leaves, as an inward
/// offset's are; every tile left farther in is the cavity, left to the background. Refused
/// as `BadOption` when `thickness` is not finite and positive, and as [`offset`] refuses.
pub fn shell(
    sdf: Sdf,
    hermite: Option<&Hermite>,
    thickness: f64,
    options: &Options,
) -> Result<Sdf, SdfError> {
    let thickness = thick(thickness)?;
    let near = surface(&sdf, hermite)?;
    hollowed(sdf, &near, thickness, options.max_regions)
}

/// `sdf` hollowed to a closed wall `thickness` thick as [`shell`] does, from the surface
/// `near` searches, taken on the caller's word as [`offset_from`] takes it.
///
/// Refused as `BadOption` when `thickness` is not finite and positive, and as
/// [`offset_from`] refuses.
pub fn shell_from(
    sdf: Sdf,
    near: &Nearest,
    thickness: f64,
    options: &Options,
) -> Result<Sdf, SdfError> {
    hollowed(sdf, near, thick(thickness)?, options.max_regions)
}

/// `thickness`, refused unless finite and positive.
fn thick(thickness: f64) -> Result<f64, SdfError> {
    if thickness.is_finite() && thickness > 0.0 {
        Ok(thickness)
    } else {
        Err(SdfError::BadOption("a shell's thickness is finite and positive"))
    }
}

/// `sdf` hollowed to a wall `thickness` thick from the surface `near` searches.
fn hollowed(sdf: Sdf, near: &Nearest, thickness: f64, max_regions: u64) -> Result<Sdf, SdfError> {
    let (grid, meta) = sdf.into_parts();
    let h = voxel_size(&meta)?;
    let band = f64::from(grid.field().background());
    let edits = grown(grid.topology(), thickness + band, h, false, max_regions)?;
    let mut out = grid.clone();
    out.edit(|e| apply(e, &edits))?;
    let cavity: Vec<Coord> = out
        .topology()
        .tile_numbers()
        .map(|n| Ok(out.topology().tile(n)?.1))
        .collect::<Result<_, SdfError>>()?;
    out.edit(|e| cavity.iter().try_for_each(|o| e.remove_tile(*o).map(|_| ())))?;
    let original = &grid;
    let transform = &meta.transform;
    out.par_update_leaves(|t, n, values| -> Result<(), SdfError> {
        let mut at = ValueAccessor::new(original.topology(), original.field())?;
        for (v, value) in t.leaf_voxels(n)?.zip(values.iter_mut()) {
            let p = world(transform, v.map(|x| f64::from(x) + 0.5));
            *value = banded(wall(near, at.get(v), p, thickness, band), band);
        }
        Ok(())
    })?;
    prune(&mut out, band)?;
    Ok(Sdf::kept(out, meta))
}

/// The wall's value at `p`, `phi` the operand's value there: `phi` within the solid layer
/// inside the surface, max(d, −d − t) elsewhere. Farther than t and the band from the
/// surface it lies past the band, on the side the clamp takes it to, whatever d.
fn wall(near: &Nearest, phi: f32, p: [f64; 3], thickness: f64, band: f64) -> f64 {
    let solid = f64::from(phi);
    if solid < 0.0 && solid >= -SOLID_LAYER * thickness {
        return solid;
    }
    let d = signed(near, phi, p, thickness + band);
    d.max(-d - thickness)
}

/// The least distance an inside voxel is given: the least normal `f32`, as colino's
/// conversion gives one.
const LEAST: f64 = f32::MIN_POSITIVE as f64;

/// The surface of `sdf`: `hermite`'s Dual Contouring mesh, unrepaired, if given, else
/// surface nets'.
fn surface(sdf: &Sdf, hermite: Option<&Hermite>) -> Result<Nearest, SdfError> {
    match hermite {
        Some(set) => contoured(set, sdf),
        None => searched(&surface_nets(sdf)?),
    }
}

/// The surface of `set`, on `sdf`'s lattice, by Dual Contouring without its repair, which
/// moves vertices off the planes the distance is to.
fn contoured(set: &Hermite, sdf: &Sdf) -> Result<Nearest, SdfError> {
    let options = contour::Options::new().with_repair(false);
    searched(&dual_contour_with(set, sdf.meta(), &options)?)
}

/// The search over `mesh`, which pentola made: each index names a finite vertex, so that
/// only its size is refused.
fn searched(mesh: &Mesh) -> Result<Nearest, SdfError> {
    Nearest::new(mesh).map_err(|_| SdfError::MeshTooLarge)
}

/// The distance from `p` to the surface, signed as `phi`, the operand's value there:
/// negative inside, by at least `LEAST` where the mesh passes through `p`, since a zero is
/// outside. Farther than `most`, or with no mesh, as far as can be.
fn signed(near: &Nearest, phi: f32, p: [f64; 3], most: f64) -> f64 {
    let d = near.distance(p, most);
    if phi < 0.0 { -d.max(LEAST) } else { d }
}

/// `value` clamped to the band, as the grid's `f32`.
fn banded(value: f64, band: f64) -> f32 {
    #[expect(clippy::cast_possible_truncation, reason = "values are stored as f32")]
    let x = value.clamp(-band, band) as f32;
    x
}

/// `sdf` offset by `distance` from the surface `near` searches, the regions within reach
/// made leaves first and those the band leaves narrowed after. Farther than `distance` and
/// the band from the surface, a value lies past the band whatever the distance, so that no
/// farther point is searched for.
fn shifted(sdf: Sdf, near: &Nearest, distance: f64, max_regions: u64) -> Result<Sdf, SdfError> {
    let (grid, meta) = sdf.into_parts();
    let h = voxel_size(&meta)?;
    let band = f64::from(grid.field().background());
    let most = distance.abs() + band;
    let edits = if distance == 0.0 {
        Vec::new()
    } else {
        grown(grid.topology(), most, h, distance > 0.0, max_regions)?
    };
    let mut out = grid.clone();
    out.edit(|e| apply(e, &edits))?;
    let original = &grid;
    let transform = &meta.transform;
    out.par_update_leaves(|t, n, values| -> Result<(), SdfError> {
        let mut at = ValueAccessor::new(original.topology(), original.field())?;
        for (v, value) in t.leaf_voxels(n)?.zip(values.iter_mut()) {
            let p = world(transform, v.map(|x| f64::from(x) + 0.5));
            *value = banded(signed(near, at.get(v), p, most) - distance, band);
        }
        Ok(())
    })?;
    prune(&mut out, band)?;
    Ok(Sdf::kept(out, meta))
}

/// Every leaf holding no voxel within the band made a tile inside where all of its values
/// are below zero, or left to the background where all are above.
pub(crate) fn prune(grid: &mut Grid<f32>, band: f64) -> Result<(), SdfError> {
    let t = grid.topology();
    let (mut edits, mut tiles) = (Vec::new(), Vec::new());
    for n in t.leaf_numbers() {
        let values = grid.field().leaf(t, n)?;
        if values.iter().any(|v| f64::from(*v).abs() < band) {
            continue;
        }
        let o = t.leaf_origin(n)?;
        if values.iter().all(|v| *v < 0.0) {
            edits.push(Edit::Deactivate(o));
            tiles.push(o);
        } else if values.iter().all(|v| *v > 0.0) {
            edits.push(Edit::Deactivate(o));
        }
    }
    edits.extend(tiles.iter().map(|o| Edit::AddTile(*o)));
    grid.edit(|e| apply(e, &edits))?;
    let inside = -grid.field().background();
    for o in tiles {
        if let Location::Tile(n, _) = grid.topology().locate(o) {
            grid.set_tile(n, inside)?;
        }
    }
    Ok(())
}

/// A leaf-sized region's origin, if it lies in brodo's coordinates: a multiple of a leaf's
/// edge that fits an `i32` does with all of its region's voxels.
fn region_origin(o: [i64; 3]) -> Option<Coord> {
    let mut out = [0; 3];
    for (c, o) in out.iter_mut().zip(o) {
        *c = i32::try_from(o).ok()?;
    }
    Some(out)
}

/// The edits that make a leaf of every leaf-sized region within `reach` of a leaf, in the
/// unit of the voxel size `h`: of the background's when `outwards`, of the tiles' otherwise.
///
/// The regions are found outwards from the leaves, a step of a leaf's edge along any of the
/// 26 directions at a time, through regions of the kind made alone: each region looked at
/// is one made or a neighbour of one, so that the work follows the regions made, which
/// `max_regions` bounds, not the leaves times the reach's cube. A region the leaves reach
/// only across the other kind is not made; where leaves part the tiles from the
/// background, as in an SDF, there is none.
pub(crate) fn grown(
    t: &Topology,
    reach: f64,
    h: f64,
    outwards: bool,
    max_regions: u64,
) -> Result<Vec<Edit>, SdfError> {
    let over = |regions| SdfError::OverBudget { regions, most: max_regions };
    // A voxel needing a value lies within `reach` of the surface, which lies within a voxel's
    // diagonal, √3, of a leaf's voxel centres, so within `reach` + √3 of them; the region
    // k leaf edges away lies 8k − 7 voxels from them, so those to
    // ⌊(reach + √3 + 7) / 8⌋ leaf edges are the ones wanted.
    let cells = ((reach / h + 3.0_f64.sqrt() + 7.0) / 8.0).floor();
    if cells.partial_cmp(&(f64::from(i32::MAX) / 8.0)) != Some(Ordering::Less) {
        return Err(over(u64::MAX));
    }
    #[expect(clippy::cast_possible_truncation, reason = "a positive value checked to fit an i32")]
    let mut k = cells as i64;
    if !outwards {
        // Inwards only tiles are made leaves, and none lies past the tiles' extent.
        k = k.min(extent(t)?);
    }
    let mut made = BTreeSet::new();
    let mut ring = t.leaf_numbers().map(|n| t.leaf_origin(n)).collect::<Result<Vec<_>, _>>()?;
    for _ in 0..k {
        let mut next = Vec::new();
        for o in &ring {
            for step in STEPS {
                let c = [0, 1, 2].map(|a| i64::from(o[a]) + step[a] * LEAF_EDGE);
                let Some(c) = region_origin(c) else { continue };
                let wanted = match t.locate(c) {
                    Location::Background => outwards,
                    Location::Tile(..) => !outwards,
                    Location::Leaf(_) => false,
                };
                if wanted && made.insert(c) {
                    if made.len() as u64 > max_regions {
                        return Err(over(made.len() as u64));
                    }
                    next.push(c);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        ring = next;
    }
    Ok(made
        .into_iter()
        .map(|c| if outwards { Edit::Activate(c) } else { Edit::Split(c) })
        .collect())
}

/// The 26 steps to a region's neighbours, in leaf edges.
const STEPS: [[i64; 3]; 26] = {
    let mut out = [[0; 3]; 26];
    let mut i = 0;
    let mut n = 0;
    while n < 27 {
        let s = [n % 3 - 1, n / 3 % 3 - 1, n / 9 - 1];
        if n != 13 {
            out[i] = s;
            i += 1;
        }
        n += 1;
    }
    out
};

/// How far the leaves and tiles reach along an axis, from the lowest origin to the farthest
/// voxel, in leaf edges.
fn extent(t: &Topology) -> Result<i64, SdfError> {
    let mut lo = [i64::MAX; 3];
    let mut hi = [i64::MIN; 3];
    let mut grow = |o: Coord, edge: i64| {
        for a in 0..3 {
            lo[a] = lo[a].min(i64::from(o[a]));
            hi[a] = hi[a].max(i64::from(o[a]) + edge);
        }
    };
    for n in t.leaf_numbers() {
        grow(t.leaf_origin(n)?, LEAF_EDGE);
    }
    for n in t.tile_numbers() {
        let (level, o) = t.tile(n)?;
        grow(o, i64::from(level.edge()));
    }
    Ok((0..3).map(|a| (hi[a] - lo[a]).max(0) / LEAF_EDGE).max().unwrap_or(0))
}

/// A sign field on `t`, each leaf point's value from `inside`, tiles inside and the
/// background outside.
pub(crate) fn signs(
    t: &Topology,
    inside: impl Fn(Coord) -> Result<bool, SdfError> + Sync,
) -> Result<Field<u8>, SdfError> {
    let mut grid = Grid::from_parts(t.clone(), Field::new(t, 0_u8), Arc::new(uniform))?;
    grid.par_update_leaves(|t, n, values| -> Result<(), SdfError> {
        for (v, x) in t.leaf_voxels(n)?.zip(values.iter_mut()) {
            *x = u8::from(inside(v)?);
        }
        Ok(())
    })?;
    let tiles: Vec<_> = grid.topology().tile_numbers().collect();
    for n in tiles {
        grid.set_tile(n, 1)?;
    }
    Ok(grid.into_parts().1)
}

#[cfg(test)]
mod tests;
