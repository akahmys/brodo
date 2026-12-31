//! A mesh converted, as the tests of the operations on SDFs take it.

use brodo::hermite::Hermite;
use colino::convert::{Options, convert};
use colino::hermite::hermite;
use colino::mesh::Mesh;
use pentola::sdf::Sdf;

/// `mesh` converted at voxel size `h`, and its Hermite data.
pub fn converted(mesh: &Mesh, h: f64) -> Result<(Sdf, Hermite), Box<dyn std::error::Error>> {
    let c = convert(mesh, &Options::new(h))?;
    let set = hermite(mesh, &c)?.set;
    Ok((Sdf::from_converted(c)?, set))
}
