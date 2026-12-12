//! The generalised winding number of a mesh at a point (ARCHITECTURE.md §5.1, ADR-0027):
//! the sum of its triangles' signed solid angles over 4π, after Jacobson, Kavan and
//! Sorkine-Hornung (2013); 1 inside a closed, outward-facing surface, 0 outside, and in
//! between where the surface is open or overlaps itself. A triangle's solid angle is van
//! Oosterom and Strackee's (their equation 6).
//!
//! The approximation is Barill, Dickson, Schmidt, Levin and Jacobson's (2018, Algorithm 1):
//! on the tree of boxes, a node farther than β times its radius is taken whole, by the
//! Taylor expansion to second order of the dipole field of its triangles about their
//! area-weighted centre (equations 18 to 20, coefficients by appendix B, derivatives by
//! appendix A); a nearer one is opened, and a leaf's triangles summed exactly.
//!
//! Both are worked in `f64`: they hold for a mesh whose size lies between 10⁻⁷⁵ and 10⁷⁵,
//! and the exact sum alone between 10⁻¹⁰⁰ and 10¹⁰⁰, measured on a sphere at the powers of
//! ten in steps of five (2026-10-27; the approximation's again on 2026-12-03, B-028).
//! Beyond, the approximation gives NaN or a wrong value, and the exact sum 0 or NaN; a
//! conversion takes its signs from them, whatever its voxel size.

use std::f64::consts::PI;

use crate::bvh::Bvh;
use crate::distance::{Point, area, centroid, cross, dot, length as norm, sub};
use crate::error::MeshError;
use crate::mesh::Mesh;

/// The signed solid angle of triangle `t` seen from `p`.
pub fn solid_angle(p: Point, t: [Point; 3]) -> f64 {
    let [a, b, c] = t.map(|v| sub(v, p));
    let (la, lb, lc) = (norm(a), norm(b), norm(c));
    let det = dot(a, cross(b, c));
    let den = la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb;
    2.0 * det.atan2(den)
}

/// A node's far-field expansion: about `centre`, holding every triangle within `radius`;
/// the area-weighted normals' sum, and their first and second moments about the centre
/// contracted once, so that `at` takes a few products a point (B-028, ADR-0027): the first
/// moment's trace and its quadratic form's six coefficients, the second moment's sum over
/// each pair of equal indices, and its cubic form's ten coefficients.
#[derive(Debug, Clone, Copy)]
struct Expansion {
    centre: Point,
    radius: f64,
    normal: Point,
    trace: f64,
    quadratic: [f64; 6],
    linear: Point,
    cubic: [f64; 10],
}

/// The index pairs of a symmetric quadratic form, in the order of `Expansion::quadratic`.
const PAIRS: [[usize; 2]; 6] = [[0, 0], [1, 1], [2, 2], [0, 1], [1, 2], [2, 0]];

/// The sorted index triples of a symmetric cubic form, in the order of `Expansion::cubic`.
const TRIPLES: [[usize; 3]; 10] = [
    [0, 0, 0],
    [1, 1, 1],
    [2, 2, 2],
    [0, 0, 1],
    [0, 0, 2],
    [0, 1, 1],
    [1, 1, 2],
    [0, 2, 2],
    [1, 2, 2],
    [0, 1, 2],
];

/// Sums a triangle's corners, or the midpoints of its edges, less `c`, in fixed order.
fn shifted(points: [Point; 3], c: Point) -> [Point; 3] {
    points.map(|p| sub(p, c))
}

impl Expansion {
    fn of(triangles: &[[Point; 3]]) -> Expansion {
        let area = |t: &[Point; 3]| area(*t);
        let mid = |t: &[Point; 3]| centroid(*t);
        let total: f64 = triangles.iter().map(area).sum();
        let mut centre = [0.0; 3];
        for t in triangles {
            // Weighted by area; by corners alone when the triangles have none.
            let (w, m) = if total > 0.0 {
                (area(t) / total, mid(t))
            } else {
                (1.0 / triangles.len() as f64, mid(t))
            };
            for k in 0..3 {
                centre[k] += w * m[k];
            }
        }
        let (mut radius, mut normal) = (0.0_f64, [0.0; 3]);
        let mut first = [[0.0; 3]; 3];
        let mut second = [[[0.0; 3]; 3]; 3];
        for t in triangles {
            for v in t {
                radius = radius.max(norm(sub(*v, centre)));
            }
            // The area-weighted normal, half the edges' cross product.
            let an = cross(sub(t[1], t[0]), sub(t[2], t[0])).map(|x| x / 2.0);
            let d = sub(mid(t), centre);
            let edges = [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]]
                .map(|[u, v]| [0, 1, 2].map(|k| (u[k] + v[k]) / 2.0));
            let m = shifted(edges, centre);
            for i in 0..3 {
                normal[i] += an[i];
                for j in 0..3 {
                    first[i][j] += d[i] * an[j];
                    let c_ij = (m[0][i] * m[0][j] + m[1][i] * m[1][j] + m[2][i] * m[2][j]) / 3.0;
                    for (k, a) in an.iter().enumerate() {
                        second[i][j][k] += c_ij * a;
                    }
                }
            }
        }
        Expansion::contracted(centre, radius, normal, &first, &second)
    }

    /// The expansion of moments `first` and `second` about `centre`, contracted once.
    fn contracted(
        centre: Point,
        radius: f64,
        normal: Point,
        first: &[[f64; 3]; 3],
        second: &[[[f64; 3]; 3]; 3],
    ) -> Expansion {
        let s = |[i, j, k]: [usize; 3]| second[i][j][k];
        Expansion {
            centre,
            radius,
            normal,
            trace: first[0][0] + first[1][1] + first[2][2],
            // Off the diagonal, both orders of a pair.
            quadratic: PAIRS
                .map(|[i, j]| if i == j { first[i][j] } else { first[i][j] + first[j][i] }),
            linear: [0, 1, 2]
                .map(|m| (0..3).map(|j| s([m, j, j]) + s([j, m, j]) + s([j, j, m])).sum()),
            // Each triple's distinct orders: one, three or six.
            cubic: TRIPLES.map(|[i, j, k]| {
                let mut orders = [[i, j, k], [i, k, j], [j, i, k], [j, k, i], [k, i, j], [k, j, i]];
                orders.sort_unstable();
                let mut sum = 0.0;
                for (n, o) in orders.iter().enumerate() {
                    if n == 0 || orders.get(n - 1) != Some(o) {
                        sum += s(*o);
                    }
                }
                sum
            }),
        }
    }

    /// The expansion's winding number at `q`: Barill et al.'s equations 18 to 20 with the
    /// Kronecker deltas of their derivatives (appendix A) summed out, the dipole term, the
    /// first moment's and the second's.
    fn at(&self, q: Point) -> f64 {
        // Taken along the unit direction u, so that no power of the distance above the
        // fourth is formed: d⁷ overflows for a mesh of 10⁴⁵ where d⁴ does not.
        let r = sub(self.centre, q);
        let d = dot(r, r).sqrt();
        let u = r.map(|x| x / d);
        let g2 = 4.0 * PI * d * d;
        let (g3, g4) = (g2 * d, g2 * d * d);
        let quadratic: f64 =
            self.quadratic.iter().zip(PAIRS).map(|(c, [i, j])| c * (u[i] * u[j])).sum();
        let cubic: f64 =
            self.cubic.iter().zip(TRIPLES).map(|(c, [i, j, k])| c * (u[i] * u[j] * u[k])).sum();
        dot(self.normal, u) / g2
            + (self.trace - 3.0 * quadratic) / g3
            + 0.5 * (15.0 * cubic - 3.0 * dot(self.linear, u)) / g4
    }
}

/// How the winding number is found.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Accuracy {
    /// Every triangle's solid angle, summed.
    Exact,
    /// Barill et al.'s approximation: a node farther than `beta` times its radius taken
    /// whole. They report β = 2 thresholds at 1/2 as the exact sum does; how far the
    /// number lies from the exact sum is not promised.
    Approximate {
        /// The accuracy parameter, β: finite and positive, or a conversion is refused with
        /// `ConvertError::BadOption`.
        beta: f64,
    },
}

/// A mesh prepared for its winding number.
#[derive(Debug, Clone)]
pub struct Winding {
    bvh: Bvh,
    expansions: Vec<Expansion>,
}

impl Winding {
    /// Prepares `mesh`: its tree of boxes and each node's expansion. A triangle naming a
    /// vertex the mesh lacks is refused.
    pub fn new(mesh: &Mesh) -> Result<Winding, MeshError> {
        let bvh = Bvh::new(mesh)?;
        let expansions = bvh
            .nodes
            .iter()
            .map(|n| {
                let mine: Vec<[Point; 3]> = bvh
                    .order
                    .get(n.first..n.first + n.count)
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(|i| {
                        bvh.corners.get(usize::try_from(*i).unwrap_or(usize::MAX)).copied()
                    })
                    .collect();
                Expansion::of(&mine)
            })
            .collect();
        Ok(Winding { bvh, expansions })
    }

    /// The tree of boxes the winding number walks.
    pub fn bvh(&self) -> &Bvh {
        &self.bvh
    }

    /// The mesh's triangles, by their corners.
    pub(crate) fn triangles(&self) -> &[[Point; 3]] {
        &self.bvh.corners
    }

    /// The distance from `q` to the nearest triangle; nothing for a mesh with none.
    pub(crate) fn nearest(&self, q: Point) -> Option<f64> {
        self.bvh.nearest(q).map(|(d, _)| d)
    }

    /// The box holding every triangle, its least and greatest corner; nothing for a mesh
    /// with none.
    pub fn bounds(&self) -> Option<(Point, Point)> {
        self.bvh.bounds()
    }

    /// The winding number at `q`.
    pub fn number(&self, q: Point, accuracy: Accuracy) -> f64 {
        match accuracy {
            Accuracy::Exact => {
                self.bvh.corners.iter().map(|t| solid_angle(q, *t)).sum::<f64>() / (4.0 * PI)
            }
            Accuracy::Approximate { beta } => self.approximate(q, beta),
        }
    }

    fn approximate(&self, q: Point, beta: f64) -> f64 {
        let mut w = 0.0;
        let mut stack = vec![0_usize];
        while let Some(id) = stack.pop() {
            let (Some(node), Some(e)) = (self.bvh.nodes.get(id), self.expansions.get(id)) else {
                continue;
            };
            if node.count == 0 {
                continue;
            }
            if norm(sub(q, e.centre)) > beta * e.radius {
                w += e.at(q);
            } else if node.children == 0 {
                let ids = self.bvh.order.get(node.first..node.first + node.count).unwrap_or(&[]);
                for i in ids {
                    if let Some(t) = self.bvh.corners.get(usize::try_from(*i).unwrap_or(usize::MAX))
                    {
                        w += solid_angle(q, *t) / (4.0 * PI);
                    }
                }
            } else {
                let (a, b) = (node.children, node.children + 1);
                debug_assert!(a > id && b > id, "a child lies after its parent");
                stack.extend([b, a]);
            }
        }
        w
    }
}

#[cfg(test)]
mod tests;
