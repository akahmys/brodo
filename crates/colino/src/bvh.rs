//! A tree of axis-aligned boxes over a mesh's triangles (ARCHITECTURE.md §5.1, ADR-0027),
//! for the triangle nearest a point. A node's triangles are split in two by the surface area
//! heuristic over their centres binned along each axis, or, where their centres share one
//! bin on every axis, at the median along the box's longest side, down to a few a leaf;
//! building and walking use an explicit stack. Of triangles at one distance, the lowest-numbered is nearest, so
//! that the answer does not depend on the walk; for the triangle nearest a segment,
//! ARCHITECTURE.md §5.1 says which is taken.

use crate::distance::{Point, centroid, on_triangle, squared};
use crate::error::MeshError;
use crate::intersect::{crossing, nearest};
use crate::mesh::Mesh;

/// The most triangles a leaf holds.
const LEAF: usize = 4;

/// How far rounding may move a triangle's corner in `crossing`, as a multiple of the
/// largest coordinate in play, twice over: each sheared coordinate is a difference of
/// coordinates, a quotient of the direction's, its product and a difference, four roundings
/// of values no larger than twice that coordinate, so off by at most 8ε of it.
const CROSSING_ROUNDING: f64 = 16.0 * f64::EPSILON;

/// How far a distance found may lie below the true one, as a multiple of the largest
/// coordinate in play, twice over: a point on a triangle's edges lies on the triangle, and
/// its face's point, the projection, is off by ε of |ap| over the sine of the angle it is
/// taken at, which `on_triangle` holds to at least √ε (ARCHITECTURE.md §5.1). 2⁻²⁵ is 2√ε.
const DISTANCE_ROUNDING: f64 = 1.0 / 33_554_432.0;

/// Nodes a walk has still to visit: the first 64 held in place, the rest in a `Vec`, which
/// a walk of a tree deeper than 64 alone needs; so that a query of a shallower one
/// allocates nothing.
struct Stack {
    held: [usize; 64],
    len: usize,
    spilled: Vec<usize>,
}

impl Stack {
    /// A stack holding the root.
    fn root() -> Stack {
        Stack { held: [0; 64], len: 1, spilled: Vec::new() }
    }

    fn push(&mut self, id: usize) {
        if let Some(slot) = self.held.get_mut(self.len) {
            *slot = id;
            self.len += 1;
        } else {
            self.spilled.push(id);
        }
    }

    fn extend(&mut self, ids: [usize; 2]) {
        for id in ids {
            self.push(id);
        }
    }

    fn pop(&mut self) -> Option<usize> {
        if let Some(id) = self.spilled.pop() {
            return Some(id);
        }
        self.len = self.len.checked_sub(1)?;
        self.held.get(self.len).copied()
    }
}

/// A box, its smallest and largest corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Aabb {
    pub(crate) lo: Point,
    pub(crate) hi: Point,
}

impl Aabb {
    const EMPTY: Aabb = Aabb { lo: [f64::INFINITY; 3], hi: [f64::NEG_INFINITY; 3] };

    fn grow(self, p: Point) -> Aabb {
        let [l0, l1, l2] = self.lo;
        let [h0, h1, h2] = self.hi;
        Aabb {
            lo: [l0.min(p[0]), l1.min(p[1]), l2.min(p[2])],
            hi: [h0.max(p[0]), h1.max(p[1]), h2.max(p[2])],
        }
    }

    /// The smallest box holding both.
    fn join(self, o: Aabb) -> Aabb {
        Aabb {
            lo: [0, 1, 2].map(|k| self.lo[k].min(o.lo[k])),
            hi: [0, 1, 2].map(|k| self.hi[k].max(o.hi[k])),
        }
    }

    /// Half the box's surface area; 0 for an empty one.
    fn half_area(&self) -> f64 {
        let [x, y, z] = [0, 1, 2].map(|k| (self.hi[k] - self.lo[k]).max(0.0));
        x * y + y * z + z * x
    }

    /// The squared distance from `p` to the box, zero inside it.
    fn squared_to(&self, p: Point) -> f64 {
        let gap = |k: usize, c: f64| {
            let (lo, hi) =
                (self.lo.get(k).copied().unwrap_or(0.0), self.hi.get(k).copied().unwrap_or(0.0));
            (lo - c).max(0.0).max(c - hi)
        };
        let [x, y, z] = [gap(0, p[0]), gap(1, p[1]), gap(2, p[2])];
        x * x + y * y + z * z
    }
}

/// A node: its box, the `count` triangles of `order` from `first` it holds, and its
/// children, numbered `children` and `children + 1`, or 0 for a leaf.
#[derive(Debug, Clone)]
pub(crate) struct Node {
    pub(crate) bounds: Aabb,
    pub(crate) first: usize,
    pub(crate) count: usize,
    pub(crate) children: usize,
}

/// A tree of boxes over a mesh's triangles, holding their corners.
#[derive(Debug, Clone)]
pub struct Bvh {
    pub(crate) nodes: Vec<Node>,
    /// Triangle numbers, ordered so that each node's are together.
    pub(crate) order: Vec<u32>,
    /// Each triangle's corners, by triangle number.
    pub(crate) corners: Vec<[Point; 3]>,
}

#[cfg(test)]
thread_local! {
    /// The triangles the walks have tested on this thread, that tests may see the
    /// pruning work.
    static TESTED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Counts a triangle a walk tests, in tests alone.
#[cfg(test)]
fn tested() {
    TESTED.with(|c| c.set(c.get() + 1));
}

#[cfg(not(test))]
fn tested() {}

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

/// Where the segment from `a` to `b` enters box `x` widened by `margin`, as a fraction, if
/// it meets it within [0, 1].
fn entry(x: &Aabb, a: Point, b: Point, margin: f64) -> Option<f64> {
    let (mut first, mut last) = (0.0_f64, 1.0_f64);
    for k in 0..3 {
        let (lo, hi) = (x.lo[k] - margin, x.hi[k] + margin);
        let d = b[k] - a[k];
        if d == 0.0 {
            if a[k] < lo || a[k] > hi {
                return None;
            }
            continue;
        }
        let (s, t) = ((lo - a[k]) / d, (hi - a[k]) / d);
        first = first.max(s.min(t));
        last = last.min(s.max(t));
    }
    (first <= last).then_some(first)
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

    /// The distance from `p` to the nearest triangle, and that triangle's number: of
    /// triangles at one distance, the lowest-numbered. Nothing for a mesh with no triangle.
    pub fn nearest(&self, p: Point) -> Option<(f64, u32)> {
        self.nearest_where(p, |_| true)
    }

    /// As `nearest`, of the triangles `keep` accepts.
    pub(crate) fn nearest_where(
        &self,
        p: Point,
        keep: impl Fn([Point; 3]) -> bool,
    ) -> Option<(f64, u32)> {
        // A node is passed only when its box lies farther than the best distance so far by
        // more than a distance found may lie below the true one, so that no triangle a scan
        // of every triangle would choose is left out.
        let margin = DISTANCE_ROUNDING * self.reach(&[p]);
        let mut best: Option<(f64, u32)> = None;
        let mut stack = Stack::root();
        while let Some(id) = stack.pop() {
            let Some(node) = self.nodes.get(id) else { continue };
            let gap = node.bounds.squared_to(p).sqrt();
            if best.is_some_and(|(d, _)| gap > d.sqrt() + margin) {
                continue;
            }
            if node.children == 0 {
                for i in self.order.get(node.first..node.first + node.count).unwrap_or(&[]) {
                    let Some(t) = self
                        .corners
                        .get(usize::try_from(*i).unwrap_or(usize::MAX))
                        .filter(|t| keep(**t))
                    else {
                        continue;
                    };
                    let d = squared(p, on_triangle(p, *t));
                    if best.is_none_or(|(b, j)| d.total_cmp(&b).then(i.cmp(&j)).is_lt()) {
                        best = Some((d, *i));
                    }
                }
                continue;
            }
            // The nearer child last, so that it is walked first.
            let (a, b) = (node.children, node.children + 1);
            let near =
                |c: usize| self.nodes.get(c).map_or(f64::INFINITY, |n| n.bounds.squared_to(p));
            if near(a) <= near(b) {
                stack.extend([b, a]);
            } else {
                stack.extend([a, b]);
            }
        }
        best.map(|(d, i)| (d.sqrt(), i))
    }

    /// Whether a triangle `keep` accepts lies at distance 0 from `p`, as `nearest_where`
    /// finds one: a node is passed when its box lies farther than a distance found may lie
    /// below the true one, and the walk ends at the first such triangle.
    pub(crate) fn touches(&self, p: Point, keep: impl Fn([Point; 3]) -> bool) -> bool {
        let margin = DISTANCE_ROUNDING * self.reach(&[p]);
        let mut stack = Stack::root();
        while let Some(id) = stack.pop() {
            let Some(node) = self.nodes.get(id) else { continue };
            if node.bounds.squared_to(p).sqrt() > margin {
                continue;
            }
            if node.children == 0 {
                for i in self.order.get(node.first..node.first + node.count).unwrap_or(&[]) {
                    let Some(t) = self.corners(*i).filter(|t| keep(*t)) else { continue };
                    if squared(p, on_triangle(p, t)) == 0.0 {
                        return true;
                    }
                }
                continue;
            }
            let (a, b) = (node.children, node.children + 1);
            debug_assert!(a > id && b > id, "a child lies after its parent");
            stack.extend([a, b]);
        }
        false
    }

    /// The largest coordinate in play, of the tree's box and `points`: the size every
    /// rounding here is a multiple of.
    fn reach(&self, points: &[Point]) -> f64 {
        let root = self.nodes.first().map_or(Aabb::EMPTY, |n| n.bounds);
        root.lo
            .iter()
            .chain(&root.hi)
            .chain(points.iter().flatten())
            .fold(0.0_f64, |m, c| if c.is_finite() { m.max(c.abs()) } else { m })
    }

    /// The triangles whose boxes meet the box of the segment from `a` to `b`, in ascending
    /// order. The box is widened by twice the rounding of moving a corner by `a`, as the
    /// crossing test does, so that no triangle it would hit is left out (ADR-0030).
    pub fn near_segment(&self, a: Point, b: Point) -> Vec<u32> {
        let margin = CROSSING_ROUNDING * self.reach(&[a, b]);
        let query = Aabb::EMPTY.grow(a).grow(b);
        let query = Aabb { lo: query.lo.map(|c| c - margin), hi: query.hi.map(|c| c + margin) };
        let meets = |x: &Aabb| (0..3).all(|k| x.lo[k] <= query.hi[k] && query.lo[k] <= x.hi[k]);
        let mut out = Vec::new();
        let mut stack = Stack::root();
        // Each node is taken at most once, so the walk takes at most as many as there are.
        for _ in 0..self.nodes.len() {
            let Some(id) = stack.pop() else { break };
            let Some(node) = self.nodes.get(id) else { continue };
            if !meets(&node.bounds) {
                continue;
            }
            if node.children != 0 {
                stack.extend([node.children, node.children + 1]);
                continue;
            }
            for i in self.order.get(node.first..node.first + node.count).unwrap_or(&[]) {
                let Some(t) = self.corners.get(usize::try_from(*i).unwrap_or(usize::MAX)) else {
                    continue;
                };
                if meets(&t.iter().fold(Aabb::EMPTY, |x, p| x.grow(*p))) {
                    out.push(*i);
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// Of the triangles `keep` accepts, the one nearest the segment from `a` to `b` by
    /// `intersect::nearest`: the fraction of the segment's point nearest it, their squared
    /// distance, and its number, the lowest-numbered of equal distances, as a scan of every
    /// triangle in ascending order finds; of distances equal within their rounding, any one
    /// may be found (ARCHITECTURE.md §5.1). A node is passed only when its box lies farther
    /// from the segment's box than the best distance so far by more than the rounding of
    /// distances at the tree's size, so that no triangle the scan would choose is left out.
    pub(crate) fn nearest_segment(
        &self,
        a: Point,
        b: Point,
        keep: impl Fn([Point; 3]) -> bool,
    ) -> Option<(f64, f64, u32)> {
        let margin = DISTANCE_ROUNDING * self.reach(&[a, b]);
        let segment = Aabb::EMPTY.grow(a).grow(b);
        // The distance between two boxes, zero where they meet.
        let gap = |x: &Aabb| {
            let g = |k: usize| (x.lo[k] - segment.hi[k]).max(segment.lo[k] - x.hi[k]).max(0.0);
            let [p, q, r] = [g(0), g(1), g(2)];
            (p * p + q * q + r * r).sqrt()
        };
        let mut best: Option<(f64, f64, u32)> = None;
        let mut stack = Stack::root();
        while let Some(id) = stack.pop() {
            let Some(node) = self.nodes.get(id) else { continue };
            if best.is_some_and(|(_, d, _)| gap(&node.bounds) > d.sqrt() + margin) {
                continue;
            }
            if node.children == 0 {
                for i in self.order.get(node.first..node.first + node.count).unwrap_or(&[]) {
                    let Some(t) = self.corners(*i).filter(|t| keep(*t)) else { continue };
                    tested();
                    let (s, d) = nearest(a, b, t);
                    if best.is_none_or(|(_, e, j)| d.total_cmp(&e).then(i.cmp(&j)).is_lt()) {
                        best = Some((s, d, *i));
                    }
                }
                continue;
            }
            // The nearer child last, so that it is walked first.
            let (l, r) = (node.children, node.children + 1);
            let near = |c: usize| self.nodes.get(c).map_or(f64::INFINITY, |n| gap(&n.bounds));
            if near(l) <= near(r) {
                stack.extend([r, l]);
            } else {
                stack.extend([l, r]);
            }
        }
        best
    }

    /// The least fraction along the segment from `a` to `b` at which it crosses a triangle,
    /// by the watertight test (`intersect::crossing`), as a scan of every triangle finds.
    /// The tree is walked nearest box first, each box widened as `near_segment`'s query is,
    /// and a box the segment enters beyond the best crossing so far is passed.
    pub fn first_crossing(&self, a: Point, b: Point) -> Option<f64> {
        let margin = CROSSING_ROUNDING * self.reach(&[a, b]);
        let enters = |x: &Aabb| entry(x, a, b, margin);
        let mut best: Option<f64> = None;
        let mut stack = Stack::root();
        while let Some(id) = stack.pop() {
            let Some(node) = self.nodes.get(id) else { continue };
            let Some(at) = enters(&node.bounds) else { continue };
            if best.is_some_and(|s| at > s) {
                continue;
            }
            if node.children == 0 {
                for i in self.order.get(node.first..node.first + node.count).unwrap_or(&[]) {
                    let Some(t) = self.corners(*i) else { continue };
                    tested();
                    if let Some(s) = crossing(a, b, t) {
                        best = Some(best.map_or(s, |x| x.min(s)));
                    }
                }
                continue;
            }
            // The nearer child last, so that it is walked first.
            let (l, r) = (node.children, node.children + 1);
            let near = |c: usize| {
                self.nodes.get(c).and_then(|n| enters(&n.bounds)).unwrap_or(f64::INFINITY)
            };
            if near(l) <= near(r) {
                stack.extend([r, l]);
            } else {
                stack.extend([l, r]);
            }
        }
        best
    }

    /// The box holding every triangle, its least and greatest corner; nothing for a mesh
    /// with none.
    pub fn bounds(&self) -> Option<(Point, Point)> {
        let root = self.nodes.first().filter(|n| n.count > 0)?;
        Some((root.bounds.lo, root.bounds.hi))
    }

    /// Triangle `i`'s corners.
    pub fn corners(&self, i: u32) -> Option<[Point; 3]> {
        self.corners.get(usize::try_from(i).ok()?).copied()
    }

    /// The number of triangles.
    pub fn len(&self) -> u32 {
        u32::try_from(self.corners.len()).unwrap_or(u32::MAX)
    }

    /// Whether the mesh has no triangle.
    pub fn is_empty(&self) -> bool {
        self.corners.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::distance::has_area;

    /// A fixed linear congruential sequence of values in [−20, 20).
    fn sequence() -> impl FnMut() -> f64 {
        let mut g = 0x9e37_79b9_7f4a_7c15_u64;
        move || {
            g = g.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            f64::from(u32::try_from(g >> 40).unwrap_or(0)) / f64::from(1_u32 << 24) * 40.0 - 20.0
        }
    }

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

    /// Scattered triangles, every seventh repeated so that distances tie, every
    /// seventeenth with no area.
    fn scattered(next: &mut impl FnMut() -> f64) -> Mesh {
        let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
        for i in 0..300_u32 {
            let c = [next(), next(), next()];
            let corner = |d: [f64; 3]| [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
            let far = if i % 17 == 0 { [2.0, 0.0, 0.0] } else { [0.0, 1.5, 0.5] };
            vertices.extend([c, corner([1.0, 0.0, 0.0]), corner(far)]);
            triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
            if i % 7 == 0 {
                triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
            }
        }
        Mesh { vertices, triangles, ..Mesh::default() }
    }

    /// The tree's nearest triangle to a segment is the one a scan of every triangle in
    /// ascending order finds, ties and triangles `keep` refuses among them, for segments
    /// near and far.
    /// A walk's stack gives back every node it was given, last first, past the 64 it holds
    /// in place, so that a query visits what a scan of the tree would, however deep it is
    /// (`Bvh::nearest`).
    #[test]
    fn a_stack_gives_back_what_it_held_past_its_places() {
        let mut stack = Stack::root();
        for id in 1..100 {
            stack.push(id);
        }
        let popped: Vec<usize> = std::iter::from_fn(|| stack.pop()).collect();
        assert_eq!(popped, (0..100).rev().collect::<Vec<_>>());
        stack.extend([7, 8]);
        assert_eq!((stack.pop(), stack.pop(), stack.pop()), (Some(8), Some(7), None));
    }

    /// The tree's nearest triangle to each of 400 segments is the scan's, on the scattered
    /// triangles at `scale`; gives how many were decided between equal distances.
    fn nearest_segments_are_the_scans(scale: f64) -> usize {
        let mut next = sequence();
        let mut mesh = scattered(&mut next);
        for v in &mut mesh.vertices {
            *v = v.map(|x| x * scale);
        }
        let bvh = Bvh::new(&mesh).unwrap();
        let bits = |(s, d, i): (f64, f64, u32)| (s.to_bits(), d.to_bits(), i);
        let mut ties = 0;
        for _ in 0..400 {
            let a = [next(), next(), next()].map(|x| x * 1.5 * scale);
            let b = [0, 1, 2].map(|k| a[k] + next() / 10.0 * scale);
            let mut scan: Option<(f64, f64, u32)> = None;
            for i in 0..bvh.len() {
                let Some(t) = bvh.corners(i).filter(|t| has_area(*t)) else { continue };
                let (s, d) = nearest(a, b, t);
                if scan.is_none_or(|(_, e, _)| d < e) {
                    scan = Some((s, d, i));
                }
            }
            let found = bvh.nearest_segment(a, b, has_area);
            assert_eq!(found.map(bits), scan.map(bits), "{scale} {a:?} {b:?}");
            let (_, d, i) = found.unwrap();
            ties += usize::from((0..bvh.len()).any(|j| {
                let equal = |t: [Point; 3]| nearest(a, b, t).1.to_bits() == d.to_bits();
                j != i && bvh.corners(j).is_some_and(|t| has_area(t) && equal(t))
            }));
        }
        ties
    }

    /// At the triangles' own size, where boxes lie apart by more than a unit, and at a
    /// twentieth of it, where they lie within one, so that a gap between boxes is measured
    /// by its squares on each side of 1.
    #[test]
    fn the_nearest_to_a_segment_is_the_scans() {
        assert!(nearest_segments_are_the_scans(1.0) > 0, "no tie was decided");
        nearest_segments_are_the_scans(0.05);
    }

    /// The tree's nearest triangle to a point is the one a scan of every triangle in
    /// ascending order finds, ties among them.
    #[test]
    fn the_nearest_to_a_point_is_the_scans() {
        let mut next = sequence();
        let bvh = Bvh::new(&scattered(&mut next)).unwrap();
        for _ in 0..400 {
            let p = [next(), next(), next()].map(|x| x * 1.5);
            let mut scan: Option<(f64, u32)> = None;
            for i in 0..bvh.len() {
                let Some(t) = bvh.corners(i) else { continue };
                let d = squared(p, on_triangle(p, t));
                if scan.is_none_or(|(e, _)| d < e) {
                    scan = Some((d, i));
                }
            }
            let found = bvh.nearest(p).map(|(d, i)| (d.to_bits(), i));
            assert_eq!(found, scan.map(|(d, i)| (d.sqrt().to_bits(), i)), "{p:?}");
        }
    }

    /// The tree's first crossing of a segment is the least a scan of every triangle finds:
    /// for segments at random, most crossing nothing, and for segments through a
    /// triangle's centroid and on beyond it.
    #[test]
    fn the_first_crossing_of_a_segment_is_the_scans() {
        let mut next = sequence();
        let bvh = Bvh::new(&scattered(&mut next)).unwrap();
        let mut crossed = 0;
        for i in 0..2000_u32 {
            let a = [next(), next(), next()];
            let b = if i % 2 == 0 {
                [0, 1, 2].map(|k| a[k] + next() / 5.0)
            } else {
                let t = bvh.corners(i % bvh.len()).unwrap();
                let c = [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
                [0, 1, 2].map(|k| a[k] + 1.5 * (c[k] - a[k]))
            };
            let scan = (0..bvh.len())
                .filter_map(|j| bvh.corners(j).and_then(|t| crossing(a, b, t)))
                .fold(None, |m: Option<f64>, s| Some(m.map_or(s, |m| m.min(s))));
            let found = bvh.first_crossing(a, b);
            assert_eq!(found.map(f64::to_bits), scan.map(f64::to_bits), "{a:?} {b:?}");
            crossed += usize::from(found.is_some());
        }
        assert!(crossed > 900 && crossed < 1900, "{crossed} of 2000 crossed");
    }

    /// The walks prune, among 300 scattered triangles, testing a few of them where a walk
    /// that passed no box would test them all: over short segments, and short ones along
    /// an axis, by the segment's box.
    #[test]
    fn the_walks_test_few_of_the_triangles() {
        let mut next = sequence();
        let bvh = Bvh::new(&scattered(&mut next)).unwrap();
        let (mut near, mut cross, mut along) = (0, 0, 0);
        for q in 0..200_usize {
            let a = [next(), next(), next()];
            let b = [0, 1, 2].map(|k| a[k] + next() / 10.0);
            near += tested_by(|| bvh.nearest_segment(a, b, has_area).is_some()).0;
            cross += tested_by(|| bvh.first_crossing(a, b).is_some()).0;
            let mut c = a;
            c[q % 3] += next() / 10.0;
            along += tested_by(|| bvh.first_crossing(a, c).is_some()).0;
        }
        // Of 200 × 343 tests a walk passing no box would make.
        let all = 200 * u64::from(bvh.len());
        assert!(
            near * 20 < all && cross * 100 < all && along * 100 < all,
            "{near} {cross} {along}"
        );
    }

    /// The triangles the walk run by `walk` tests, and what it found.
    fn tested_by(walk: impl FnOnce() -> bool) -> (u64, bool) {
        let count = || TESTED.with(std::cell::Cell::get);
        let before = count();
        let found = walk();
        (count() - before, found)
    }

    /// A segment through 100 parallel triangles, nearest first: once it finds the first
    /// crossing, the walk passes every box it would enter later, testing a few.
    #[test]
    fn the_first_crossing_passes_the_boxes_beyond_it() {
        let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
        for i in 0..100_u32 {
            let x = f64::from(i);
            vertices.extend([[x, -10.0, -10.0], [x, 10.0, -10.0], [x, 0.0, 10.0]]);
            triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
        }
        let bvh = Bvh::new(&Mesh { vertices, triangles, ..Mesh::default() }).unwrap();
        for (a, b, first) in [
            ([-1.0, 0.0, 0.0], [101.0, 0.0, 0.0], 1.0 / 102.0),
            ([101.0, 0.0, 0.0], [-1.0, 0.0, 0.0], 2.0 / 102.0),
        ] {
            let mut found = None;
            let (n, _) = tested_by(|| {
                found = bvh.first_crossing(a, b);
                found.is_some()
            });
            // The fraction, the ratio of a few products of coordinates below 102, holds to 64
            // roundings of 1.
            assert!(found.is_some_and(|s| (s - first).abs() <= 64.0 * f64::EPSILON), "{found:?}");
            assert!(n <= 2 * LEAF as u64, "{n} tested");
        }
    }

    /// A box entered first may hold only a later crossing: a large slanted triangle whose box
    /// holds the segment's start crosses it at 0.9 and is found first, its centre the
    /// lower; a small one in another leaf crosses at 0.7, and the walk must still visit it.
    #[test]
    fn a_box_entered_first_does_not_hide_a_nearer_crossing() {
        let mut vertices = vec![
            // On the plane x + y + z = 9, holding (9, 0, 0).
            [0.0, 9.0, 0.0],
            [0.0, 0.0, 9.0],
            [18.0, -4.5, -4.5],
            // Across the x axis at x = 7.
            [7.0, -1.0, -1.0],
            [7.0, 1.0, -1.0],
            [7.0, 0.0, 1.0],
        ];
        let mut triangles = vec![[0, 1, 2], [3, 4, 5]];
        // Three far triangles each side, and three beside the small one off the segment, so
        // that the two lie in different leaves.
        let far = [-100.0, -101.0, -102.0, 100.0, 101.0, 102.0].map(|x| [x, 50.0, 50.0]);
        let beside = [3.0, 6.0, 9.0].map(|y| [7.0, y, 0.0]);
        for [x, y, z] in far.into_iter().chain(beside) {
            let base = u32::try_from(vertices.len()).unwrap();
            vertices.extend([[x, y, z], [x, y + 1.0, z], [x, y, z + 1.0]]);
            triangles.push([base, base + 1, base + 2]);
        }
        let bvh = Bvh::new(&Mesh { vertices, triangles, ..Mesh::default() }).unwrap();
        let leaf_of = |t: u32| {
            bvh.nodes.iter().position(|n| {
                n.children == 0
                    && bvh.order.get(n.first..n.first + n.count).is_some_and(|o| o.contains(&t))
            })
        };
        assert_ne!(leaf_of(0), leaf_of(1));
        let found = bvh.first_crossing([0.0; 3], [10.0, 0.0, 0.0]);
        assert_eq!(found.map(f64::to_bits), Some(0.7_f64.to_bits()));
    }

    /// Searching a small tree ends: a mutant that makes the walk loop for ever fails here
    /// within a minute, in the first test binary, before the tests that would only wait
    /// for it (TESTING.md T11). The segment's box meets the faces at z = 0 and x + y + z = 1.
    #[test]
    fn searching_a_tetrahedron_ends_in_time() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let m = Mesh {
                vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
                ..Mesh::default()
            };
            let found = Bvh::new(&m).map(|b| b.near_segment([0.2, 0.2, -1.0], [0.2, 0.2, 1.0]));
            tx.send(found).unwrap_or(());
        });
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(60)), Ok(Ok(vec![0, 3])));
    }
}
