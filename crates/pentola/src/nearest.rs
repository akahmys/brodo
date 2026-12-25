//! The point of a surface nearest a point (ARCHITECTURE.md §8.6, ADR-0064): `colino`'s tree
//! of boxes over a mesh's triangles, which offsets and shells search for each voxel's
//! distance, given to a user who needs the point too.

use colino::bvh::Bvh;
use colino::mesh::Mesh;

use crate::error::SdfError;

/// A mesh's surface, searched for its point nearest a given one: made once over the mesh,
/// of which it keeps what it needs, and searched by any number of threads.
#[derive(Debug, Clone)]
pub struct Nearest {
    bvh: Bvh,
}

/// The point of a surface nearest a given one.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Found {
    /// Its distance from the point given.
    pub distance: f64,
    /// Where it lies.
    pub point: [f64; 3],
    /// The triangle it lies on, by its place in the mesh's `triangles`: of triangles at one
    /// distance, the lowest-numbered, so that [`Mesh::group`] gives the face's group.
    pub triangle: u32,
}

impl Nearest {
    /// The search over `mesh`'s triangles, whether or not they close a surface; its groups
    /// and unit are not read. Refused as `Mesh` when a triangle names a vertex the mesh
    /// lacks, or one that is not finite.
    pub fn new(mesh: &Mesh) -> Result<Nearest, SdfError> {
        Ok(Nearest { bvh: Bvh::new(mesh)? })
    }

    /// The search over a mesh this crate made, each index of which names a finite vertex, so
    /// that only its size is refused, as `MeshTooLarge`.
    pub(crate) fn over(mesh: &Mesh) -> Result<Nearest, SdfError> {
        Nearest::new(mesh).map_err(|_| SdfError::MeshTooLarge)
    }

    /// The surface's point nearest `p`; nothing for a mesh with no triangle, or when a
    /// coordinate of `p` is not finite.
    pub fn nearest(&self, p: [f64; 3]) -> Option<Found> {
        self.within(p, f64::INFINITY)
    }

    /// The surface's point nearest `p`, as [`Nearest::nearest`] gives it, if it lies no
    /// farther than `most`, and nothing otherwise, or when `most` is below zero or NaN or a
    /// coordinate of `p` is not finite. What lies farther is passed over, so that a search
    /// costs less the less `most` is.
    pub fn within(&self, p: [f64; 3], most: f64) -> Option<Found> {
        // No box can be told farther than another from such a point, so that the walk would
        // test every triangle.
        if !p.iter().all(|x| x.is_finite()) {
            return None;
        }
        let (distance, point, triangle) = self.bvh.nearest_within(p, most)?;
        Some(Found { distance, point, triangle })
    }

    /// The distance from `p` to the surface if it is no more than `most`; as far as can be
    /// otherwise.
    pub(crate) fn distance(&self, p: [f64; 3], most: f64) -> f64 {
        self.within(p, most).map_or(f64::INFINITY, |f| f.distance)
    }
}
