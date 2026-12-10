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
use crate::offset::{Near, signs};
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
    near: &Near,
    distance: f64,
) -> Result<Hermite, SdfError> {
    let t = once.grid().topology();
    let transform = &once.meta().transform;
    let edge = Edge { near, transform, distance };
    let signs = signs(t, |v| {
        let s = around(operand, v)?;
        let d = near.nearest(edge.corner(v)).map_or(f64::INFINITY, |(d, _)| d);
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
    near: &'a Near,
    transform: &'a [[f64; 4]; 3],
    distance: f64,
}

impl Edge<'_> {
    /// Lattice point `v` in world coordinates.
    fn corner(&self, v: Coord) -> [f64; 3] {
        world(self.transform, v.map(f64::from))
    }

    /// The offset's value at `p` where s is the offset's sign, as near its surface:
    /// negative inside.
    fn value(&self, p: [f64; 3]) -> f64 {
        let d = self.near.nearest(p).map_or(f64::INFINITY, |(d, _)| d);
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
        if let Some((_, q)) = self.near.nearest(p) {
            let away = [0, 1, 2].map(|k| p[k] - q[k]);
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
        Crossing { fraction, normal, group: 0 }
    }
}

#[cfg(test)]
mod tests {
    use brodo::tree::Axis;
    use colino::convert::{Options, convert};
    use colino::mesh::Mesh;

    use super::*;

    /// The box from `lo` to `hi` along each of `turn`'s rows, about the origin, its
    /// triangles counter-clockwise seen from outside.
    fn cuboid(lo: f64, hi: f64, turn: [[f64; 3]; 3]) -> Mesh {
        let corner = |k: usize| {
            let u = [0, 1, 2].map(|a| if k >> a & 1 == 0 { lo } else { hi });
            [0, 1, 2].map(|j| (0..3).map(|i| turn[i][j] * u[i]).sum())
        };
        let triangles = vec![
            [0, 2, 1],
            [1, 2, 3],
            [4, 5, 6],
            [5, 7, 6],
            [0, 1, 4],
            [1, 5, 4],
            [2, 6, 3],
            [3, 6, 7],
            [0, 4, 2],
            [2, 4, 6],
            [1, 3, 5],
            [3, 7, 5],
        ];
        Mesh::new((0..8).map(corner).collect(), triangles).with_unit(Some("mm".to_owned()))
    }

    /// A turn by `a` about z, then by `b` about x: its rows are the box's axes.
    fn turn(a: f64, b: f64) -> [[f64; 3]; 3] {
        let (s, c) = (a.sin(), a.cos());
        let (s2, c2) = (b.sin(), b.cos());
        [[c, s * c2, s * s2], [-s, c * c2, c * s2], [0.0, -s2, c2]]
    }

    /// The Hermite data an opening rebuilds between its offsets, held to what the opening
    /// promises of it (ARCHITECTURE.md §8.6): a box from 0.13 to 4.07 along its axes, as
    /// the lattice's and turned, offset by −0.6 is the box from 0.73 to 3.47, so each
    /// lattice point is inside where it lies within that box, and a box from 0 to 4 offset
    /// by −0.5 has lattice points on its faces, outside where s·d − r is 0, each crossing
    /// lies on it
    /// within the halving's and an `f32`'s rounding, and its normal is the line from the
    /// mesh's nearest point, on the nearest face, turned along its edge out of the inside
    /// end.
    #[test]
    fn an_inward_offsets_hermite_data_is_the_smaller_boxs() {
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let cases = [
            (0.13, 4.07, -0.6, identity),
            (0.13, 4.07, -0.6, turn(0.5, 0.3)),
            (0.0, 4.0, -0.5, identity),
        ];
        for (lo, hi, r, rows) in cases {
            let mesh = cuboid(lo, hi, rows);
            let sdf = Sdf::from_converted(convert(&mesh, &Options::new(0.5)).unwrap()).unwrap();
            let near = Near::new(&mesh).unwrap();
            let set = rebuilt(&sdf, sdf.grid(), &near, r).unwrap();
            let t = set.topology();
            let transform = sdf.meta().transform;
            let at = |v: Coord| world(&transform, v.map(f64::from));
            // A point along the box's axes.
            let local = |p: [f64; 3]| rows.map(|row| (0..3).map(|j| row[j] * p[j]).sum::<f64>());
            let within = |p: [f64; 3]| local(p).iter().all(|x| lo - r < *x && *x < hi + r);
            let (mut points, mut crossings, mut slanted) = (0, 0, 0);
            for n in t.leaf_numbers() {
                let signs = set.signs().leaf(t, n).unwrap();
                for (i, v) in t.leaf_voxels(n).unwrap().enumerate() {
                    let inside = signs[i] == 1;
                    assert_eq!(inside, within(at(v)), "{v:?}");
                    points += usize::from(inside);
                    for (k, axis) in Axis::ALL.into_iter().enumerate() {
                        let Some(c) = set.crossings().get(n, axis, i) else { continue };
                        crossings += 1;
                        let mut w = v;
                        w[k] += 1;
                        let (a, b) = (at(v), at(w));
                        let f = f64::from(c.fraction);
                        let u = local([0, 1, 2].map(|j| a[j] + f * (b[j] - a[j])));
                        // The depth to the box's nearest face, and that face's way out.
                        let (depth, (face, out)) = (0..3)
                            .flat_map(|j| [(u[j] - lo, (j, -1.0)), (hi - u[j], (j, 1.0))])
                            .fold((f64::INFINITY, (0, 0.0)), |m, x| if x.0 < m.0 { x } else { m });
                        assert!((depth + r).abs() < 1e-6, "{v:?} {k}: depth {depth}");
                        // Along the face's line, out of the inside end.
                        let mut want = rows[face].map(|x| out * x);
                        if (inside && want[k] < 0.0) || (!inside && want[k] > 0.0) {
                            want = want.map(|x| -x);
                        }
                        slanted += usize::from(want[k].abs() < 0.99);
                        let got = c.normal.map(f64::from);
                        let near = (0..3).all(|j| (got[j] - want[j]).abs() < 1e-6);
                        assert!(near, "{v:?} {k}: {got:?} {want:?}");
                    }
                }
            }
            assert!(points > 0 && crossings > 0, "{points} {crossings}");
            assert!(rows == identity || slanted > 0, "no normal slanted to its edge");
        }
    }

    /// A lattice point's sign takes the operand's from the mean of the eight voxels around
    /// it (ARCHITECTURE.md §8.6), a zero outside: at a point 1.87 inside the box, its eight
    /// set to values whose mean is above zero, but not any other eight's or count's, or to a
    /// mean of zero, it is outside; set to −1 each, inside.
    #[test]
    fn a_points_sign_is_its_eight_voxels_mean() {
        let (lo, hi, r) = (0.13, 4.07, -0.6);
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let mesh = cuboid(lo, hi, identity);
        let sdf = Sdf::from_converted(convert(&mesh, &Options::new(0.5)).unwrap()).unwrap();
        let near = Near::new(&mesh).unwrap();
        let point = [4, 4, 4];
        let negative = [[1, 1, 1], [0, 0, 0], [1, 1, 0]];
        let skewed: Vec<(Coord, f32)> = (0..8)
            .map(|k| {
                let b = [0, 1, 2].map(|a| k >> a & 1);
                let w = [0, 1, 2].map(|a| point[a] - 1 + b[a]);
                (w, if negative.contains(&b) { -7.0 } else { 5.0 })
            })
            .collect();
        let all = |x: f32| -> Vec<(Coord, f32)> {
            (0..8).map(|k| ([0, 1, 2].map(|a| point[a] - 1 + (k >> a & 1)), x)).collect()
        };
        for (set, inside) in [(skewed, false), (all(0.0), false), (all(-1.0), true)] {
            let mut operand = sdf.grid().clone();
            operand
                .par_update_leaves(|t, n, values| -> Result<(), SdfError> {
                    for (v, value) in t.leaf_voxels(n)?.zip(values.iter_mut()) {
                        if let Some((_, x)) = set.iter().find(|(w, _)| *w == v) {
                            *value = *x;
                        }
                    }
                    Ok(())
                })
                .unwrap();
            let got = rebuilt(&sdf, &operand, &near, r).unwrap();
            let t = got.topology();
            assert_eq!(got.signs().value_at(t, point).unwrap() == 1, inside, "{set:?}");
        }
    }
}
