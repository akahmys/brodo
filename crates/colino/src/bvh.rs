//! A tree of axis-aligned boxes over a mesh's triangles (ARCHITECTURE.md §5.1, ADR-0027),
//! for the triangle nearest a point. A node's triangles are split in two by the surface area
//! heuristic over their centres binned along each axis, or, where their centres share one
//! bin on every axis, at the median along the box's longest side, down to a few a leaf;
//! building and walking use an explicit stack. Of triangles at one distance, the lowest-numbered is nearest, so
//! that the answer does not depend on the walk; for the triangle nearest a segment,
//! ARCHITECTURE.md §5.1 says which is taken.

use crate::distance::{Point, on_triangle, squared};
use crate::intersect::{crossing, nearest};

mod build;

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

/// A node: its box, the `count` triangles of `held` from `first` it holds, and its
/// children, numbered `children` and `children + 1`, or 0 for a leaf.
#[derive(Debug, Clone)]
pub(crate) struct Node {
    pub(crate) bounds: Aabb,
    pub(crate) first: u32,
    pub(crate) count: u32,
    pub(crate) children: u32,
}

/// A place in a list, by its `u32` number; past every list's end where `usize` is narrower.
fn at(i: u32) -> usize {
    usize::try_from(i).unwrap_or(usize::MAX)
}

impl Node {
    /// Its children's numbers; nothing for a leaf.
    pub(crate) fn children(&self) -> Option<[usize; 2]> {
        (self.children != 0).then(|| [at(self.children), at(self.children).saturating_add(1)])
    }
}

/// A triangle as a leaf holds it: its number and its vertices', together, so that a walk
/// reads its leaf's triangles in one place.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Held {
    pub(crate) triangle: u32,
    vertices: [u32; 3],
}

/// A tree of boxes over a mesh's triangles, holding each vertex once.
#[derive(Debug, Clone)]
pub struct Bvh {
    pub(crate) nodes: Vec<Node>,
    /// The mesh's vertices.
    vertices: Vec<Point>,
    /// The triangles, ordered so that each node's are together.
    held: Vec<Held>,
    /// Each triangle's place in `held`, by its number.
    places: Vec<u32>,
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
    /// The distance from `p` to the nearest triangle, and that triangle's number: of
    /// triangles at one distance, the lowest-numbered. Nothing for a mesh with no triangle.
    pub fn nearest(&self, p: Point) -> Option<(f64, u32)> {
        self.nearest_within(p, f64::INFINITY).map(|(d, _, i)| (d, i))
    }

    /// As `nearest`, with that triangle's point nearest `p`, if it lies no farther than
    /// `most`: boxes farther are passed over. Nothing when `most` is below zero or NaN.
    pub fn nearest_within(&self, p: Point, most: f64) -> Option<(f64, Point, u32)> {
        self.nearest_where(p, most, |_| true)
    }

    /// As `nearest_within`, of the triangles `keep` accepts.
    pub(crate) fn nearest_where(
        &self,
        p: Point,
        most: f64,
        keep: impl Fn([Point; 3]) -> bool,
    ) -> Option<(f64, Point, u32)> {
        // A node is passed only when its box lies farther than `most`, or the best distance
        // so far, by more than a distance found may lie below the true one, so that no
        // triangle a scan of every triangle would choose is left out.
        let margin = DISTANCE_ROUNDING * self.reach(&[p]);
        let mut best: Option<(f64, Point, u32)> = None;
        let mut stack = Stack::root();
        while let Some(id) = stack.pop() {
            let Some(node) = self.nodes.get(id) else { continue };
            let gap = node.bounds.squared_to(p).sqrt();
            if gap > best.map_or(most, |(d, ..)| d.sqrt().min(most)) + margin {
                continue;
            }
            let Some([a, b]) = node.children() else {
                for h in self.held(node) {
                    let Some([t0, t1, t2]) = self.whole(h) else { continue };
                    let t = [*t0, *t1, *t2];
                    let i = h.triangle;
                    if !keep(t) {
                        continue;
                    }
                    tested();
                    let q = on_triangle(p, t);
                    let d = squared(p, q);
                    if best.is_none_or(|(b, _, j)| d.total_cmp(&b).then(i.cmp(&j)).is_lt()) {
                        best = Some((d, q, i));
                    }
                }
                continue;
            };
            // The nearer child last, so that it is walked first.
            let near =
                |c: usize| self.nodes.get(c).map_or(f64::INFINITY, |n| n.bounds.squared_to(p));
            if near(a) <= near(b) {
                stack.extend([b, a]);
            } else {
                stack.extend([a, b]);
            }
        }
        best.map(|(d, q, i)| (d.sqrt(), q, i)).filter(|(d, ..)| *d <= most)
    }

    /// Whether a triangle `keep` accepts lies at distance 0 from `p`, as `nearest_where`
    /// finds one: a node is passed when its box lies farther than a distance found may lie
    /// below the true one, and the walk ends at the first such triangle.
    pub(crate) fn touches(&self, p: Point, keep: impl Fn([Point; 3]) -> bool) -> bool {
        self.each_touching(p, keep, |_| true)
    }

    /// Gives `found` each triangle `keep` accepts at distance 0 from `p`, as `touches` finds
    /// them, in no order, until it answers true: whether one did.
    pub(crate) fn each_touching(
        &self,
        p: Point,
        keep: impl Fn([Point; 3]) -> bool,
        mut found: impl FnMut(u32) -> bool,
    ) -> bool {
        let margin = DISTANCE_ROUNDING * self.reach(&[p]);
        let mut stack = Stack::root();
        while let Some(id) = stack.pop() {
            let Some(node) = self.nodes.get(id) else { continue };
            if node.bounds.squared_to(p).sqrt() > margin {
                continue;
            }
            let Some([a, b]) = node.children() else {
                for h in self.held(node) {
                    let Some([t0, t1, t2]) = self.whole(h) else { continue };
                    let t = [*t0, *t1, *t2];
                    let i = h.triangle;
                    if !keep(t) {
                        continue;
                    }
                    if squared(p, on_triangle(p, t)) == 0.0 && found(i) {
                        return true;
                    }
                }
                continue;
            };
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
            if let Some(children) = node.children() {
                stack.extend(children);
                continue;
            }
            for h in self.held(node) {
                let Some([t0, t1, t2]) = self.whole(h) else { continue };
                let t = [*t0, *t1, *t2];
                let i = h.triangle;
                if meets(&t.iter().fold(Aabb::EMPTY, |x, p| x.grow(*p))) {
                    out.push(i);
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
            let Some([l, r]) = node.children() else {
                for h in self.held(node) {
                    let Some([t0, t1, t2]) = self.whole(h) else { continue };
                    let t = [*t0, *t1, *t2];
                    let i = h.triangle;
                    if !keep(t) {
                        continue;
                    }
                    tested();
                    let (s, d) = nearest(a, b, t);
                    if best.is_none_or(|(_, e, j)| d.total_cmp(&e).then(i.cmp(&j)).is_lt()) {
                        best = Some((s, d, i));
                    }
                }
                continue;
            };
            // The nearer child last, so that it is walked first.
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
            let Some([l, r]) = node.children() else {
                for h in self.held(node) {
                    let Some([t0, t1, t2]) = self.whole(h) else { continue };
                    let t = [*t0, *t1, *t2];
                    tested();
                    if let Some(s) = crossing(a, b, t) {
                        best = Some(best.map_or(s, |x| x.min(s)));
                    }
                }
                continue;
            };
            // The nearer child last, so that it is walked first.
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

    /// The triangles `node` holds.
    pub(crate) fn held(&self, node: &Node) -> &[Held] {
        let first = at(node.first);
        self.held.get(first..first.saturating_add(at(node.count))).unwrap_or(&[])
    }

    /// The corners of a triangle held, by reference: a query copying them itself is a tenth
    /// faster than one given them within an `Option` (2026-12-26, Apple M5).
    pub(crate) fn whole(&self, h: &Held) -> Option<[&Point; 3]> {
        let [a, b, c] = h.vertices;
        let v = |i: u32| self.vertices.get(at(i));
        Some([v(a)?, v(b)?, v(c)?])
    }

    /// Every triangle's corners, in the mesh's order.
    pub(crate) fn triangles(&self) -> impl Iterator<Item = [Point; 3]> {
        (0..self.len()).filter_map(|i| self.corners(i))
    }

    /// The box holding every triangle, its least and greatest corner; nothing for a mesh
    /// with none.
    pub fn bounds(&self) -> Option<(Point, Point)> {
        let root = self.nodes.first().filter(|n| n.count > 0)?;
        Some((root.bounds.lo, root.bounds.hi))
    }

    /// Triangle `i`'s corners.
    pub fn corners(&self, i: u32) -> Option<[Point; 3]> {
        self.whole(self.held.get(at(*self.places.get(at(i))?))?).map(|t| t.map(|p| *p))
    }

    /// The number of triangles.
    pub fn len(&self) -> u32 {
        u32::try_from(self.held.len()).unwrap_or(u32::MAX)
    }

    /// Whether the mesh has no triangle.
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }
}

#[cfg(test)]
mod tests;
