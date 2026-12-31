//! The boxes a tree over a mesh's triangles is made of (ARCHITECTURE.md §5.1, ADR-0027), and
//! how far a point lies from one and where a segment enters one.

use crate::distance::Point;

/// A box, its smallest and largest corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Aabb {
    pub(crate) lo: Point,
    pub(crate) hi: Point,
}

impl Aabb {
    /// The box holding nothing.
    pub(super) const EMPTY: Aabb = Aabb { lo: [f64::INFINITY; 3], hi: [f64::NEG_INFINITY; 3] };

    /// The smallest box holding this one and `p`.
    pub(super) fn grow(self, p: Point) -> Aabb {
        let [l0, l1, l2] = self.lo;
        let [h0, h1, h2] = self.hi;
        Aabb {
            lo: [l0.min(p[0]), l1.min(p[1]), l2.min(p[2])],
            hi: [h0.max(p[0]), h1.max(p[1]), h2.max(p[2])],
        }
    }

    /// The smallest box holding both.
    pub(super) fn join(self, o: Aabb) -> Aabb {
        Aabb {
            lo: [0, 1, 2].map(|k| self.lo[k].min(o.lo[k])),
            hi: [0, 1, 2].map(|k| self.hi[k].max(o.hi[k])),
        }
    }

    /// Half the box's surface area; 0 for an empty one.
    pub(super) fn half_area(&self) -> f64 {
        let [x, y, z] = [0, 1, 2].map(|k| (self.hi[k] - self.lo[k]).max(0.0));
        x * y + y * z + z * x
    }

    /// The squared distance from `p` to the box, zero inside it.
    pub(super) fn squared_to(&self, p: Point) -> f64 {
        let gap = |k: usize, c: f64| {
            let (lo, hi) =
                (self.lo.get(k).copied().unwrap_or(0.0), self.hi.get(k).copied().unwrap_or(0.0));
            (lo - c).max(0.0).max(c - hi)
        };
        let [x, y, z] = [gap(0, p[0]), gap(1, p[1]), gap(2, p[2])];
        x * x + y * y + z * z
    }
}

/// Where the segment from `a` to `b` enters box `x` widened by `margin`, as a fraction, if
/// it meets it within [0, 1].
pub(super) fn entry(x: &Aabb, a: Point, b: Point, margin: f64) -> Option<f64> {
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
