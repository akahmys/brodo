//! An SDF's mass properties (ARCHITECTURE.md §8.7, ADR-0064): its volume, its centroid and
//! its inertia tensor about the centroid at unit density, and its surface's area.
//!
//! Given Hermite data, the moments are integrated over Dual Contouring's closed mesh by the
//! divergence theorem: each triangle with a reference point makes a signed tetrahedron,
//! whose volume is det[a, b, c]/6, its first moment that times (a + b + c)/4 and its second
//! that times (Σ p pᵀ + (Σ p)(Σ p)ᵀ)/20 over its corners p, about the point.
//!
//! Otherwise each leaf voxel counts the share clamp(½ − φ/h, 0, 1) of its cube, the share a plane at
//! φ from its centre leaves inside; a tile counts whole by the same share of its value, and
//! the background, outside, nothing. The moments are summed about the first leaf's origin,
//! each cube with its own second moment, in voxel coordinates, then carried to the world
//! by the transform: one voxel size along each axis and a translation.

use brodo::hermite::Hermite;
use colino::distance::{cross, dot, length, sub};
use colino::mesh::Mesh;

use crate::contour::{dual_contour, surface_nets};
use crate::error::SdfError;
use crate::sdf::Sdf;

/// A solid's mass properties at unit density: its volume and inertia times a density are
/// its mass and its inertia.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct MassProperties {
    /// The volume, in the SDF's unit cubed.
    pub volume: f64,
    /// The centre of mass, in world coordinates.
    pub centroid: [f64; 3],
    /// The inertia tensor about the centroid, ∫ (|r|² I − r rᵀ) dV: the moments of inertia
    /// on its diagonal, the products of inertia negated off it.
    pub inertia: [[f64; 3]; 3],
}

/// Moments in voxel coordinates about `origin`: the weight, its first moment and its
/// second.
struct Sums {
    origin: [f64; 3],
    weight: f64,
    first: [f64; 3],
    second: [[f64; 3]; 3],
}

impl Sums {
    /// Adds a cube of `edge` voxels centred at `centre`, weighted by `w`, with the cube's own
    /// second moment, edge²/12 of its volume along each axis.
    fn add(&mut self, centre: [f64; 3], edge: f64, w: f64) {
        let volume = w * edge * edge * edge;
        let d = [0, 1, 2].map(|a| centre[a] - self.origin[a]);
        self.weight += volume;
        for (i, (first, row)) in self.first.iter_mut().zip(&mut self.second).enumerate() {
            *first += volume * d[i];
            for (j, x) in row.iter_mut().enumerate() {
                *x += volume * d[i] * d[j];
            }
            if let Some(x) = row.get_mut(i) {
                *x += volume * edge * edge / 12.0;
            }
        }
    }
}

/// A voxel's share inside, a plane at `phi` voxels from its centre: clamp(½ − φ, 0, 1).
fn share(phi: f64) -> f64 {
    (0.5 - phi).clamp(0.0, 1.0)
}

/// The mass properties of the solid `sdf` holds, at unit density: integrated over
/// `hermite`'s Dual Contouring mesh when it is given, taken on the caller's word to be
/// `sdf`'s surface on its lattice, so that sharp edges are kept; summed over `sdf`'s
/// voxels otherwise, each counting the share of its cube a plane at its value leaves
/// inside, which counts a voxel on a convex edge for more than lies inside it. Refused as
/// `Empty` when it holds nothing inside, and as meshing refuses.
pub fn mass_properties(sdf: &Sdf, hermite: Option<&Hermite>) -> Result<MassProperties, SdfError> {
    match hermite {
        Some(set) => integrated(&dual_contour(set, sdf.meta())?),
        None => summed(sdf),
    }
}

/// The mass properties of the closed `mesh`, its triangles counter-clockwise seen from
/// outside, by a signed tetrahedron from its first vertex to each triangle.
fn integrated(mesh: &Mesh) -> Result<MassProperties, SdfError> {
    let origin = mesh.vertices.first().copied().unwrap_or([0.0; 3]);
    let mut sums = Sums { origin, weight: 0.0, first: [0.0; 3], second: [[0.0; 3]; 3] };
    let corner = |i: u32| {
        let p = usize::try_from(i).ok().and_then(|i| mesh.vertices.get(i)).copied();
        sub(p.unwrap_or(origin), origin)
    };
    for t in &mesh.triangles {
        let [a, b, c] = t.map(corner);
        let volume = dot(a, cross(b, c)) / 6.0;
        let s = [0, 1, 2].map(|k| a[k] + b[k] + c[k]);
        sums.weight += volume;
        for (i, (first, row)) in sums.first.iter_mut().zip(&mut sums.second).enumerate() {
            *first += volume * s[i] / 4.0;
            for (j, x) in row.iter_mut().enumerate() {
                let own = a[i] * a[j] + b[i] * b[j] + c[i] * c[j];
                *x += volume * (own + s[i] * s[j]) / 20.0;
            }
        }
    }
    if sums.weight <= 0.0 {
        return Err(SdfError::Empty);
    }
    Ok(in_world(&sums, [0.0; 3], 1.0))
}

/// The mass properties of `sdf`'s voxels, each counting its share inside.
fn summed(sdf: &Sdf) -> Result<MassProperties, SdfError> {
    let h = sdf.voxel_size();
    let (t, field) = (sdf.grid().topology(), sdf.grid().field());
    // About the first leaf's origin, so that the sums stay near the solid.
    let first = t.leaf_numbers().next().map(|n| t.leaf_origin(n)).transpose()?;
    let origin = first.unwrap_or([0; 3]).map(f64::from);
    let mut sums = Sums { origin, weight: 0.0, first: [0.0; 3], second: [[0.0; 3]; 3] };
    for n in t.leaf_numbers() {
        for (v, value) in t.leaf_voxels(n)?.zip(field.leaf(t, n)?) {
            let w = share(f64::from(*value) / h);
            if w > 0.0 {
                sums.add(v.map(|i| f64::from(i) + 0.5), 1.0, w);
            }
        }
    }
    for n in t.tile_numbers() {
        let (level, o) = t.tile(n)?;
        let w = share(f64::from(field.tile(t, n)?) / h);
        if w > 0.0 {
            let e = f64::from(level.edge());
            sums.add(o.map(|i| f64::from(i) + 0.5 * e), e, w);
        }
    }
    if sums.weight <= 0.0 {
        return Err(SdfError::Empty);
    }
    let t = sdf.meta().transform.map(|row| row[3]);
    Ok(in_world(&sums, t, h))
}

/// The moments, in coordinates u, carried to the world by x = h·u + t.
fn in_world(sums: &Sums, t: [f64; 3], h: f64) -> MassProperties {
    let w = sums.weight;
    let mean = sums.first.map(|x| x / w);
    let centroid = [0, 1, 2].map(|i| h * (sums.origin[i] + mean[i]) + t[i]);
    // The covariance about the centroid, in the world: h⁵ of the voxels'.
    let scale = h.powi(5);
    let c =
        [0, 1, 2].map(|i| [0, 1, 2].map(|j| scale * (sums.second[i][j] - w * mean[i] * mean[j])));
    let trace = c[0][0] + c[1][1] + c[2][2];
    let inertia =
        [0, 1, 2].map(|i| [0, 1, 2].map(|j| if i == j { trace - c[i][j] } else { -c[i][j] }));
    MassProperties { volume: w * h.powi(3), centroid, inertia }
}

/// The area of `sdf`'s surface, in its unit squared: of `hermite`'s Dual Contouring mesh
/// when it is given, taken on the caller's word to be `sdf`'s surface on its lattice, of
/// `sdf`'s surface nets mesh otherwise; refused as meshing refuses.
pub fn surface_area(sdf: &Sdf, hermite: Option<&Hermite>) -> Result<f64, SdfError> {
    let mesh = match hermite {
        Some(set) => dual_contour(set, sdf.meta())?,
        None => surface_nets(sdf)?,
    };
    let corner = |i: u32| {
        usize::try_from(i).ok().and_then(|i| mesh.vertices.get(i)).copied().unwrap_or([0.0; 3])
    };
    Ok(mesh
        .triangles
        .iter()
        .map(|t| {
            let [p, q, r] = t.map(corner);
            0.5 * length(cross(sub(q, p), sub(r, p)))
        })
        .sum())
}

#[cfg(test)]
mod tests {
    use super::Sums;

    /// A cube of edge e about its own centre holds ∫ x² dV = e⁵/12 on each axis and nothing
    /// off it: a tile of eight voxels, 341.33…, against 0 were the cube's own part left out.
    #[test]
    fn a_cube_s_second_moment_is_its_own() {
        let e = 8.0_f64;
        let mut sums =
            Sums { origin: [3.0, -2.0, 5.0], weight: 0.0, first: [0.0; 3], second: [[0.0; 3]; 3] };
        sums.add([3.0, -2.0, 5.0], e, 1.0);
        let want = e.powi(5) / 12.0;
        for (i, row) in sums.second.iter().enumerate() {
            for (j, x) in row.iter().enumerate() {
                let w = if i == j { want } else { 0.0 };
                assert!((x - w).abs() <= 1e-12 * want, "({i}, {j}): {x}");
            }
        }
        assert!((sums.weight - e.powi(3)).abs() <= 1e-12 * e.powi(3), "{}", sums.weight);
    }
}
