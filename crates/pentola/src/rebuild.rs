//! The surface between an opening's or a closing's two offsets as Hermite data
//! (ARCHITECTURE.md §8.6, ADR-0064), so that Dual Contouring meshes it with the sharp edges
//! the first offset's distance holds.
//!
//! The first offset by r is the level set s·d = r, d the distance to the operand's mesh and
//! s the operand's sign. A lattice point's sign is that of s·d − r, s from the mean of the
//! operand's eight values around the point, the corner they share. On an edge whose ends'
//! signs differ the crossing is found by halving, where d = |r| and so s is r's sign, and
//! its normal is the direction from the mesh's nearest point, turned along its edge out of
//! the inside end.

use brodo::field::Field;
use brodo::grid::Grid;
use brodo::hermite::{Crossing, Crossings, Hermite};
use brodo::topology::{LeafNumber, Topology};
use brodo::tree::Coord;
use rayon::prelude::*;

use crate::error::SdfError;
use crate::nearest::Nearest;
use crate::offset::signs;
use crate::sdf::{Sdf, world};

/// How many times an edge is halved to find its crossing: a fraction's `f32` holds 24 bits.
const HALVINGS: usize = 24;

/// A leaf's crossings, on x, y and z, each as places ascending and their crossings.
type Leaf = [Vec<(usize, Crossing)>; 3];

/// Hermite data of the surface `once` holds, `operand` offset by `distance` from the mesh
/// `near` searches, on `once`'s topology and lattice.
pub(crate) fn rebuilt(
    once: &Sdf,
    operand: &Grid<f32>,
    near: &Nearest,
    distance: f64,
) -> Result<Hermite, SdfError> {
    let t = once.grid().topology();
    let transform = &once.meta().transform;
    let edge = Edge { near, transform, distance };
    let signs = signs(t, |v| {
        let s = around(operand, v)?;
        // Farther than the offset, a point is on its side whatever its distance.
        let d = near.distance(edge.corner(v), distance.abs());
        Ok((if s < 0.0 { -d } else { d }) - distance < 0.0)
    })?;
    let numbers: Vec<LeafNumber> = t.leaf_numbers().collect();
    let leaves: Vec<Leaf> =
        numbers.par_iter().map(|n| edge.leaf(t, &signs, *n)).collect::<Result<_, SdfError>>()?;
    let mut b = Crossings::builder(t);
    for (n, [x, y, z]) in numbers.iter().zip(&leaves) {
        b.leaf(*n, [x, y, z]).map_err(|_| SdfError::Rebuilt)?;
    }
    let crossings = b.build().map_err(|_| SdfError::Rebuilt)?;
    Hermite::new(t.clone(), signs, crossings, Vec::new()).map_err(|_| SdfError::Rebuilt)
}

/// The mean of `grid`'s values at the eight voxels around lattice point `v`, whose centres
/// lie half a voxel from it along each axis, summed in order of value.
fn around(grid: &Grid<f32>, v: Coord) -> Result<f64, SdfError> {
    let mut values = [0.0; 8];
    for (k, value) in values.iter_mut().enumerate() {
        let w = [0, 1, 2].map(|a| if k >> a & 1 == 0 { v[a].checked_sub(1) } else { Some(v[a]) });
        let [Some(x), Some(y), Some(z)] = w else {
            return Ok(f64::from(grid.field().background()));
        };
        *value = f64::from(grid.value_at([x, y, z])?);
    }
    // Summed in order of value, so that which voxel comes first never rounds the sign.
    values.sort_by(f64::total_cmp);
    Ok(values.iter().sum::<f64>() / 8.0)
}

/// What finds a crossing on an edge: the mesh, the lattice and the offset.
struct Edge<'a> {
    near: &'a Nearest,
    transform: &'a [[f64; 4]; 3],
    distance: f64,
}

impl Edge<'_> {
    /// Lattice point `v` in world coordinates.
    fn corner(&self, v: Coord) -> [f64; 3] {
        world(self.transform, v.map(f64::from))
    }

    /// The offset's value at `p` where s is the offset's sign, as near its surface:
    /// negative inside; as far as can be past the surface.
    fn value(&self, p: [f64; 3]) -> f64 {
        let d = self.near.distance(p, self.distance.abs());
        self.distance.signum() * (d - self.distance.abs())
    }

    /// Leaf `n`'s crossings, on each edge its points own whose ends' signs differ.
    fn leaf(&self, t: &Topology, signs: &Field<u8>, n: LeafNumber) -> Result<Leaf, SdfError> {
        let lower = signs.leaf(t, n)?;
        let mut out: Leaf = Default::default();
        for (axis, list) in out.iter_mut().enumerate() {
            for (i, v) in t.leaf_voxels(n)?.enumerate() {
                let mut w = v;
                let Some(far) = w.get_mut(axis).and_then(|x| x.checked_add(1)) else { continue };
                if let Some(x) = w.get_mut(axis) {
                    *x = far;
                }
                let inside = lower.get(i) == Some(&1);
                if (signs.value_at(t, w)? == 1) != inside {
                    list.push((i, self.crossing(v, w, axis, inside)));
                }
            }
        }
        Ok(out)
    }

    /// The crossing on the edge from `v` to `w` along `axis`, `v`'s end inside or not.
    fn crossing(&self, v: Coord, w: Coord, axis: usize, inside: bool) -> Crossing {
        let (a, b) = (self.corner(v), self.corner(w));
        let at = |f: f64| [0, 1, 2].map(|k| a[k] + f * (b[k] - a[k]));
        let (mut lo, mut hi) = if inside { (0.0, 1.0) } else { (1.0, 0.0) };
        for _ in 0..HALVINGS {
            let mid = 0.5 * (lo + hi);
            if self.value(at(mid)) < 0.0 { lo = mid } else { hi = mid }
        }
        let fraction = 0.5 * (lo + hi);
        let p = at(fraction);
        // The edge's own direction where the mesh gives none.
        let mut normal = [0.0; 3];
        if let Some(x) = normal.get_mut(axis) {
            *x = 1.0;
        }
        if let Some(f) = self.near.nearest(p) {
            let away = [0, 1, 2].map(|k| p[k] - f.point[k]);
            let length = away.iter().map(|x| x * x).sum::<f64>().sqrt();
            if length.is_normal() {
                normal = away.map(|x| x / length);
            }
        }
        // Along the edge, out of the inside end.
        let along = normal.get(axis).copied().unwrap_or(0.0);
        if (inside && along < 0.0) || (!inside && along > 0.0) {
            normal = normal.map(|x| -x);
        }
        #[expect(clippy::cast_possible_truncation, reason = "stored as f32 (ADR-0032)")]
        let (fraction, normal) = (fraction as f32, normal.map(|x| x as f32));
        Crossing::new(fraction, normal, 0)
    }
}

#[cfg(test)]
mod tests;
