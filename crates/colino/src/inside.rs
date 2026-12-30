//! Whether points and voxels are inside a mesh by a sign, and a conversion's lattice
//! (ARCHITECTURE.md §5.1, ADR-0027): what conversion, Hermite data and `pentola`'s report
//! share, given to `pentola` under `#[doc(hidden)]` (ADR-0064).

use brodo::meta::GridMeta;
use brodo::tree::Coord;

use crate::convert::Sign;
use crate::distance::Point;
use crate::parity;
use crate::winding::{Accuracy, Winding};

/// Whether points are inside, by a sign.
pub struct Inside<'a> {
    winding: &'a Winding,
    sign: Sign,
    accuracy: Accuracy,
}

impl<'a> Inside<'a> {
    pub fn new(winding: &'a Winding, sign: Sign, accuracy: Accuracy) -> Inside<'a> {
        Inside { winding, sign, accuracy }
    }

    pub fn at(&self, p: Point) -> bool {
        self.at_distance(p, self.winding.nearest(p))
    }

    /// Whether `p`, at distance `d` from the mesh, is inside. A point on the mesh, at
    /// distance exactly 0, is inside whatever the sign asked for, as Hermite data takes it:
    /// on a face buried in another part, on any face of a box, and on a face two parts
    /// share alike, where the winding number would turn on a rounded zero's sign and
    /// parity on the side its lines are moved to.
    pub(crate) fn at_distance(&self, p: Point, d: Option<f64>) -> bool {
        d == Some(0.0) || self.off_mesh(p)
    }

    /// Whether `p`, not on the mesh, is inside by the sign asked for.
    fn off_mesh(&self, p: Point) -> bool {
        match self.sign {
            Sign::Winding => self.winding.number(p, self.accuracy) >= 0.5,
            Sign::Parity => parity::inside(self.winding.bvh(), p),
        }
    }

    /// Whether voxels, one leaf's or a few, are inside, each as `at_distance` finds it.
    pub(crate) fn voxels(&self) -> Voxels<'_> {
        let lines = (self.sign == Sign::Parity).then(|| parity::Lines::new(self.winding.bvh()));
        Voxels { inside: self, lines }
    }
}

/// Whether voxels are inside: by parity, the voxels on each line share its crossings.
pub(crate) struct Voxels<'a> {
    inside: &'a Inside<'a>,
    lines: Option<parity::Lines<'a>>,
}

impl Voxels<'_> {
    /// Whether voxel `v`, its point `p` on a lattice, at distance `d` from the mesh, is
    /// inside, as [`Inside::at_distance`] finds it.
    pub(crate) fn at_distance(&mut self, v: Coord, p: Point, d: Option<f64>) -> bool {
        d == Some(0.0) || self.off_mesh(v, p)
    }

    /// Whether voxel `v`, its point `p` on a lattice not on the mesh, is inside.
    pub(crate) fn off_mesh(&mut self, v: Coord, p: Point) -> bool {
        match &mut self.lines {
            Some(lines) => lines.inside(v, p),
            None => self.inside.off_mesh(p),
        }
    }
}

/// A conversion's lattice: voxel v's corner at `origin + h·v`, as conversion places it.
#[derive(Debug, Clone, Copy)]
pub struct Lattice {
    pub origin: Point,
    pub h: Point,
}

impl Lattice {
    /// The lattice of a grid's transform; none unless the transform is aligned with the
    /// axes, an entry off the diagonal 0 and not NaN, each voxel size positive and finite,
    /// and the origin finite.
    pub(crate) fn of(meta: &GridMeta) -> Option<Lattice> {
        let (mut origin, mut h) = ([0.0; 3], [0.0; 3]);
        for (k, row) in meta.transform.iter().enumerate() {
            let off_axis = row.iter().take(3).enumerate().any(|(j, x)| j != k && *x != 0.0);
            let scale = row.get(k).copied().unwrap_or(0.0);
            let at = row.get(3).copied().unwrap_or(0.0);
            let positive = scale.partial_cmp(&0.0) == Some(std::cmp::Ordering::Greater);
            if off_axis || !positive || !scale.is_finite() || !at.is_finite() {
                return None;
            }
            (h[k], origin[k]) = (scale, at);
        }
        Some(Lattice { origin, h })
    }

    /// Voxel `v`'s corner.
    pub(crate) fn world(&self, v: Coord) -> Point {
        self.at(v.map(f64::from))
    }

    /// The point at `v` in index space, given in `f64` so that it may lie beyond the `i32`
    /// range.
    pub(crate) fn at(&self, v: Point) -> Point {
        [0, 1, 2].map(|k| self.origin[k] + self.h[k] * v[k])
    }
}
