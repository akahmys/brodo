//! Building a tree of boxes over a mesh's triangles: each node's triangles split in two by
//! the surface area heuristic over their centres binned along each axis, or, where their
//! centres share one bin on every axis, at the median along the box's longest side
//! (ADR-0027).

use super::{Aabb, Bvh, LEAF, Node};
use crate::distance::{Point, centroid};
use crate::error::MeshError;
use crate::mesh::Mesh;

fn centre(t: &[Point; 3]) -> Point {
    centroid(*t)
}

/// Each triangle's corners, refusing a triangle that names a vertex the mesh lacks.
fn corners(mesh: &Mesh) -> Result<Vec<[Point; 3]>, MeshError> {
    let mut out = Vec::with_capacity(mesh.triangles.len());
    for (triangle, t) in mesh.triangles.iter().enumerate() {
        let mut c = [[0.0; 3]; 3];
        for (corner, index) in c.iter_mut().zip(*t) {
            let at = usize::try_from(index).ok().and_then(|i| mesh.vertices.get(i));
            *corner = *at.ok_or(MeshError::BadIndex { triangle, index })?;
            if !corner.iter().all(|x| x.is_finite()) {
                return Err(MeshError::NotFinite { vertex: index });
            }
        }
        out.push(c);
    }
    Ok(out)
}

/// The box's longest side: 0, 1 or 2 for x, y or z, the first of equal ones.
fn longest(b: &Aabb) -> usize {
    let [x, y, z] = [0, 1, 2]
        .map(|k| b.hi.get(k).copied().unwrap_or(0.0) - b.lo.get(k).copied().unwrap_or(0.0));
    if x >= y && x >= z {
        0
    } else if y >= z {
        1
    } else {
        2
    }
}

/// Bins a node's centres are put in along each axis, for the surface area heuristic.
const BINS: usize = 16;

/// `BINS`, as a float.
const BINS_F64: f64 = 16.0;

/// The cut of the triangles `ids` by the surface area heuristic, binned (ADR-0027): along
/// each axis their centres are put in `BINS` equal bins over the centres' extent, and of
/// the cuts between bins leaving triangles each side, the one of least half area(left) ×
/// left's count + half area(right) × right's count is taken, the first of equal costs by
/// axis, then cut. Gives the axis, how many go left, those of the least centres along it,
/// and the cost; nothing where every axis has its centres in one bin.
fn surface_split(ids: &[u32], corners: &[[Point; 3]]) -> Option<(usize, usize, f64)> {
    let tri = |i: &u32| corners.get(usize::try_from(*i).ok()?).copied();
    let mut best: Option<(usize, usize, f64)> = None;
    for axis in 0..3 {
        let (lo, hi) =
            ids.iter().filter_map(tri).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), t| {
                let c = centre(&t)[axis];
                (l.min(c), h.max(c))
            });
        if hi.is_nan() || lo.is_nan() || hi <= lo {
            continue;
        }
        let edges = bin_edges(lo, hi);
        let mut boxes = [Aabb::EMPTY; BINS];
        let mut counts = [(0_usize, 0.0_f64); BINS];
        for t in ids.iter().filter_map(tri) {
            let b = edges.partition_point(|e| *e <= centre(&t)[axis]);
            boxes[b] = t.iter().fold(boxes[b], |x, p| x.grow(*p));
            counts[b] = (counts[b].0 + 1, counts[b].1 + 1.0);
        }
        // The half area and count right of each cut, cut c lying before bin c.
        let mut right = [(0.0, 0_usize, 0.0); BINS];
        let (mut acc, mut n, mut m) = (Aabb::EMPTY, 0, 0.0);
        for c in (1..BINS).rev() {
            acc = acc.join(boxes[c]);
            (n, m) = (n + counts[c].0, m + counts[c].1);
            right[c] = (acc.half_area(), n, m);
        }
        let (mut acc, mut n, mut m) = (Aabb::EMPTY, 0, 0.0);
        for c in 1..BINS {
            acc = acc.join(boxes[c - 1]);
            (n, m) = (n + counts[c - 1].0, m + counts[c - 1].1);
            let (area, rn, rm) = right[c];
            if n == 0 || rn == 0 {
                continue;
            }
            let cost = acc.half_area() * m + area * rm;
            if best.is_none_or(|(_, _, b)| cost < b) {
                best = Some((axis, n, cost));
            }
        }
    }
    best
}

/// The bounds between `BINS` equal bins over [`lo`, `hi`]: a centre c lies in the bin
/// numbered by how many of them are at most c.
fn bin_edges(lo: f64, hi: f64) -> [f64; BINS - 1] {
    let mut k = 0.0;
    [(); BINS - 1].map(|()| {
        k += 1.0;
        lo + (hi - lo) * k / BINS_F64
    })
}

impl Bvh {
    /// The tree over `mesh`'s triangles; a triangle naming a vertex the mesh lacks is
    /// refused.
    pub fn new(mesh: &Mesh) -> Result<Bvh, MeshError> {
        let corners = corners(mesh)?;
        let mut order: Vec<u32> =
            (0..u32::try_from(corners.len()).map_err(|_| MeshError::TooManyVertices)?).collect();
        let mut nodes = Vec::new();
        // (node, first, count) still to split.
        let mut stack = vec![(0_usize, 0_usize, order.len())];
        nodes.push(Node { bounds: Aabb::EMPTY, first: 0, count: 0, children: 0 });
        while let Some((id, first, count)) = stack.pop() {
            let range = first..first + count;
            let mine = order.get(range.clone()).unwrap_or(&[]);
            let tri = |i: &u32| {
                corners
                    .get(usize::try_from(*i).unwrap_or(usize::MAX))
                    .copied()
                    .unwrap_or([[0.0; 3]; 3])
            };
            let bounds = mine.iter().flat_map(&tri).fold(Aabb::EMPTY, Aabb::grow);
            let leaf = count <= LEAF;
            let children = nodes.len();
            if let Some(node) = nodes.get_mut(id) {
                *node = Node { bounds, first, count, children: if leaf { 0 } else { children } };
            }
            if leaf {
                continue;
            }
            let (axis, half) = order
                .get(range.clone())
                .and_then(|mine| surface_split(mine, &corners))
                .map_or((longest(&bounds), count / 2), |(axis, n, _)| (axis, n));
            if let Some(mine) = order.get_mut(range) {
                mine.select_nth_unstable_by(half, |x, y| {
                    let (cx, cy) = (centre(&tri(x)), centre(&tri(y)));
                    cx.get(axis)
                        .partial_cmp(&cy.get(axis))
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then(x.cmp(y))
                });
            }
            nodes.push(Node { bounds: Aabb::EMPTY, first: 0, count: 0, children: 0 });
            nodes.push(Node { bounds: Aabb::EMPTY, first: 0, count: 0, children: 0 });
            stack.push((children + 1, first + half, count - half));
            stack.push((children, first, half));
        }
        Ok(Bvh { nodes, order, corners })
    }
}

#[cfg(test)]
mod tests;
