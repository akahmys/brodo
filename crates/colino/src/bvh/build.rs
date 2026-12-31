//! Building a tree of boxes over a mesh's triangles: each node's triangles split in two by
//! the surface area heuristic over their centres binned along each axis, or, where their
//! centres share one bin on every axis, at the median along the box's longest side
//! (ADR-0027). Ranges of many triangles are split in parallel, and the nodes numbered as if
//! one thread had made them.

use rayon::prelude::*;

use super::{Aabb, Bvh, Held, LEAF, Node, at};
use crate::distance::{Point, centroid};
use crate::error::MeshError;
use crate::mesh::Mesh;

fn centre(t: &[Point; 3]) -> Point {
    centroid(*t)
}

/// A mesh's triangles as the tree is built over them, each of whose vertices the mesh has.
struct Faces<'a>(&'a Mesh);

impl<'a> Faces<'a> {
    /// `mesh`'s, refusing a triangle that names a vertex the mesh lacks or one not finite.
    fn of(mesh: &'a Mesh) -> Result<Faces<'a>, MeshError> {
        for (triangle, t) in mesh.triangles.iter().enumerate() {
            for index in *t {
                let v = mesh.vertices.get(at(index));
                let v = v.ok_or(MeshError::BadIndex { triangle, index })?;
                if !v.iter().all(|x| x.is_finite()) {
                    return Err(MeshError::NotFinite { vertex: index });
                }
            }
        }
        Ok(Faces(mesh))
    }

    /// Triangle `i`'s corners.
    fn corners(&self, i: u32) -> Option<[Point; 3]> {
        let [a, b, c] = *self.0.triangles.get(at(i))?;
        let v = |i: u32| self.0.vertices.get(at(i)).copied();
        Some([v(a)?, v(b)?, v(c)?])
    }
}

/// `n` as a node holds it, refused past a `u32`.
fn number(n: usize) -> Result<u32, MeshError> {
    u32::try_from(n).map_err(|_| MeshError::TooManyVertices)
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
fn surface_split(ids: &[u32], faces: &Faces<'_>) -> Option<(usize, usize, f64)> {
    let tri = |i: &u32| faces.corners(*i);
    // Each triangle is read once for the three axes' extents and once for their bins.
    let mut extent = Aabb::EMPTY;
    for t in ids.iter().filter_map(tri) {
        extent = extent.grow(centre(&t));
    }
    let edges = [0, 1, 2].map(|k| bin_edges(extent.lo[k], extent.hi[k]));
    let mut boxes = [[Aabb::EMPTY; BINS]; 3];
    let mut counts = [[(0_usize, 0.0_f64); BINS]; 3];
    for t in ids.iter().filter_map(tri) {
        let (c, x) = (centre(&t), t.into_iter().fold(Aabb::EMPTY, Aabb::grow));
        for axis in 0..3 {
            let b = edges[axis].partition_point(|e| *e <= c[axis]);
            boxes[axis][b] = boxes[axis][b].join(x);
            counts[axis][b] = (counts[axis][b].0 + 1, counts[axis][b].1 + 1.0);
        }
    }
    let mut best: Option<(usize, usize, f64)> = None;
    for axis in 0..3 {
        let (lo, hi) = (extent.lo[axis], extent.hi[axis]);
        if hi.is_nan() || lo.is_nan() || hi <= lo {
            continue;
        }
        for (n, cost) in costs(&boxes[axis], &counts[axis]).into_iter().flatten() {
            if best.is_none_or(|(_, _, b)| cost < b) {
                best = Some((axis, n, cost));
            }
        }
    }
    best
}

/// Along one axis, how many triangles lie left of each cut between bins, and its cost; cut
/// c lies before bin c, and one leaving no triangle on a side has none. A bin's count is
/// given as a number and as a float.
fn costs(boxes: &[Aabb; BINS], counts: &[(usize, f64); BINS]) -> [Option<(usize, f64)>; BINS] {
    // The half area and count right of each cut.
    let mut right = [(0.0, 0_usize, 0.0); BINS];
    let (mut acc, mut n, mut m) = (Aabb::EMPTY, 0, 0.0);
    for c in (1..BINS).rev() {
        acc = acc.join(boxes[c]);
        (n, m) = (n + counts[c].0, m + counts[c].1);
        right[c] = (acc.half_area(), n, m);
    }
    let mut out = [None; BINS];
    let (mut acc, mut n, mut m) = (Aabb::EMPTY, 0, 0.0);
    for c in 1..BINS {
        acc = acc.join(boxes[c - 1]);
        (n, m) = (n + counts[c - 1].0, m + counts[c - 1].1);
        let (area, rn, rm) = right[c];
        if n == 0 || rn == 0 {
            continue;
        }
        out[c] = Some((n, acc.half_area() * m + area * rm));
    }
    out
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

/// The most triangles whose nodes are made in one go, on one thread; the numbers of the
/// nodes do not depend on it.
const PART: usize = 4096;
/// How many parts are made at once, in parallel, before their nodes are put in the tree, so
/// that no more are held twice; few in tests, so that a small tree takes several turns.
const PARTS: usize = if cfg!(test) { 2 } else { 128 };

/// The box of the triangles `mine`, and, of more than a leaf holds, how many go left, those
/// put first.
fn split(faces: &Faces<'_>, mine: &mut [u32]) -> (Aabb, Option<usize>) {
    let tri = |i: &u32| faces.corners(*i).unwrap_or([[0.0; 3]; 3]);
    let bounds = mine.iter().flat_map(tri).fold(Aabb::EMPTY, Aabb::grow);
    if mine.len() <= LEAF {
        return (bounds, None);
    }
    let (axis, half) = surface_split(mine, faces)
        .map_or((longest(&bounds), mine.len() / 2), |(axis, n, _)| (axis, n));
    mine.select_nth_unstable_by(half, |x, y| {
        let (cx, cy) = (centre(&tri(x)), centre(&tri(y)));
        cx.get(axis).partial_cmp(&cy.get(axis)).unwrap_or(std::cmp::Ordering::Equal).then(x.cmp(y))
    });
    (bounds, Some(half))
}

/// The nodes as they are made, each in its place: a node's two children take the next two
/// places as it is made, and are made after it, the left with all below it before the right.
struct Nodes(Vec<Node>);

impl Nodes {
    /// One node, its place kept.
    fn root() -> Nodes {
        Nodes(vec![Nodes::EMPTY])
    }

    const EMPTY: Node = Node { bounds: Aabb::EMPTY, first: 0, count: 0, children: 0 };

    /// Puts at `id` the node of `count` triangles from `first`, and, unless it is a leaf,
    /// keeps two places for its children, the first of which it gives.
    fn put(
        &mut self,
        id: usize,
        bounds: Aabb,
        [first, count]: [usize; 2],
        leaf: bool,
    ) -> Result<usize, MeshError> {
        let children = self.0.len();
        if let Some(node) = self.0.get_mut(id) {
            let children = if leaf { 0 } else { number(children)? };
            *node = Node { bounds, first: number(first)?, count: number(count)?, children };
        }
        if !leaf {
            self.0.extend([Nodes::EMPTY, Nodes::EMPTY]);
        }
        Ok(children)
    }
}

/// The nodes over the triangles `order`, the first of which is `first` of the whole tree's,
/// numbered from their own root, 0.
fn part(faces: &Faces<'_>, order: &mut [u32], first: usize) -> Result<Vec<Node>, MeshError> {
    let mut nodes = Nodes::root();
    // (node, its first in `order`, count) still to split.
    let mut stack = vec![(0_usize, 0_usize, order.len())];
    while let Some((id, from, count)) = stack.pop() {
        let mine = order.get_mut(from..from + count).unwrap_or(&mut []);
        let (bounds, half) = split(faces, mine);
        let children = nodes.put(id, bounds, [first + from, count], half.is_none())?;
        if let Some(half) = half {
            stack.push((children + 1, from + half, count - half));
            stack.push((children, from, half));
        }
    }
    Ok(nodes.0)
}

/// A piece of the tree: a node split, with its box, its triangles and its children's pieces;
/// or a part, its nodes still to be made.
#[derive(Clone, Copy)]
enum Piece {
    Split { bounds: Aabb, span: [usize; 2], children: [usize; 2] },
    Part,
}

/// A part's triangles, and the place of the first in the whole tree's.
type Part<'a> = (usize, &'a mut [u32]);

/// The tree's pieces, the root's first, and its parts, in the tree's order: the ranges of
/// `order` of more than `PART` triangles are split a level at a time, a level's in parallel.
fn pieces<'a>(faces: &Faces<'_>, order: &'a mut [u32]) -> (Vec<Piece>, Vec<Part<'a>>) {
    let mut pieces = vec![Piece::Part];
    let mut level = vec![(0_usize, 0_usize, order)];
    let mut parts = Vec::new();
    while !level.is_empty() {
        let (large, small): (Vec<_>, Vec<_>) =
            level.into_iter().partition(|(.., mine)| mine.len() > PART);
        parts.extend(small.into_iter().map(|(_, first, mine)| (first, mine)));
        let cut: Vec<_> = large
            .into_par_iter()
            .map(|(id, first, mine)| {
                let (bounds, half) = split(faces, mine);
                (id, first, mine, bounds, half.unwrap_or(0))
            })
            .collect();
        level = Vec::with_capacity(2 * cut.len());
        for (id, first, mine, bounds, half) in cut {
            let children = [pieces.len(), pieces.len() + 1];
            if let Some(piece) = pieces.get_mut(id) {
                *piece = Piece::Split { bounds, span: [first, mine.len()], children };
            }
            let (left, right) = mine.split_at_mut(half);
            level.push((children[0], first, left));
            level.push((children[1], first + half, right));
            pieces.extend([Piece::Part, Piece::Part]);
        }
    }
    parts.sort_unstable_by_key(|(first, _)| *first);
    (pieces, parts)
}

/// The nodes of the tree over the triangles `order`, put in the tree's order: numbered as
/// [`part`] numbers them, wherever the tree is cut in parts.
fn nodes(faces: &Faces<'_>, order: &mut [u32]) -> Result<Vec<Node>, MeshError> {
    let (pieces, mut parts) = pieces(faces, order);
    let mut made = Vec::new().into_iter();
    let mut nodes = Nodes::root();
    let mut stack = vec![(0_usize, 0_usize)];
    // The parts are met in the tree's order, which is theirs.
    while let Some((id, piece)) = stack.pop() {
        if let Some(Piece::Split { bounds, span, children: [left, right] }) = pieces.get(piece) {
            let children = nodes.put(id, *bounds, *span, false)?;
            stack.push((children + 1, *right));
            stack.push((children, *left));
            continue;
        }
        if made.len() == 0 {
            let some: Vec<Part<'_>> = parts.drain(..PARTS.min(parts.len())).collect();
            let some = some.into_par_iter().map(|(first, mine)| part(faces, mine, first));
            made = some.collect::<Result<Vec<_>, _>>()?.into_iter();
        }
        // The part's node 1 comes at the end of what is there.
        let shift = number(nodes.0.len())?;
        let mut mine = made.next().unwrap_or_default().into_iter().map(|mut node| {
            if node.children != 0 {
                let children = (node.children - 1).checked_add(shift);
                node.children = children.ok_or(MeshError::TooManyVertices)?;
            }
            Ok(node)
        });
        if let (Some(root), Some(node)) = (mine.next(), nodes.0.get_mut(id)) {
            *node = root?;
        }
        for node in mine {
            nodes.0.push(node?);
        }
    }
    Ok(nodes.0)
}

impl Bvh {
    /// The tree over `mesh`'s triangles, the same whatever the number of threads; a triangle
    /// naming a vertex the mesh lacks, or one that is not finite, is refused.
    pub fn new(mesh: &Mesh) -> Result<Bvh, MeshError> {
        let faces = Faces::of(mesh)?;
        let mut order: Vec<u32> = (0..number(mesh.triangles.len())?).collect();
        let nodes = nodes(&faces, &mut order)?;
        let mut places = vec![0; order.len()];
        let mut held = Vec::with_capacity(order.len());
        for (place, triangle) in (0..).zip(order) {
            if let (Some(vertices), Some(p)) =
                (mesh.triangles.get(at(triangle)), places.get_mut(at(triangle)))
            {
                *p = place;
                held.push(Held { triangle, vertices: *vertices });
            }
        }
        Ok(Bvh { nodes, vertices: mesh.vertices.clone(), held, places })
    }
}

#[cfg(test)]
mod tests;
