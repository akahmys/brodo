//! A solid as its signed distance field and its Hermite data together (ARCHITECTURE.md
//! §8.8, ADR-0064), which Booleans, offsets, openings, closings and shells take and give
//! whole, so that Dual Contouring of a result keeps its sharp edges and its faces' groups.

use brodo::hermite::Hermite;

use crate::combine::{Blended, combined};
use crate::crossings::Surface;
use crate::csg::{self, Hard, Join, boolean};
use crate::error::SdfError;
use crate::offset::{self, checked, finite, hollowed, shifted, thick};
use crate::rebuild::{rebuilt, walls};
use crate::sdf::Sdf;

/// A solid's SDF and the Hermite data of its surface, on one lattice.
///
/// Each operation gives the SDF the function of its name in [`csg`] and
/// [`offset`] gives, and with it the result's Hermite data, for
/// [`dual_contour`](crate::contour::dual_contour) with `sdf().meta()`, or another operation:
///
/// - each crossing in the group of the operand's face it lies on, or is measured from; a
///   round's and a bevel's in that of the nearer operand's. The result has the group names
///   of both operands, a name both hold one group;
/// - of a surface that crosses one edge of the lattice more than once, one crossing, or
///   none where the edge's ends are on one side; which is not promised.
///
/// Refused as `Hermite`, besides as those functions refuse, when the result's Hermite data
/// would break their format, as they do where an operand's SDF and data are not of one
/// surface.
///
/// ```
/// use colino::convert::{Options as Convert, convert};
/// use colino::hermite::hermite;
/// use colino::mesh::Mesh;
/// use pentola::contour::dual_contour;
/// use pentola::sdf::Sdf;
/// use pentola::solid::Solid;
/// use pentola::{csg, offset};
///
/// // A box's corners lie by its bits: x the first, y the second, z the third.
/// let block = |lo: [f64; 3], hi: [f64; 3]| -> Result<Solid, Box<dyn std::error::Error>> {
///     let corner = |k: usize| [0, 1, 2].map(|a| if k >> a & 1 == 0 { lo[a] } else { hi[a] });
///     let mesh = Mesh::new((0..8).map(corner).collect(), vec![
///         [0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4],
///         [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5],
///     ]);
///     let converted = convert(&mesh, &Convert::new(0.5).with_unit(Some("mm".into())))?;
///     let data = hermite(&mesh, &converted)?.set;
///     Ok(Solid::from_parts(Sdf::from_converted(converted)?, data))
/// };
/// let part = block([0.1; 3], [8.1; 3])?;
/// let slot = block([3.1, -1.0, 5.1], [5.1, 9.0, 9.0])?;
/// let cut = part.difference(&slot, &csg::Options::new())?;
/// let grown = cut.offset(0.5, &offset::Options::new())?;
/// let mesh = dual_contour(grown.hermite(), grown.sdf().meta())?;
/// // The slot's lower edge, still sharp, its sides and floor half a unit in.
/// let edge = [3.6, 5.6];
/// assert!(mesh.vertices.iter().any(|v| {
///     (v[0] - edge[0]).abs() < 1e-6 && (v[2] - edge[1]).abs() < 1e-6
/// }));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone)]
pub struct Solid {
    sdf: Sdf,
    hermite: Hermite,
}

impl Solid {
    /// An SDF and the Hermite data of its surface, such as `colino` makes of one
    /// conversion. That they are of one surface, on one lattice, is taken on the caller's
    /// word; their topologies may differ.
    pub fn from_parts(sdf: Sdf, hermite: Hermite) -> Solid {
        Solid { sdf, hermite }
    }

    /// Its SDF.
    pub fn sdf(&self) -> &Sdf {
        &self.sdf
    }

    /// Its surface's Hermite data.
    pub fn hermite(&self) -> &Hermite {
        &self.hermite
    }

    /// Its SDF and Hermite data, the solid given up.
    pub fn into_parts(self) -> (Sdf, Hermite) {
        (self.sdf, self.hermite)
    }

    /// The union with `other`, as [`csg::union`] joins and refuses.
    pub fn union(self, other: &Solid, options: &csg::Options) -> Result<Solid, SdfError> {
        self.joined_with(Hard::Union, other, options.join())
    }

    /// The solid with `other` taken out, as [`csg::difference`] joins and refuses.
    pub fn difference(self, other: &Solid, options: &csg::Options) -> Result<Solid, SdfError> {
        self.joined_with(Hard::Difference, other, options.join())
    }

    /// The intersection with `other`, as [`csg::intersection`] joins and refuses.
    pub fn intersection(self, other: &Solid, options: &csg::Options) -> Result<Solid, SdfError> {
        self.joined_with(Hard::Intersection, other, options.join())
    }

    /// The Boolean of the solid and `other`.
    fn joined_with(self, operation: Hard, other: &Solid, join: Join) -> Result<Solid, SdfError> {
        let sets = (&self.hermite, &other.hermite);
        if join == Join::Hard {
            let sdf = boolean(operation, self.sdf, &other.sdf, join)?;
            let hermite = combined((operation, join), &sdf, sets, None)?;
            return Ok(Solid { sdf, hermite });
        }
        let sdf = boolean(operation, self.sdf.clone(), &other.sdf, join)?;
        let first = Surface::new(&self.hermite, self.sdf.meta())?;
        let second = Surface::new(&other.hermite, other.sdf.meta())?;
        let blended = [
            Blended { sdf: &self.sdf, surface: &first },
            Blended { sdf: &other.sdf, surface: &second },
        ];
        let hermite = combined((operation, join), &sdf, sets, Some(blended))?;
        Ok(Solid { sdf, hermite })
    }

    /// The solid offset by `distance`, outwards when positive, as
    /// [`offset::offset`] does and refuses given its Hermite data.
    pub fn offset(self, distance: f64, options: &offset::Options) -> Result<Solid, SdfError> {
        let distance = finite(distance)?;
        let near = Surface::new(&self.hermite, self.sdf.meta())?;
        let sdf = shifted(self.sdf, near.near(), distance, options.max_regions())?;
        let hermite = rebuilt(&sdf, &self.hermite, &near, distance)?;
        Ok(Solid { sdf, hermite })
    }

    /// The solid opened by `radius`, offset by −`radius` and by `radius`, as
    /// [`offset::opening`] does and refuses given its Hermite data.
    pub fn opening(self, radius: f64, options: &offset::Options) -> Result<Solid, SdfError> {
        let radius = checked(radius)?;
        self.offset(-radius, options)?.offset(radius, options)
    }

    /// The solid closed by `radius`, offset by `radius` and by −`radius`, as
    /// [`offset::closing`] does and refuses given its Hermite data.
    pub fn closing(self, radius: f64, options: &offset::Options) -> Result<Solid, SdfError> {
        let radius = checked(radius)?;
        self.offset(radius, options)?.offset(-radius, options)
    }

    /// The solid hollowed to a closed wall `thickness` thick, inwards from its surface, as
    /// [`offset::shell`] does and refuses given its Hermite data; its outer wall's
    /// crossings are the solid's own.
    pub fn shell(self, thickness: f64, options: &offset::Options) -> Result<Solid, SdfError> {
        let thickness = thick(thickness)?;
        let near = Surface::new(&self.hermite, self.sdf.meta())?;
        let sdf = hollowed(self.sdf, near.near(), thickness, options.max_regions())?;
        let hermite = walls(&sdf, &self.hermite, &near, thickness)?;
        Ok(Solid { sdf, hermite })
    }
}
