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
mod tests {
    use super::*;
    use crate::bvh::tests::{scattered, sequence};

    /// The cost of every cut of `ids` between bins, by axis, from each side's triangles.
    fn every_cut(ids: &[u32], corners: &[[Point; 3]]) -> Vec<(usize, usize, f64)> {
        let mut out = Vec::new();
        for axis in 0..3 {
            let at = |i: &u32| corners[usize::try_from(*i).unwrap()];
            let c = |i: &u32| centre(&at(i))[axis];
            let lo = ids.iter().map(c).fold(f64::INFINITY, f64::min);
            let hi = ids.iter().map(c).fold(f64::NEG_INFINITY, f64::max);
            if hi <= lo {
                continue;
            }
            let edges = bin_edges(lo, hi);
            for cut in 1..BINS {
                let (left, right): (Vec<u32>, Vec<u32>) =
                    ids.iter().partition(|i| edges.partition_point(|e| *e <= c(i)) < cut);
                if left.is_empty() || right.is_empty() {
                    continue;
                }
                let side = |s: &[u32]| {
                    let b = s.iter().flat_map(&at).fold(Aabb::EMPTY, Aabb::grow);
                    b.half_area() * f64::from(u32::try_from(s.len()).unwrap())
                };
                out.push((axis, left.len(), side(&left) + side(&right)));
            }
        }
        out
    }

    /// The surface area heuristic takes the cut of least cost, the first of equal ones,
    /// on scattered triangles and on each half of them, as a cost found from every cut's
    /// own triangles says.
    #[test]
    fn surface_split_takes_the_least_cost() {
        let mut next = sequence();
        let mesh = scattered(&mut next);
        let corners = corners(&mesh).unwrap();
        let all: Vec<u32> = (0..u32::try_from(corners.len()).unwrap()).collect();
        for ids in [&all[..], &all[..150], &all[150..], &all[..9]] {
            let (axis, n, cost) = surface_split(ids, &corners).unwrap();
            let cuts = every_cut(ids, &corners);
            let least = cuts.iter().map(|c| c.2).fold(f64::INFINITY, f64::min);
            assert!((cost - least).abs() <= 1e-9 * least, "{cost} {least}");
            let first = cuts.iter().find(|c| (c.2 - least).abs() <= 1e-9 * least).unwrap();
            assert_eq!((axis, n), (first.0, first.1));
        }
    }

    /// The pieces the surface area heuristic is priced by, each against a figure worked
    /// out by hand: a box's half area, the bins' bounds and the longest side, the first of
    /// equal ones, on which the cut ADR-0027 records rests.
    #[test]
    fn a_cuts_pieces_hold_their_hand_worked_values() {
        let b = Aabb::EMPTY.grow([1.0, 1.0, 1.0]).grow([3.0, 4.0, 6.0]);
        assert_eq!(b.half_area().to_bits(), 31.0_f64.to_bits());
        assert_eq!(Aabb::EMPTY.half_area().to_bits(), 0.0_f64.to_bits());
        let edges: Vec<f64> = (3..18).map(f64::from).collect();
        assert_eq!(bin_edges(2.0, 18.0).to_vec(), edges);
        for (side, axis) in [
            ([1.0, 1.0, 1.0], 0),
            ([3.0, 2.0, 1.0], 0),
            ([3.0, 2.0, 3.0], 0),
            ([1.0, 3.0, 2.0], 1),
            ([1.0, 2.0, 2.0], 1),
            ([1.0, 2.0, 3.0], 2),
        ] {
            assert_eq!(longest(&Aabb::EMPTY.grow([0.0; 3]).grow(side)), axis, "{side:?}");
        }
    }

    /// Four triangles at a square's corners, alike under a swap of x and y, cost the same
    /// cut along x and along y, and along each at every bin between them: the first is taken,
    /// along x, before the second bin.
    #[test]
    fn surface_split_takes_the_first_of_equal_costs() {
        let mut corners = Vec::new();
        for [x, y] in [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0], [10.0, 10.0]] {
            corners.push([[x, y, 0.0], [x + 1.0, y, 0.0], [x, y + 1.0, 0.0]]);
        }
        let (axis, n, _) = surface_split(&[0, 1, 2, 3], &corners).unwrap();
        assert_eq!((axis, n), (0, 2));
        let cuts = every_cut(&[0, 1, 2, 3], &corners);
        assert!(cuts.iter().all(|c| c.2.to_bits() == cuts[0].2.to_bits()) && cuts.len() == 30);
    }

    /// Two rows of triangles, long along y and apart along x, are cut between the rows,
    /// where a median of the longest side would cut both across.
    #[test]
    fn surface_split_parts_two_rows() {
        let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
        for i in 0..40_u32 {
            let x = if i % 2 == 0 { 0.0 } else { 30.0 };
            let y = f64::from(i) * 4.0;
            vertices.extend([[x, y, 0.0], [x + 1.0, y, 0.0], [x, y + 1.0, 0.0]]);
            triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
        }
        let mesh = Mesh { vertices, triangles, ..Mesh::default() };
        let bvh = Bvh::new(&mesh).unwrap();
        let root = &bvh.nodes[0];
        assert_eq!(longest(&root.bounds), 1);
        for child in [root.children, root.children + 1] {
            let node = &bvh.nodes[child];
            let held = &bvh.order[node.first..node.first + node.count];
            assert_eq!(held.len(), 20);
            assert!(held.windows(2).all(|w| w[0] % 2 == w[1] % 2));
        }
    }

    /// Triangles sharing one centre leave no cut by bins, and are split at the median.
    #[test]
    fn shared_centres_split_at_the_median() {
        let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
        for i in 0..10_u32 {
            let s = f64::from(i + 1);
            vertices.extend([[-s, -s, 0.0], [2.0 * s, -s, 0.0], [-s, 2.0 * s, 0.0]]);
            triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
        }
        let mesh = Mesh { vertices, triangles, ..Mesh::default() };
        let corners = corners(&mesh).unwrap();
        let ids: Vec<u32> = (0..10).collect();
        assert!(surface_split(&ids, &corners).is_none());
        let bvh = Bvh::new(&mesh).unwrap();
        let root = &bvh.nodes[0];
        assert_eq!(bvh.nodes[root.children].count, 5);
        assert_eq!(bvh.nearest([0.0, 0.0, 3.0]).unwrap().1, 0);
    }
}
