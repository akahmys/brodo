//! The sign that does not depend on orientation (ARCHITECTURE.md §5.1, ADR-0027): a point
//! is inside where most of the three lines through it along the axes cross the mesh an
//! odd number of times, by Nooruddin and Turk's parity count (IEEE TVCG 9(2), 2003, §3.1).
//! A line crossing an odd number of times passes through a hole and does not vote; a tie
//! is outside.
//!
//! Each line is tested against the triangles whose boxes meet it, as Woop, Benthin and
//! Wald's test does after its shear (JCGT 2(1), 2013), which along an axis is no shear: the
//! triangle is moved so that the line is the origin of the plane across it, and each edge
//! is a 2D edge function of its corners. A line exactly on an edge or a corner, an edge
//! function of exactly 0, takes the sign the function has with the line moved by (ε, ε²)
//! across itself, so that it is inside exactly the triangles the moved line is inside: an
//! edge's two triangles count once between them, a corner's fan once, and a line grazing a
//! fold none or twice. A triangle seen edge on is not crossed.

use std::collections::BTreeMap;

use brodo::tree::Coord;

use crate::bvh::Bvh;
use crate::distance::{Point, has_area};
use crate::intersect::edge;

/// The sign at the plane's origin of the edge from `a` to `b`: of (b − a) × (o − a), the
/// function exactly 0 decided by the line moved by (ε, ε²), whose first-order term is
/// −(b_y − a_y) ε and whose second is (b_x − a_x) ε².
fn side(a: [f64; 2], b: [f64; 2]) -> i8 {
    let sign = |x: f64| {
        if x > 0.0 {
            1
        } else if x < 0.0 {
            -1
        } else {
            0
        }
    };
    let e = edge(a[0], b[1], a[1], b[0]);
    if e != 0.0 {
        return sign(e);
    }
    let dy = b[1] - a[1];
    if dy != 0.0 {
        return -sign(dy);
    }
    sign(b[0] - a[0])
}

/// A triangle a line along an axis crosses: each corner's weight, the signed area its
/// opposite edge spans with the line in the plane across the axis, each corner's place
/// along the axis, and the weights' sum.
#[derive(Debug, Clone, Copy)]
struct Crossed {
    w: [f64; 3],
    along: [f64; 3],
    det: f64,
}

impl Crossed {
    /// The crossing's height along the axis above the line's point at `at` on it.
    fn above(&self, at: f64) -> f64 {
        let [a, b, c] = self.along.map(|x| x - at);
        (self.w[0] * a + self.w[1] * b + self.w[2] * c) / self.det
    }
}

/// Whether the line through `p` along axis `k` crosses triangle `t`, by `p`'s coordinates
/// across the axis alone.
fn crossed(p: Point, k: usize, t: [Point; 3]) -> Option<Crossed> {
    // Moved to the line, a triangle's corners on a line may round off it: it is refused by
    // its own corners first.
    if !has_area(t) {
        return None;
    }
    let (kx, ky) = ((k + 1) % 3, (k + 2) % 3);
    let [a, b, c] = t.map(|c| [c[kx] - p[kx], c[ky] - p[ky]]);
    let s = [side(a, b), side(b, c), side(c, a)];
    if !(s[0] == s[1] && s[1] == s[2]) || s[0] == 0 {
        return None;
    }
    let area = |u: [f64; 2], v: [f64; 2]| edge(u[0], v[1], u[1], v[0]);
    let w = [area(b, c), area(c, a), area(a, b)];
    let det = w[0] + w[1] + w[2];
    if det == 0.0 {
        return None;
    }
    Some(Crossed { w, along: t.map(|c| c[k]), det })
}

/// Where the line through `p` along axis `k` crosses triangle `t`, as its height along the
/// axis above `p`; nothing where it does not.
#[cfg(test)]
fn height(p: Point, k: usize, t: [Point; 3]) -> Option<f64> {
    crossed(p, k, t).map(|c| c.above(p[k]))
}

/// The triangles one line along an axis crosses, found once for every point on it.
#[derive(Debug)]
struct Line {
    crossed: Vec<Crossed>,
}

impl Line {
    /// The line through `p` along axis `k`, run across the mesh's box, `p` within it: the
    /// segment only finds the triangles whose boxes it meets, with the query's margin, and
    /// each is then tested whole. Which triangles it crosses does not depend on `p[k]`:
    /// one crossed holds `p`'s other two coordinates within its box exactly, its corners
    /// moved to the line keeping their signs, and along the axis lies within the mesh's box,
    /// which the segment spans wherever `p` is on the line.
    fn new(bvh: &Bvh, p: Point, k: usize) -> Line {
        let Some((lo, hi)) = bvh.bounds() else { return Line { crossed: Vec::new() } };
        let (mut a, mut b) = (p, p);
        (a[k], b[k]) = (lo[k].min(p[k]), hi[k].max(p[k]));
        let crossed = bvh
            .near_segment(a, b)
            .into_iter()
            .filter_map(|i| crossed(p, k, bvh.corners(i)?))
            .collect();
        Line { crossed }
    }

    /// The line's vote at its point at `at`: none where it crosses the mesh an odd number of
    /// times, else 1 where it crosses an odd number of times above the point, −1 otherwise.
    fn vote(&self, at: f64) -> i32 {
        if self.crossed.len() % 2 == 1 {
            return 0;
        }
        let above = self.crossed.iter().filter(|c| c.above(at) >= 0.0).count();
        if above % 2 == 1 { 1 } else { -1 }
    }
}

/// Whether `p` is inside the mesh `bvh` holds, by the parity count along the three axes.
pub(crate) fn inside(bvh: &Bvh, p: Point) -> bool {
    (0..3).map(|k| Line::new(bvh, p, k).vote(p[k])).sum::<i32>() > 0
}

/// Lines voxels share: the eight voxels along each of a leaf's lines find its crossings
/// once (issue 23). Each line is kept by its voxels' coordinates across its axis.
pub(crate) struct Lines<'a> {
    bvh: &'a Bvh,
    found: [BTreeMap<[i32; 2], Line>; 3],
}

impl<'a> Lines<'a> {
    pub(crate) fn new(bvh: &'a Bvh) -> Lines<'a> {
        Lines { bvh, found: Default::default() }
    }

    /// Whether voxel `v`, its point at `p`, is inside, as `inside` finds it: `p`'s
    /// coordinates across each axis are those of every voxel sharing `v`'s across it, each
    /// a function of its voxel coordinate alone, as a lattice's are.
    pub(crate) fn inside(&mut self, v: Coord, p: Point) -> bool {
        let (bvh, mut votes) = (self.bvh, 0);
        for (k, found) in self.found.iter_mut().enumerate() {
            let across = [v[(k + 1) % 3], v[(k + 2) % 3]];
            let line = found.entry(across).or_insert_with(|| Line::new(bvh, p, k));
            votes += line.vote(p[k]);
        }
        votes > 0
    }
}

#[cfg(test)]
mod tests;
