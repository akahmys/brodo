//! Hermite data from a mesh, in brodo's format (ARCHITECTURE.md §5.1, ADR-0030, ADR-0032):
//! signs on the corners of a conversion's voxels, and on each edge whose ends differ, where
//! the mesh crosses it, its normal and its group.
//!
//! A leaf point's sign is found as the conversion found its voxels' (`Converted::sign`):
//! the winding number's, at the conversion's accuracy, or the parity count's; a point at distance
//! zero from the mesh is inside. Tiles, inside regions, are inside, and the
//! background outside. Signs are found first, then each edge whose stored signs differ is
//! tested against every triangle with area near it (`intersect::crossing`): the hit nearest
//! the edge's inside end is kept, the lowest triangle number of equals, and at an inside end
//! on the mesh the crossing lies exactly there, whether or not the edge, grazing the mesh,
//! hits it. Where no triangle is hit otherwise, near a hole, an overlap, or by the
//! approximate winding number, the triangle with area nearest the edge gives the data, at
//! the edge's point nearest it; such edges are counted. The normal is the
//! triangle's, turned to point from the inside end out where it is not perpendicular to the
//! edge; the group is the triangle's. Values are found in `f64` and stored in `f32`, each
//! point and edge on its own, so the bytes do not depend on the thread count.
//!
//! A badly oriented mesh can move the winding number's inside away from the mesh: within
//! the band its false surface shows as unhit edges; beyond it, signs would differ across
//! an edge no leaf point owns, and the mesh is refused (ADR-0030, B-016).

use brodo::error::{FieldError, Rule};
use brodo::field::{Field, LEAF_VOXELS};
use brodo::hermite::{Crossing, Crossings, Hermite};
use brodo::meta::{GridMeta, SDF_KEY};
use brodo::parallel::{par_reduce, par_update};
use brodo::topology::{LeafNumber, Location, Topology};
use brodo::tree::Coord;

use crate::bvh::Bvh;
use crate::convert::Converted;
use crate::distance::{Point, cross, has_area, sub, unit};
use crate::error::HermiteError;
use crate::inside::{Inside, Lattice, Voxels, voxels};
use crate::intersect::crossing;
use crate::mesh::Mesh;
use crate::region::{Region, Source};
use crate::winding::Winding;

/// A mesh's Hermite data, with the count of crossed edges no triangle was hit on.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Produced {
    /// The set, in brodo's format.
    pub set: Hermite,
    /// The set's metadata, to write it with (`Hermite::entries`): named `hermite`, on the
    /// conversion's lattice, in its unit, without the SDF convention's key.
    pub meta: GridMeta,
    /// Crossed edges whose data came from the nearest triangle, none being hit.
    pub unhit: u64,
}

/// How the sign of a point no leaf holds is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Beyond {
    /// Its tile's or the background's, the topology being the whole conversion's.
    Stored,
    /// Found as a leaf's is: a region converted alone does not hold what lies past it.
    Found,
}

/// What a set's signs and crossings are found from.
struct Making<'a> {
    mesh: &'a Mesh,
    bvh: &'a Bvh,
    inside: Inside<'a>,
    t: &'a Topology,
    lattice: Lattice,
    beyond: Beyond,
}

impl Making<'_> {
    /// The sign of point `v`, at `p`: 1 inside.
    fn sign(&self, inside: &mut Voxels<'_>, v: Coord, p: Point) -> u8 {
        // A point on the mesh is inside whatever the sign asked for, as `Inside::at` takes it.
        // A triangle with no area holds no surface: it neither signs a point on it nor gives a
        // crossing a normal (ADR-0027's amendment of 2026-12-16).
        u8::from(self.bvh.touches(p, has_area) || inside.off_mesh(v, p))
    }

    /// The sign and place of the point after `v` along `axis`. Beyond the `i32` range lies
    /// the background, sign 0, as brodo takes it.
    fn after(
        &self,
        signs: &Field<u8>,
        inside: &mut Voxels<'_>,
        axis: usize,
        v: Coord,
    ) -> Result<(u8, Point), FieldError> {
        let mut w = v;
        if let Some(c) = v[axis].checked_add(1) {
            w[axis] = c;
            let p = self.lattice.world(w);
            let held =
                self.beyond == Beyond::Stored || matches!(self.t.locate(w), Location::Leaf(_));
            let sign = if held { signs.value_at(self.t, w)? } else { self.sign(inside, w, p) };
            return Ok((sign, p));
        }
        let mut p = v.map(f64::from);
        p[axis] += 1.0;
        Ok((0, self.lattice.at(p)))
    }
}

/// The triangle's unit normal, by its corners' order; zero for one with no area.
fn normal(t: [Point; 3]) -> Point {
    let [a, b, c] = t;
    unit(cross(sub(b, a), sub(c, a))).unwrap_or([0.0; 3])
}

/// What the search finds on one edge: its fraction, its triangle, and whether one was hit.
#[derive(Debug, Clone, Copy)]
struct Found {
    fraction: f64,
    triangle: u32,
    hit: bool,
}

/// The crossing on the edge from `a` to `b`, the lower end inside when `lower_inside`.
fn find(bvh: &Bvh, a: Point, b: Point, lower_inside: bool) -> Option<Found> {
    let mut best: Option<(f64, u32)> = None;
    // A triangle with no area is never crossed (`crossing`), so each one hit has a normal.
    for i in bvh.near_segment(a, b) {
        let Some(t) = bvh.corners(i) else { continue };
        let Some(s) = crossing(a, b, t) else { continue };
        // Nearest the inside end; candidates come in ascending order, so the first of
        // equals stays.
        let better = best.is_none_or(|(b, _)| if lower_inside { s < b } else { s > b });
        if better {
            best = Some((s, i));
        }
    }
    if let Some((fraction, triangle)) = best {
        return Some(Found { fraction, triangle, hit: true });
    }
    // None hit: the triangle with area nearest the edge, the lowest of equals.
    let near = bvh.nearest_segment(a, b, has_area);
    near.map(|(fraction, _, triangle)| Found { fraction, triangle, hit: false })
}

/// Hermite data for `mesh` on its conversion `c`, signs by `c`'s sign and winding numbers at
/// its accuracy, as `c` was made.
pub fn hermite(mesh: &Mesh, c: &Converted) -> Result<Produced, HermiteError> {
    // Before the tree is built, which the mesh's size decides the time of.
    mesh.check_groups()?;
    c.lattice().ok_or(HermiteError::Transform)?;
    Source::new(mesh)?.hermite(c)
}

/// `hermite`, the mesh's tree given: one serves the winding number, the crossings and the
/// nearest triangles.
pub(crate) fn whole(
    mesh: &Mesh,
    winding: &Winding,
    c: &Converted,
) -> Result<Produced, HermiteError> {
    let making = Making {
        mesh,
        bvh: winding.bvh(),
        inside: Inside::new(winding, c.sign, c.accuracy),
        t: &c.topology,
        lattice: c.lattice().ok_or(HermiteError::Transform)?,
        beyond: Beyond::Stored,
    };
    let (signs, crossings, unhit) = made(&making)?;
    let names = mesh.group_names.clone();
    let set = Hermite::new(c.topology.clone(), signs, crossings, names).map_err(|e| {
        if let brodo::error::HermiteError::Violation { at: Some(at), rule: Rule::Owner, .. } = e {
            HermiteError::SignOutsideBand(at)
        } else {
            HermiteError::Format(e)
        }
    })?;
    let mut meta = c.meta.clone();
    meta.name = "hermite".to_owned();
    meta.extra.remove(SDF_KEY);
    Ok(Produced { set, meta, unhit })
}

/// A region's signs and crossings and its count of edges no triangle was hit on, the mesh's
/// tree given.
pub(crate) fn part(
    mesh: &Mesh,
    winding: &Winding,
    r: &Region,
) -> Result<(Field<u8>, Crossings, u64), HermiteError> {
    made(&Making {
        mesh,
        bvh: winding.bvh(),
        inside: Inside::new(winding, r.sign, r.accuracy),
        t: &r.topology,
        lattice: Lattice::of(&r.meta).ok_or(HermiteError::Transform)?,
        beyond: Beyond::Found,
    })
}

/// The signs, the crossings, and how many of those came from no hit.
fn made(m: &Making<'_>) -> Result<(Field<u8>, Crossings, u64), HermiteError> {
    m.mesh.check_groups()?;
    let signs = signs(m)?;
    let mut unhit = 0_u64;
    let mut axes = Vec::with_capacity(3);
    for axis in 0..3 {
        let (crossings, missed) = crossings(m, &signs, axis)?;
        unhit += missed;
        axes.push(crossings);
    }
    let crossings = gathered(m.t, &axes)?;
    Ok((signs, crossings, unhit))
}

/// Each axis's crossings, in leaf and place order, built into a set's crossings leaf by leaf.
fn gathered(t: &Topology, axes: &[Vec<Placed>]) -> Result<Crossings, HermiteError> {
    let mut b = Crossings::builder(t);
    let mut rest: Vec<&[Placed]> = axes.iter().map(Vec::as_slice).collect();
    for n in t.leaf_numbers() {
        let mut lists: [Vec<(usize, Crossing)>; 3] = Default::default();
        for (list, axis) in lists.iter_mut().zip(rest.iter_mut()) {
            let here = axis.iter().take_while(|(m, _, _)| *m == n).count();
            let (mine, after) = axis.split_at(here);
            list.extend(mine.iter().map(|(_, i, c)| (*i, *c)));
            *axis = after;
        }
        let [x, y, z] = &lists;
        b.leaf(n, [x, y, z]).map_err(HermiteError::Format)?;
    }
    b.build().map_err(HermiteError::Format)
}

/// A crossing on a leaf point's edge: the leaf, the point's index in it, and the crossing.
type Placed = (LeafNumber, usize, Crossing);

/// The triangle with area holding `p` whose normal lies most along `axis`, the edge's, the
/// lowest-numbered of equals, if `p` is on one: at an edge or a corner of the mesh, the face
/// the edge leaves through rather than one along it (ADR-0030's amendment of 2026-12-16);
/// a triangle with no area has no normal to give.
fn on_mesh(bvh: &Bvh, p: Point, axis: usize) -> Option<u32> {
    let mut best: Option<(f64, u32)> = None;
    bvh.each_touching(p, has_area, |i| {
        let along =
            bvh.corners(i).map_or(0.0, |t| normal(t).get(axis).copied().unwrap_or(0.0).abs());
        let better = best.is_none_or(|(a, j)| along.total_cmp(&a).then(j.cmp(&i)).is_gt());
        if better {
            best = Some((along, i));
        }
        false
    });
    best.map(|(_, i)| i)
}

/// Each leaf point's sign, tiles inside, the background outside.
fn signs(m: &Making<'_>) -> Result<Field<u8>, HermiteError> {
    let mut signs = Field::new(m.t, 0_u8);
    par_update(m.t, &mut signs, |n, values| {
        let mut inside = m.inside.voxels();
        for (v, x) in voxels(m.t, n)?.zip(values) {
            *x = m.sign(&mut inside, v, m.lattice.world(v));
        }
        Ok::<(), FieldError>(())
    })?;
    for n in m.t.tile_numbers() {
        signs.set_tile(m.t, n, 1)?;
    }
    Ok(signs)
}

/// The crossings on one axis's edges, in leaf and place order, and how many came from no
/// hit.
fn crossings(
    m: &Making<'_>,
    signs: &Field<u8>,
    axis: usize,
) -> Result<(Vec<Placed>, u64), HermiteError> {
    // Each leaf's crossed edges, by voxel index, in leaf order: crossings are few beside the
    // leaves' voxels, so none is kept for an edge with none.
    let leaf = |n, lower: &[u8; LEAF_VOXELS]| leaf_crossed(m, signs, axis, n, lower);
    let mut found = par_reduce(m.t, signs, Ok(Vec::new()), leaf, |all, mine| {
        let (mut all, mine) = (all?, mine?);
        all.extend(mine);
        Ok::<_, FieldError>(all)
    })??;
    found.sort_unstable_by_key(|(n, i, _)| (*n, *i));
    let mut c = Vec::with_capacity(found.len());
    let mut unhit = 0_u64;
    for (n, i, f) in found {
        let inside = signs.leaf(m.t, n)?.get(i).copied().unwrap_or(0);
        unhit += u64::from(!f.hit);
        c.push((n, i, stored(m, axis, inside == 1, &f)));
    }
    Ok((c, unhit))
}

/// What the search finds on leaf `n`'s edges along `axis` whose ends differ in sign, each
/// with its point's index in the leaf; `lower` are the signs of the leaf's points.
fn leaf_crossed(
    m: &Making<'_>,
    signs: &Field<u8>,
    axis: usize,
    n: LeafNumber,
    lower: &[u8; LEAF_VOXELS],
) -> Result<Vec<(LeafNumber, usize, Found)>, FieldError> {
    let mut out = Vec::new();
    let mut past = m.inside.voxels();
    for (i, (v, inside)) in voxels(m.t, n)?.zip(lower).enumerate() {
        let (far, b) = m.after(signs, &mut past, axis, v)?;
        if far == *inside {
            continue;
        }
        let a = m.lattice.world(v);
        let lower_inside = *inside == 1;
        let Some(mut f) = find(m.bvh, a, b, lower_inside) else { continue };
        // An inside end on the mesh holds the crossing exactly, though the edge may only
        // graze the mesh there and hit nothing; it is not counted as unhit, and takes the
        // normal and group of the triangle holding it, not of one farther along.
        let (end, fraction) = if lower_inside { (a, 0.0) } else { (b, 1.0) };
        if let Some(triangle) = on_mesh(m.bvh, end, axis) {
            f = Found { fraction, triangle, hit: true };
        }
        out.push((n, i, f));
    }
    Ok(out)
}

/// The crossing the set holds for what the search found on an edge along `axis`, its lower
/// end inside when `lower_inside`: the triangle's group, and its normal turned out of the
/// inside end.
fn stored(m: &Making<'_>, axis: usize, lower_inside: bool, f: &Found) -> Crossing {
    let mut out = m.bvh.corners(f.triangle).map_or([0.0; 3], normal);
    // Out of the inside end: along +axis when the lower end is inside.
    let inward = if lower_inside { out[axis] < 0.0 } else { out[axis] > 0.0 };
    if inward {
        out = out.map(|x| -x);
    }
    #[expect(clippy::cast_possible_truncation, reason = "stored as f32 (ADR-0030)")]
    let (fraction, normal) = (f.fraction as f32, out.map(|x| x as f32));
    let group = m.mesh.group(usize::try_from(f.triangle).unwrap_or(usize::MAX));
    Crossing::new(fraction, normal, group)
}
