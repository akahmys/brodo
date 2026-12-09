//! An SDF's zero set as a triangle mesh, by surface nets (ARCHITECTURE.md §8.3, ADR-0064),
//! and Hermite data's surface by Dual Contouring (`dual_contour`, §8.5).
//!
//! The cells are those between eight voxel centres. A cell where φ changes sign has one
//! vertex, the mean of the points where φ, interpolated linearly, crosses zero on its
//! edges. An edge between two voxel centres where φ changes sign makes a quad of the four
//! cells around it, two triangles, counter-clockwise seen from outside (φ ≥ 0).
//!
//! Only edges whose lower voxel lies in a leaf are looked at: by the SDF convention a tile
//! lies at least the band deep, a cell's corners are at most √3 voxels apart, and φ changes
//! no faster than the distance, so φ keeps its sign over any cell a tile or the background
//! touches.

use std::collections::BTreeMap;

use brodo::accessor::ValueAccessor;
use brodo::tree::Coord;
use colino::mesh::Mesh;

pub use crate::dual::dual_contour;
use crate::error::SdfError;
use crate::sdf::Sdf;

/// The unit steps along x, y and z.
const AXES: [Coord; 3] = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];

/// A cell's twelve edges, as pairs of its corners numbered x + 2y + 4z.
const EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

/// The rows of the affine map from voxel corners to world coordinates.
type Transform = [[f64; 4]; 3];

/// The zero set of `sdf` as a triangle mesh by surface nets, in world coordinates and the
/// metadata's unit, its triangles counter-clockwise seen from outside. A sign change only
/// between values outside leaves is not found. Refused as `MeshTooLarge` when the vertices
/// outgrow `u32` indices or a cell lies past brodo's coordinates.
pub fn surface_nets(sdf: &Sdf) -> Result<Mesh, SdfError> {
    let t = sdf.grid().topology();
    let values = ValueAccessor::new(t, sdf.grid().field())?;
    let transform = &sdf.meta().transform;
    let mut nets = Nets {
        transform,
        values,
        cells: BTreeMap::new(),
        vertices: Vec::new(),
        triangles: Vec::new(),
    };
    for n in t.leaf_numbers() {
        for v in t.leaf_voxels(n)? {
            for axis in AXES {
                nets.edge(v, axis)?;
            }
        }
    }
    Ok(Mesh::new(nets.vertices, nets.triangles).with_unit(Some(sdf.meta().unit.clone())))
}

/// The mesh as it is built, and the vertex of each cell already met.
struct Nets<'a> {
    transform: &'a Transform,
    values: ValueAccessor<'a, f32>,
    cells: BTreeMap<Coord, u32>,
    vertices: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
}

impl Nets<'_> {
    fn value(&mut self, v: Coord) -> f64 {
        f64::from(self.values.get(v))
    }

    /// The quad of the edge from voxel `v` along `axis`, if φ changes sign on it.
    fn edge(&mut self, v: Coord, axis: Coord) -> Result<(), SdfError> {
        let (a, b) = (self.value(v), self.value(step(v, axis)?));
        if (a < 0.0) == (b < 0.0) {
            return Ok(());
        }
        // The two axes across the edge, p then q, so that p × q is the edge's direction:
        // the cells around it in this order face +axis.
        let p = [axis[2], axis[0], axis[1]];
        let q = [axis[1], axis[2], axis[0]];
        let mut quad = [0; 4];
        for (index, (dp, dq)) in quad.iter_mut().zip([(-1, -1), (0, -1), (0, 0), (-1, 0)]) {
            let offset = [0, 1, 2].map(|k| dp * p[k] + dq * q[k]);
            *index = self.vertex(step(v, offset)?)?;
        }
        if b < 0.0 {
            // Inside at the far end: the outside lies towards −axis.
            quad.reverse();
        }
        let [q0, q1, q2, q3] = quad;
        self.triangles.push([q0, q1, q2]);
        self.triangles.push([q0, q2, q3]);
        Ok(())
    }

    /// The vertex of the cell whose lowest corner is voxel `cell`, made when first met.
    fn vertex(&mut self, cell: Coord) -> Result<u32, SdfError> {
        if let Some(index) = self.cells.get(&cell) {
            return Ok(*index);
        }
        let mut values = [0.0; 8];
        for (k, value) in values.iter_mut().enumerate() {
            *value = self.value(step(cell, corner(k).map(|c| i32::from(c > 0.0)))?);
        }
        let (mut sum, mut crossings) = ([0.0; 3], 0_u32);
        for (i, j) in EDGES {
            let (Some(&a), Some(&b)) = (values.get(i), values.get(j)) else { continue };
            if (a < 0.0) == (b < 0.0) {
                continue;
            }
            let t = a / (a - b);
            for ((s, u), w) in sum.iter_mut().zip(corner(i)).zip(corner(j)) {
                *s += u + t * (w - u);
            }
            crossings += 1;
        }
        let n = f64::from(crossings.max(1));
        let index: [f64; 3] = [0, 1, 2].map(|k| f64::from(cell[k]) + sum[k] / n);
        let next = u32::try_from(self.vertices.len()).map_err(|_| SdfError::MeshTooLarge)?;
        self.vertices.push(world(self.transform, index));
        self.cells.insert(cell, next);
        Ok(next)
    }
}

/// Corner `k` of a cell, numbered x + 2y + 4z, as offsets 0 or 1.
fn corner(k: usize) -> [f64; 3] {
    [k & 1, k >> 1 & 1, k >> 2 & 1].map(|bit| if bit == 0 { 0.0 } else { 1.0 })
}

/// Voxel `v` moved by `offset`, if brodo's coordinates hold it.
fn step(v: Coord, offset: Coord) -> Result<Coord, SdfError> {
    let mut out = v;
    for (c, d) in out.iter_mut().zip(offset) {
        *c = c.checked_add(d).ok_or(SdfError::MeshTooLarge)?;
    }
    Ok(out)
}

/// A point in voxel indices, voxel `i`'s sample at `i`, in world coordinates: the image
/// under the transform, which takes a voxel's corner, of the point moved by ½ (the SDF
/// convention's centre).
fn world(transform: &Transform, index: [f64; 3]) -> [f64; 3] {
    let [x, y, z] = index.map(|i| i + 0.5);
    transform.map(|[a, b, c, t]| a * x + b * y + c * z + t)
}
