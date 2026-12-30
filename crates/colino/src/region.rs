//! A region of a mesh converted alone, for a level of grids laid only where a coarser one is
//! not enough ([`brodo::levels`]; ARCHITECTURE.md §5.1, ADR-0068).
//!
//! A [`Source`] holds a mesh with its tree of triangles, built once, whatever is converted
//! from it: level 0 whole, each finer level's region, and the Hermite data of each. A region
//! is given by its leaves, and comes out with the leaves the mesh's band has there, those
//! past the region's upper sides included, where the lattice points and edges on its upper
//! faces belong. Its values, signs and crossings are bit for bit those of the whole mesh
//! converted at that voxel size and cut to those leaves, for a closed mesh, consistently
//! oriented where the sign is the winding number's; what another mesh gives is not promised.
//!
//! What a region lacks is its level above: a place in the region but in no leaf is farther
//! from the surface than the band, inside or outside as the level above says. So the field is
//! no SDF by brodo's convention, and its metadata do not claim it, nor are the signs and
//! crossings a set alone, but a level's part of a [`HermiteLevels`].
//!
//! A ball converted at a voxel of 1, and at 1/2 where x is 4 or more:
//!
//! ```
//! use brodo::hermite::HermiteLevels;
//! use brodo::levels::Levels;
//! use colino::convert::Options;
//! use colino::mesh::Mesh;
//! use colino::region::Source;
//!
//! // An octahedron, its corners 10 from the origin, its faces turned outward.
//! let corners = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
//! let mesh = Mesh::new(
//!     corners.map(|c| c.map(|x| 10.0 * f64::from(x))).to_vec(),
//!     vec![[0, 2, 4], [2, 1, 4], [1, 3, 4], [3, 0, 4], [2, 0, 5], [1, 2, 5], [3, 1, 5], [0, 3, 5]],
//! )
//! .with_unit(Some("millimeter".into()));
//! let source = Source::new(&mesh)?;
//!
//! // Level 0 whole, its octants refined whose lowest corner has x of 4 or more: each is one
//! // leaf of the next level, named here by any of its voxels.
//! let whole = source.convert(&Options::new(1.0))?;
//! let (mut masks, mut region) = (Vec::new(), Vec::new());
//! for n in whole.topology.leaf_numbers() {
//!     let o = whole.topology.leaf_origin(n)?;
//!     let mut mask = 0_u8;
//!     for k in 0..8 {
//!         let at = [0, 1, 2].map(|a| o[a] + 4 * (k >> a & 1));
//!         if at[0] >= 4 {
//!             mask |= 1 << k;
//!             region.push(at.map(|c| 2 * c));
//!         }
//!     }
//!     masks.push(mask);
//! }
//!
//! // The region alone, at half the voxel size, and both levels' Hermite data as one set.
//! let fine = source.convert_region(&Options::new(0.5), &region)?;
//! let (coarse, finer) = (source.hermite(&whole)?, source.hermite_region(&fine)?);
//! let levels = Levels::new(vec![whole.topology, fine.topology], vec![masks])?;
//! let parts = vec![
//!     (coarse.set.signs().clone(), coarse.set.crossings().clone()),
//!     (finer.signs, finer.crossings),
//! ];
//! let set = HermiteLevels::new(levels, parts, mesh.group_names.clone())?;
//! assert_eq!(set.levels().count(), 2);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! [`HermiteLevels`]: brodo::hermite::HermiteLevels

use brodo::field::Field;
use brodo::hermite::Crossings;
use brodo::meta::GridMeta;
use brodo::topology::Topology;
use brodo::tree::Coord;

use crate::convert::{self, Accuracy, Cells, Converted, Options, Sign};
use crate::error::{ConvertError, HermiteError, MeshError};
use crate::hermite::{self, Produced};
use crate::mesh::Mesh;
use crate::winding::Winding;

/// A mesh and its tree of triangles, for every conversion made from it.
pub struct Source<'a> {
    mesh: &'a Mesh,
    winding: Winding,
}

impl<'a> Source<'a> {
    /// Builds `mesh`'s tree. A mesh whose triangle names a vertex it lacks, or that holds one
    /// that is not finite, is refused.
    pub fn new(mesh: &'a Mesh) -> Result<Source<'a>, MeshError> {
        Ok(Source { mesh, winding: Winding::new(mesh)? })
    }

    /// The mesh converted whole, as [`convert`](crate::convert::convert) converts it.
    pub fn convert(&self, o: &Options) -> Result<Converted, ConvertError> {
        convert::whole(self.mesh, &self.winding, o)
    }

    /// The mesh's Hermite data on its conversion `c`, as [`hermite`](crate::hermite::hermite)
    /// gives them.
    pub fn hermite(&self, c: &Converted) -> Result<Produced, HermiteError> {
        hermite::whole(self.mesh, &self.winding, c)
    }

    /// The mesh converted in a region alone: the leaves holding `voxels`, each voxel naming
    /// its leaf, in any order and as often as you like, and the leaves past their upper sides.
    /// `o` is the region's own, its voxel size the finer level's. Refused as `convert`
    /// refuses, a mesh that reaches beyond the voxel coordinates outside the region too.
    pub fn convert_region(&self, o: &Options, voxels: &[Coord]) -> Result<Region, ConvertError> {
        let cells = Cells::of(voxels);
        let (topology, field, meta) = convert::part(self.mesh, &self.winding, o, &cells)?;
        Ok(Region { topology, field, meta, sign: o.sign, accuracy: o.accuracy })
    }

    /// The mesh's Hermite data on `r`, a region of its conversion, by the region's sign and
    /// accuracy. The sign of a point past the region's leaves is found as theirs are, so that
    /// an edge leaving them has its crossing.
    pub fn hermite_region(&self, r: &Region) -> Result<RegionHermite, HermiteError> {
        let (signs, crossings, unhit) = hermite::part(self.mesh, &self.winding, r)?;
        Ok(RegionHermite { signs, crossings, unhit })
    }
}

/// A region of a mesh converted alone.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Region {
    /// The leaves the band has in the region and past its upper sides; no tile.
    pub topology: Topology,
    /// Signed distances, negative inside, ±N·h beyond the band. A voxel in no leaf reads the
    /// background, +N·h, which does not say that it is outside.
    pub field: Field<f32>,
    /// The region's voxel size, unit and transform, without the SDF convention's key.
    pub meta: GridMeta,
    /// The sign the conversion used, which Hermite data from it uses too.
    pub sign: Sign,
    /// The accuracy its winding numbers were found at, which Hermite data from it uses too.
    pub accuracy: Accuracy,
}

/// A region's Hermite data on its topology: a level's part of a set on levels
/// ([`HermiteLevels`](brodo::hermite::HermiteLevels)), which checks it.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct RegionHermite {
    /// Each lattice point's sign, 1 inside.
    pub signs: Field<u8>,
    /// The crossings, their groups the mesh's.
    pub crossings: Crossings,
    /// Crossed edges whose data came from the nearest triangle, none being hit.
    pub unhit: u64,
}
