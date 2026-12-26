//! What an operation's Hermite data are made with (ARCHITECTURE.md §8.8, ADR-0064): the
//! signs and crossings of a set found leaf by leaf, the surface a crossing's distance is
//! measured to, and where a value crosses zero on an edge.

use brodo::error::{FieldError, HermiteError};
use brodo::field::{Field, LEAF_VOXELS};
use brodo::hermite::{Crossing, Crossings, Hermite};
use brodo::meta::GridMeta;
use brodo::parallel::par_update;
use brodo::topology::{LeafNumber, Location, Topology};
use brodo::tree::{Axis, Coord};
use colino::distance::{cross, sub, unit};
use colino::mesh::Mesh;
use rayon::prelude::*;

use crate::contour::{Options, dual_contour_with};
use crate::error::SdfError;
use crate::nearest::Nearest;
use crate::sdf::{voxel_size, world};

/// How far, in voxels, a voxel's centre lies at most from a point of the edges its lowest
/// corner owns, √3/2 at their ends, rounded up: between the two a distance changes by no
/// more.
pub(crate) const CORNER: f64 = 0.8661;
/// The value, in voxels, within which a crossing is found.
const FOUND: f64 = 1e-8;
/// The most steps to a crossing: every third halves the bracket, so that its width falls
/// below `FOUND` in 81.
const STEPS: usize = 81;
/// How near the surface, in voxels, a point's direction from it is the triangle's normal
/// rather than the difference of two points nearly one.
const TOUCHING: f64 = 1e-6;
/// The part of a unit normal along its edge that is rounding, an `f32`'s at 1: where the
/// edge runs along the surface, its sign says nothing.
const ALONG: f64 = f32::EPSILON as f64 / 2.0;

/// The lattice Hermite data lie on: its transform and voxel size.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lattice<'a> {
    transform: &'a [[f64; 4]; 3],
    /// The voxel size.
    pub(crate) h: f64,
}

impl<'a> Lattice<'a> {
    /// The lattice of `meta`'s transform, refused as `Transform` unless one voxel size
    /// along each axis and a translation.
    pub(crate) fn new(meta: &'a GridMeta) -> Result<Lattice<'a>, SdfError> {
        Ok(Lattice { transform: &meta.transform, h: voxel_size(meta)? })
    }

    /// Lattice point `v` in world coordinates.
    pub(crate) fn corner(&self, v: Coord) -> [f64; 3] {
        world(self.transform, v.map(f64::from))
    }
}

/// An edge of the lattice whose ends' signs differ.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Edge {
    /// Its lower end.
    pub(crate) v: Coord,
    /// Its lower end's place in its leaf.
    pub(crate) place: usize,
    /// Its axis.
    pub(crate) axis: Axis,
    /// Whether its lower end is the inside one.
    pub(crate) inside: bool,
}

impl Edge {
    /// The point at `fraction` of the edge, in world coordinates.
    pub(crate) fn at(&self, lattice: &Lattice<'_>, fraction: f64) -> [f64; 3] {
        let mut p = self.v.map(f64::from);
        if let Some(x) = p.get_mut(self.axis.index()) {
            *x += fraction;
        }
        world(lattice.transform, p)
    }
}

/// A crossing as an operation finds it, its normal of any length but zero, either way.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Raw {
    /// Its place from the edge's lower end.
    pub(crate) fraction: f64,
    /// The surface's normal there.
    pub(crate) normal: [f64; 3],
    /// Its group.
    pub(crate) group: u32,
}

impl Raw {
    /// A set's crossing.
    pub(crate) fn of(c: Crossing) -> Raw {
        let normal = c.normal.map(f64::from);
        Raw { fraction: f64::from(c.fraction), normal, group: c.group }
    }

    /// The crossing of `edge` in brodo's format: its normal of unit length, turned out of
    /// the inside end, the edge's own direction where it has none. A part along the edge
    /// that points into that end by no more than rounding is dropped, the rest kept as it
    /// is, since turning it would point the whole normal into the solid.
    fn stored(self, edge: &Edge) -> Crossing {
        let axis = edge.axis.index();
        let mut n = unit(self.normal).unwrap_or_else(|| {
            let mut n = [0.0; 3];
            if let Some(x) = n.get_mut(axis) {
                *x = 1.0;
            }
            n
        });
        let along = n.get(axis).copied().unwrap_or(0.0);
        if (edge.inside && along < 0.0) || (!edge.inside && along > 0.0) {
            if along.abs() > ALONG {
                n = n.map(|x| -x);
            } else if let Some(x) = n.get_mut(axis) {
                *x = 0.0;
            }
        }
        #[expect(clippy::cast_possible_truncation, reason = "stored as f32 (ADR-0032)")]
        let (fraction, normal) = (self.fraction as f32, n.map(|x| x as f32));
        Crossing::new(fraction, normal, self.group)
    }
}

/// A set over one leaf-sized region: a leaf's signs and crossings, or one sign throughout.
pub(crate) enum Region<'a> {
    /// A leaf of the set.
    Leaf(&'a Crossings, LeafNumber, &'a [u8; LEAF_VOXELS]),
    /// A tile, inside, or the background, outside.
    All(bool),
}

impl<'a> Region<'a> {
    /// `set` over the region whose lowest voxel is `o`.
    pub(crate) fn of(set: &'a Hermite, o: Coord) -> Result<Region<'a>, FieldError> {
        let t = set.topology();
        Ok(match t.locate(o) {
            Location::Leaf(n) => Region::Leaf(set.crossings(), n, set.signs().leaf(t, n)?),
            Location::Tile(n, _) => Region::All(set.signs().tile(t, n)? == 1),
            Location::Background => Region::All(false),
        })
    }

    /// Whether the point at `place` is inside.
    pub(crate) fn inside(&self, place: usize) -> bool {
        match self {
            Region::Leaf(_, _, signs) => signs.get(place) == Some(&1),
            Region::All(inside) => *inside,
        }
    }

    /// The crossing on `edge`, if the set has one there.
    pub(crate) fn crossing(&self, edge: &Edge) -> Option<Crossing> {
        match self {
            Region::Leaf(crossings, n, _) => crossings.get(*n, edge.axis, edge.place),
            Region::All(_) => None,
        }
    }

    /// Whether the point at `fraction` of `edge` is inside: on its lower end's side up to
    /// the set's crossing, and on the other past it.
    pub(crate) fn side(&self, edge: &Edge, fraction: f64) -> bool {
        let lower = self.inside(edge.place);
        match self.crossing(edge) {
            Some(c) => (fraction <= f64::from(c.fraction)) == lower,
            None => lower,
        }
    }
}

/// How an operation gives its result's points and edges, over a leaf-sized region.
pub(crate) trait Rule: Sync {
    /// What it looks up once a region.
    type Region<'a>
    where
        Self: 'a;

    /// The operands over the region whose lowest voxel is `o`.
    fn region(&self, o: Coord) -> Result<Self::Region<'_>, FieldError>;

    /// Whether point `v`, at `place` in its leaf, is inside the result.
    fn inside(&self, r: &Self::Region<'_>, v: Coord, place: usize) -> Result<bool, FieldError>;

    /// The result's crossing on an edge whose ends its signs part.
    fn crossing(&self, r: &Self::Region<'_>, edge: &Edge) -> Result<Raw, FieldError>;
}

/// The Hermite data `rule` gives on `t`, tiles inside and the background outside, with the
/// group table `names`; refused as `Hermite` where they break brodo's format, as the signs
/// of a leaf's edge do that differ beside a tile or the background.
pub(crate) fn made<R: Rule>(
    t: &Topology,
    names: Vec<String>,
    rule: &R,
) -> Result<Hermite, SdfError> {
    gathered(t, names, rule).map_err(|_| SdfError::Hermite)
}

/// The data [`made`] gives, or what brodo refuses of them.
fn gathered<R: Rule>(t: &Topology, names: Vec<String>, rule: &R) -> Result<Hermite, HermiteError> {
    let mut signs = Field::new(t, 0_u8);
    par_update(t, &mut signs, |n, out| {
        let region = rule.region(t.leaf_origin(n)?)?;
        for (place, (v, x)) in t.leaf_voxels(n)?.zip(out.iter_mut()).enumerate() {
            *x = u8::from(rule.inside(&region, v, place)?);
        }
        Ok::<(), HermiteError>(())
    })?;
    for n in t.tile_numbers() {
        signs.set_tile(t, n, 1)?;
    }
    let numbers: Vec<LeafNumber> = t.leaf_numbers().collect();
    let leaves: Vec<Leaf> = numbers
        .par_iter()
        .map(|n| crossed(t, &signs, *n, rule))
        .collect::<Result<_, HermiteError>>()?;
    let mut b = Crossings::builder(t);
    for (n, [x, y, z]) in numbers.iter().zip(&leaves) {
        b.leaf(*n, [x, y, z])?;
    }
    Hermite::new(t.clone(), signs, b.build()?, names)
}

/// A leaf's crossings, on x, y and z, each as places ascending and their crossings.
type Leaf = [Vec<(usize, Crossing)>; 3];

/// Leaf `n`'s crossings, on each edge its points own whose ends' signs differ.
fn crossed<R: Rule>(
    t: &Topology,
    signs: &Field<u8>,
    n: LeafNumber,
    rule: &R,
) -> Result<Leaf, HermiteError> {
    let region = rule.region(t.leaf_origin(n)?)?;
    let own = signs.leaf(t, n)?;
    let mut out: Leaf = Default::default();
    for ((list, axis), step) in out.iter_mut().zip(Axis::ALL).zip([1, 8, 64]) {
        for (place, (v, sign)) in t.leaf_voxels(n)?.zip(own).enumerate() {
            let mut w = v;
            let x = w.get_mut(axis.index()).map(|x| (*x & 7 == 7, x));
            let far = match x {
                Some((false, _)) => own.get(place + step).copied().unwrap_or(0),
                // Past brodo's coordinates lies the background.
                Some((true, x)) => match x.checked_add(1) {
                    Some(next) => {
                        *x = next;
                        signs.value_at(t, w)?
                    }
                    None => 0,
                },
                None => 0,
            };
            if far != *sign {
                let edge = Edge { v, place, axis, inside: *sign == 1 };
                list.push((place, rule.crossing(&region, &edge)?.stored(&edge)));
            }
        }
    }
    Ok(out)
}

/// A value at a point, negative inside, its gradient there, and the group of the face it is
/// the distance to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hit {
    /// The value.
    pub(crate) value: f64,
    /// Its gradient, or at the surface its triangle's normal; zero where it is not known.
    pub(crate) normal: [f64; 3],
    /// The face's group.
    pub(crate) group: u32,
}

/// Hermite data's surface as the operations measure from it, Dual Contouring's mesh
/// unrepaired, searched for its nearest point and that point's normal and group.
pub(crate) struct Surface {
    mesh: Mesh,
    near: Nearest,
    h: f64,
}

impl Surface {
    /// The surface of `set` on `meta`'s lattice.
    pub(crate) fn new(set: &Hermite, meta: &GridMeta) -> Result<Surface, SdfError> {
        let mesh = dual_contour_with(set, meta, &Options::new().with_repair(false))?;
        let near = Nearest::over(&mesh)?;
        Ok(Surface { mesh, near, h: voxel_size(meta)? })
    }

    /// The search alone.
    pub(crate) fn near(&self) -> &Nearest {
        &self.near
    }

    /// The search alone, the mesh given up.
    pub(crate) fn into_near(self) -> Nearest {
        self.near
    }

    /// The distance from `p`, below zero when `inside`; as far as can be where the surface
    /// lies farther than `most`.
    pub(crate) fn hit(&self, p: [f64; 3], inside: bool, most: f64) -> Hit {
        let s = if inside { -1.0 } else { 1.0 };
        let Some(f) = self.near.within(p, most) else {
            return Hit { value: s * f64::INFINITY, normal: [0.0; 3], group: 0 };
        };
        let face = usize::try_from(f.triangle).unwrap_or(usize::MAX);
        let normal = if f.distance > TOUCHING * self.h {
            sub(p, f.point).map(|x| s * x / f.distance)
        } else {
            self.normal(face)
        };
        Hit { value: s * f.distance, normal, group: self.mesh.group(face) }
    }

    /// The unit normal of triangle `face`, out of the solid; zero for one with no area.
    fn normal(&self, face: usize) -> [f64; 3] {
        let corner =
            |i: u32| usize::try_from(i).ok().and_then(|i| self.mesh.vertices.get(i)).copied();
        let corners = self.mesh.triangles.get(face).map(|t| t.map(corner));
        let Some([Some(a), Some(b), Some(c)]) = corners else { return [0.0; 3] };
        unit(cross(sub(b, a), sub(c, a))).unwrap_or([0.0; 3])
    }
}

/// Where on `edge` the value `at` gives crosses zero, and what it gives there: by Newton's
/// method, held to a bracket its signs narrow from the edge's ends, a step past the bracket
/// and every third halving it, so that no kink holds it. Of several crossings, one.
pub(crate) fn root<T>(
    edge: &Edge,
    h: f64,
    at: impl Fn(f64) -> T,
    hit: impl Fn(&T) -> Hit,
) -> (f64, T) {
    let (mut inside, mut outside) = if edge.inside { (0.0, 1.0) } else { (1.0, 0.0) };
    let mut fraction = 0.5;
    let mut found = at(fraction);
    for step in 0..STEPS {
        let here = hit(&found);
        if here.value < 0.0 {
            inside = fraction
        } else {
            outside = fraction
        }
        if here.value.abs() <= FOUND * h || f64::abs(outside - inside) <= FOUND {
            break;
        }
        let slope = here.normal.get(edge.axis.index()).copied().unwrap_or(0.0) * h;
        let next = fraction - here.value / slope;
        let within = next > f64::min(inside, outside) && next < f64::max(inside, outside);
        fraction = if within && step % 3 != 2 { next } else { f64::midpoint(inside, outside) };
        found = at(fraction);
    }
    (fraction, found)
}

#[cfg(test)]
mod tests;
