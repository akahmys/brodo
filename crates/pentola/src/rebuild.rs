//! An offset's and a shell's Hermite data (ARCHITECTURE.md §8.8, ADR-0064), found by the
//! distance its values are measured by, so that Dual Contouring of them keeps the sharp
//! edges the distance holds.
//!
//! An offset by r is the level set s·d = r, d the distance to the operand's surface and s
//! the side its Hermite data give, which changes along an edge at the operand's own
//! crossing, since beside a small offset the operand crosses the edge too. A lattice point
//! is searched for only where the result's value at its voxel's centre, √3/2 of a voxel
//! away, leaves its side in doubt.
//!
//! A shell's outer wall is the operand's surface, its crossings kept, and its inner wall
//! the operand's inward offset by the thickness.

use brodo::error::FieldError;
use brodo::hermite::Hermite;
use brodo::tree::Coord;

use crate::crossings::{CORNER, Edge, Hit, Lattice, Raw, Region, Rule, Surface, made, root};
use crate::error::SdfError;
use crate::sdf::Sdf;

/// What an offset's or a shell's data are found from.
struct Moved<'a> {
    /// The result's values.
    result: &'a Sdf,
    lattice: Lattice<'a>,
    /// The operand's data, and their surface.
    own: &'a Hermite,
    near: &'a Surface,
    /// The offset's distance; below zero, a shell's thickness when `wall`.
    distance: f64,
    /// Whether the operand's surface is kept as the outer wall.
    wall: bool,
}

impl Moved<'_> {
    /// The value at `p`, on the operand's side `inside`, searched for no farther than
    /// `most`: the offset's, or the inner wall's, negative in the wall.
    fn value(&self, p: [f64; 3], inside: bool, most: f64) -> Hit {
        let hit = self.near.hit(p, inside, most);
        if self.wall {
            Hit { value: self.distance - hit.value, normal: hit.normal.map(|x| -x), ..hit }
        } else {
            Hit { value: hit.value - self.distance, ..hit }
        }
    }
}

impl Rule for Moved<'_> {
    type Region<'a>
        = Region<'a>
    where
        Self: 'a;

    fn region(&self, o: Coord) -> Result<Region<'_>, FieldError> {
        Region::of(self.own, o)
    }

    fn inside(&self, r: &Region<'_>, v: Coord, place: usize) -> Result<bool, FieldError> {
        let own = r.inside(place);
        if self.distance == 0.0 || (self.wall && !own) {
            return Ok(own);
        }
        let value = f64::from(self.result.grid().value_at(v)?);
        if value.abs() > CORNER * self.lattice.h {
            return Ok(value < 0.0);
        }
        // Farther than the distance, a point is on its side whatever its own.
        Ok(self.value(self.lattice.corner(v), own, self.distance.abs()).value < 0.0)
    }

    fn crossing(&self, r: &Region<'_>, edge: &Edge) -> Result<Raw, FieldError> {
        if let Some(c) = r.crossing(edge).filter(|_| self.wall || self.distance == 0.0) {
            // A wall's outside end is the operand's where the operand crosses its edge.
            return Ok(Raw::of(c));
        }
        // Everywhere on the edge the surface lies within the distance and the edge's length.
        let most = self.distance.abs() + 2.0 * self.lattice.h;
        let at = |f: f64| self.value(edge.at(&self.lattice, f), r.side(edge, f), most);
        let (fraction, hit) = root(edge, self.lattice.h, at, |hit| *hit);
        Ok(Raw { fraction, normal: hit.normal, group: hit.group })
    }
}

/// Hermite data of the surface `result` holds, the operand of data `own` and surface `near`
/// offset by `distance`, on `result`'s topology and lattice, each crossing in the group of
/// the face it is measured from.
pub(crate) fn rebuilt(
    result: &Sdf,
    own: &Hermite,
    near: &Surface,
    distance: f64,
) -> Result<Hermite, SdfError> {
    moved(Moved { result, lattice: Lattice::new(result.meta())?, own, near, distance, wall: false })
}

/// Hermite data of the wall `result` holds, the operand of data `own` and surface `near`
/// hollowed to `thickness`, as [`rebuilt`] gives an offset's.
pub(crate) fn walls(
    result: &Sdf,
    own: &Hermite,
    near: &Surface,
    thickness: f64,
) -> Result<Hermite, SdfError> {
    let lattice = Lattice::new(result.meta())?;
    moved(Moved { result, lattice, own, near, distance: -thickness, wall: true })
}

/// The Hermite data `rule` gives, on its result's topology and with its operand's groups.
fn moved(rule: Moved<'_>) -> Result<Hermite, SdfError> {
    made(rule.result.grid().topology(), rule.own.group_names().to_vec(), &rule)
}

#[cfg(test)]
mod tests;
