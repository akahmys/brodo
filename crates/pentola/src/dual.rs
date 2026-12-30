//! Hermite data's surface as a triangle mesh by Dual Contouring (ARCHITECTURE.md §8.5,
//! ADR-0064; Ju et al. 2002).
//!
//! The work is done in lattice indices, point v at index v, and the mesh mapped to world
//! coordinates by the transform at the end; the transform being one voxel size along each
//! axis and a translation, distances scale and normals keep their direction.
//!
//! Each dual cell `[c, c + 1]³` around a crossed edge solves the 3×3 quadratic error
//! function of its crossings' planes about their mass point, by a Jacobi eigendecomposition
//! that drops each direction whose eigenvalue is below `EIGEN_THRESHOLD` of the largest (a
//! singular value below 0.1 of the largest, as Ju et al. truncate). A vertex whose planes
//! it meets within `RELAXED_RMS`, root mean square, stays up to `RELAXED_LIMIT` outside its
//! cell, so that a sharp corner the lattice does not hold is kept; any other is clamped to
//! its cell. Each crossed edge's four cells make a quad, split and repaired in `repair`, its
//! crossing's group given to both its triangles; without the repair the vertices stay where
//! they were solved, each quad split on the diagonal from its first cell (`unrepaired`).

use brodo::field::Field;
use brodo::hermite::{Crossing, Crossings, Hermite};
use brodo::meta::GridMeta;
use brodo::topology::Topology;
use brodo::tree::{Axis, Coord};
use colino::distance::dot;
use colino::mesh::Mesh;

use crate::error::SdfError;
use crate::repair::{repaired, triangles_of, unrepaired};
use crate::sdf::{voxel_size, world};

mod levels;

pub use levels::dual_contour_levels;

/// The eigenvalue threshold relative to the largest eigenvalue, 0.1², a singular value of
/// 0.1.
const EIGEN_THRESHOLD: f64 = 1e-2;
/// How far past its cell `[0, 1]³` a vertex meeting its planes may sit, in voxels.
const RELAXED_LIMIT: f64 = 0.5;
/// The root mean square distance to its planes, in voxels, within which a vertex may sit
/// outside its cell.
const RELAXED_RMS: f64 = 1e-3;
/// The most Jacobi sweeps of the 3×3 symmetric eigensolver.
const JACOBI_SWEEPS: usize = 30;
/// The off-diagonal size at which the sweeps stop.
const JACOBI_TOL: f64 = 1e-15;

/// A crossing's place and unit normal, in lattice indices.
type Sample = ([f64; 3], [f64; 3]);
/// The four cells around a crossed edge, counter-clockwise seen from outside.
type Quad = [Coord; 4];

/// A crossed edge: its lower end, its axis, whether that end is inside, and its crossing.
#[derive(Debug, Clone, Copy)]
struct Crossed {
    v: Coord,
    axis: u8,
    inside: bool,
    crossing: Crossing,
}

impl Crossed {
    /// The four cells around it.
    fn around(&self) -> Result<Quad, SdfError> {
        quad(self.v, usize::from(self.axis), self.inside)
    }

    /// Its crossing's place, relative to `cell`'s lowest corner, and normal, in voxels of the
    /// cell's level, `scale` of which are one of the edge's.
    fn sample(&self, cell: Coord, scale: f64) -> Sample {
        let mut place = [0, 1, 2].map(|k| f64::from(self.v[k]) * scale - f64::from(cell[k]));
        if let Some(p) = place.get_mut(usize::from(self.axis)) {
            *p += f64::from(self.crossing.fraction) * scale;
        }
        (place, self.crossing.normal.map(f64::from))
    }
}

/// Dual Contouring's settings: whether its mesh is repaired.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Options {
    repair: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { repair: true }
    }
}

impl Options {
    /// The default settings: the mesh repaired.
    pub fn new() -> Options {
        Options::default()
    }

    /// The mesh repaired, for one with few triangles that cross, or not, for one whose
    /// vertices lie where the crossings' planes put them, to measure distances from.
    #[must_use]
    pub fn with_repair(self, repair: bool) -> Options {
        Options { repair }
    }
}

/// The surface of the Hermite data `set`, on the lattice `meta`'s transform gives, as a
/// closed triangle mesh by Dual Contouring with its repair, in world coordinates and the
/// metadata's unit, its triangles counter-clockwise seen from outside.
///
/// Each cell around a crossed edge has one vertex, where the planes of its crossings meet
/// best, so that a sharp edge or corner their normals describe is kept; each crossed edge
/// gives two triangles, split on the diagonal whose triangles' normals agree better. A
/// vertex of a triangle with no area, or of two triangles that cross, is moved towards its
/// cell's mass point, the mean of its crossings, a bounded number of times. Where a vertex
/// lies in or near its cell, how far the repair moves it, and that no two triangles are
/// left crossing are not promised. A cell the surface passes through twice has one vertex,
/// so the mesh, closed, need not be a manifold there.
///
/// Both triangles of a crossed edge are in its crossing's group, and the mesh has the set's
/// group names; when every crossing is in group 0, it has neither groups nor names.
///
/// Refused as `Meta` when [`GridMeta::check`] refuses the metadata, as `Transform` when
/// the transform is not one positive, finite voxel size along each axis and a finite
/// translation, and as `MeshTooLarge` when the vertices outgrow `u32` indices. The
/// metadata's `extra` is not read.
pub fn dual_contour(set: &Hermite, meta: &GridMeta) -> Result<Mesh, SdfError> {
    dual_contour_with(set, meta, &Options::new())
}

/// The surface of the Hermite data `set` as [`dual_contour`] gives it, by `options`.
///
/// Without the repair, no vertex is moved from where the planes of its cell's crossings
/// meet best, and each crossed edge's two triangles are split without regard to their
/// normals, on which diagonal not promised. Triangles that cross, or have no area, are left
/// as they are: a mesh to measure distances from, where the repair would move the surface
/// off the planes, rather than one to make a part from. Refused as [`dual_contour`] is.
pub fn dual_contour_with(
    set: &Hermite,
    meta: &GridMeta,
    options: &Options,
) -> Result<Mesh, SdfError> {
    meta.check()?;
    voxel_size(meta)?;
    Ok(finish(cells(set)?, meta, options, set.group_names()))
}

/// The mesh of `cells`, repaired or not, in world coordinates, with its groups.
fn finish(cells: Cells, meta: &GridMeta, options: &Options, names: &[String]) -> Mesh {
    let Cells { vertices, mass, quads, groups, sizes } = cells;
    let mesh = if options.repair {
        repaired(vertices, &mass, &quads, &sizes)
    } else {
        drop(mass);
        unrepaired(vertices, &quads)
    };
    let vertices = mesh.vertices.into_iter().map(|p| world(&meta.transform, p)).collect();
    let mesh = Mesh::new(vertices, mesh.triangles).with_unit(Some(meta.unit.clone()));
    if groups.iter().all(|&g| g == 0) {
        return mesh;
    }
    // `repaired` and `unrepaired` give each quad's triangles together, in the quads' order.
    let sides = quads.iter().map(triangles_of);
    let groups = groups.into_iter().zip(sides).flat_map(|(g, n)| std::iter::repeat_n(g, n));
    mesh.with_groups(groups.collect(), names.to_vec())
}

/// The dual cells of Hermite data in lattice indices: each cell's vertex and its
/// crossings' mass point, in the cells' order, and each crossed edge's quad of them, a
/// triangle's last corner given twice, and its crossing's group.
struct Cells {
    vertices: Vec<[f64; 3]>,
    mass: Vec<[f64; 3]>,
    quads: Vec<[u32; 4]>,
    groups: Vec<u32>,
    /// Each quad's coarsest cell's level; empty, all on level 0.
    sizes: Vec<u32>,
}

/// The dual cells of `set`.
///
/// Each crossed edge is listed once, and each of its cells with the edge's number, sorted, so
/// that a cell's edges come together, in the edges' order.
fn cells(set: &Hermite) -> Result<Cells, SdfError> {
    let edges = crossed(set.topology(), set.signs(), set.crossings())?;
    let mut around: Vec<(Coord, u32)> = Vec::with_capacity(edges.len().saturating_mul(4));
    for (edge, n) in edges.iter().zip(0..) {
        around.extend(edge.around()?.map(|cell| (cell, n)));
    }
    around.sort_unstable();
    let count = around.chunk_by(|a, b| a.0 == b.0).count();
    let mut vertices = Vec::with_capacity(count);
    let mut mass = Vec::with_capacity(count);
    let mut quads = vec![[0; 4]; edges.len()];
    let mut samples = Vec::new();
    for mine in around.chunk_by(|a, b| a.0 == b.0) {
        let index = u32::try_from(vertices.len()).map_err(|_| SdfError::MeshTooLarge)?;
        samples.clear();
        for &(cell, n) in mine {
            let n = usize::try_from(n).unwrap_or(usize::MAX);
            let (Some(edge), Some(quad)) = (edges.get(n), quads.get_mut(n)) else { continue };
            samples.push(edge.sample(cell, 1.0));
            for (corner, at) in quad.iter_mut().zip(edge.around()?) {
                if at == cell {
                    *corner = index;
                }
            }
        }
        let Some(&(cell, _)) = mine.first() else { continue };
        let (m, u) = solve(&samples);
        let at = |p: [f64; 3]| [0, 1, 2].map(|k| f64::from(cell[k]) + p[k]);
        mass.push(at(m));
        vertices.push(at(u));
    }
    let groups = edges.iter().map(|e| e.crossing.group).collect();
    Ok(Cells { vertices, mass, quads, groups, sizes: Vec::new() })
}

/// The crossed edges of a set's topology, signs and crossings, by leaf, axis and place; more
/// than a `u32` numbers refused.
fn crossed(
    t: &Topology,
    signs: &Field<u8>,
    crossings: &Crossings,
) -> Result<Vec<Crossed>, SdfError> {
    u32::try_from(crossings.len()).map_err(|_| SdfError::MeshTooLarge)?;
    let mut out = Vec::with_capacity(crossings.len());
    for n in t.leaf_numbers() {
        let signs = signs.leaf(t, n)?;
        for (a, axis) in Axis::ALL.into_iter().zip(0..) {
            for (i, v) in t.leaf_voxels(n)?.enumerate() {
                let Some(crossing) = crossings.get(n, a, i) else { continue };
                out.push(Crossed { v, axis, inside: signs.get(i) == Some(&1), crossing });
            }
        }
    }
    Ok(out)
}

/// The four cells around the edge from point `v` along `axis`, by their lowest corners,
/// counter-clockwise seen from outside: towards +axis when `v` is inside.
///
/// A crossed edge has an inside end, whose coordinates brodo's check of a set keeps above
/// `i32::MIN`, and the cells lie one below it only across the edge, so none lies past
/// brodo's coordinates; one would be refused as `MeshTooLarge`.
fn quad(v: Coord, axis: usize, inside: bool) -> Result<Quad, SdfError> {
    let less = |k: usize| v[k].checked_sub(1).ok_or(SdfError::MeshTooLarge);
    let [x, y, z] = v;
    let mut quad = match axis {
        0 => {
            let (y1, z1) = (less(1)?, less(2)?);
            [[x, y1, z1], [x, y, z1], [x, y, z], [x, y1, z]]
        }
        1 => {
            let (x1, z1) = (less(0)?, less(2)?);
            [[x1, y, z1], [x1, y, z], [x, y, z], [x, y, z1]]
        }
        _ => {
            let (x1, y1) = (less(0)?, less(1)?);
            [[x1, y1, z], [x, y1, z], [x, y, z], [x1, y, z]]
        }
    };
    if !inside {
        quad.reverse();
    }
    Ok(quad)
}

/// A cell's crossings' mass point and its vertex, relative to its lowest corner.
fn solve(samples: &[Sample]) -> ([f64; 3], [f64; 3]) {
    let mass = mass_point(samples);
    let (a, b) = normal_equations(mass, samples);
    let (values, vectors) = jacobi(a);
    let largest = values[0].max(values[1]).max(values[2]);
    let mut x = [0.0; 3];
    if largest > 0.0 {
        for (j, &value) in values.iter().enumerate() {
            if value > EIGEN_THRESHOLD * largest {
                let e = vectors.map(|row| row[j]);
                let coefficient = dot(e, b) / value;
                for (xk, ek) in x.iter_mut().zip(e) {
                    *xk += coefficient * ek;
                }
            }
        }
    }
    let u = [0, 1, 2].map(|k| mass[k] + x[k]);
    let near = u.iter().all(|c| (-RELAXED_LIMIT..=1.0 + RELAXED_LIMIT).contains(c))
        && rms(u, samples) <= RELAXED_RMS;
    (mass, if near { u } else { u.map(|c| c.clamp(0.0, 1.0)) })
}

/// The mean of the samples' places.
fn mass_point(samples: &[Sample]) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for (place, _) in samples {
        for (s, p) in sum.iter_mut().zip(place) {
            *s += p;
        }
    }
    let k = samples.len() as f64;
    if k > 0.0 { sum.map(|s| s / k) } else { [0.5; 3] }
}

/// The normal equations `A x = b` of the planes' squared distances, about `mass`.
fn normal_equations(mass: [f64; 3], samples: &[Sample]) -> ([[f64; 3]; 3], [f64; 3]) {
    let mut a = [[0.0; 3]; 3];
    let mut b = [0.0; 3];
    for &(place, n) in samples {
        let d = dot(n, [0, 1, 2].map(|k| place[k] - mass[k]));
        for r in 0..3 {
            b[r] += d * n[r];
            for c in 0..3 {
                a[r][c] += n[r] * n[c];
            }
        }
    }
    (a, b)
}

/// The root mean square distance from `u` to the samples' planes.
fn rms(u: [f64; 3], samples: &[Sample]) -> f64 {
    let mut sum = 0.0;
    for &(place, n) in samples {
        let r = dot(n, [0, 1, 2].map(|k| u[k] - place[k]));
        sum += r * r;
    }
    let k = samples.len() as f64;
    if k > 0.0 { (sum / k).sqrt() } else { 0.0 }
}

/// The eigenvalues of a symmetric 3×3 matrix and its eigenvectors, eigenvector `j` in
/// column `j`, by Jacobi rotations of its largest off-diagonal entry.
fn jacobi(mut a: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..JACOBI_SWEEPS {
        let (mut p, mut q, mut largest) = (0, 1, a[0][1].abs());
        for (i, j) in [(0, 2), (1, 2)] {
            if a[i][j].abs() > largest {
                (p, q, largest) = (i, j, a[i][j].abs());
            }
        }
        if largest < JACOBI_TOL {
            break;
        }
        rotate(&mut a, &mut v, p, q);
    }
    ([a[0][0], a[1][1], a[2][2]], v)
}

/// One Jacobi rotation, making `a[p][q]` zero.
fn rotate(a: &mut [[f64; 3]; 3], v: &mut [[f64; 3]; 3], p: usize, q: usize) {
    let (app, aqq, apq) = (a[p][p], a[q][q], a[p][q]);
    let tau = (aqq - app) / (2.0 * apq);
    let t = if tau >= 0.0 {
        1.0 / (tau + (1.0 + tau * tau).sqrt())
    } else {
        -1.0 / (-tau + (1.0 + tau * tau).sqrt())
    };
    let c = 1.0 / (1.0 + t * t).sqrt();
    let s = t * c;
    a[p][p] = app - t * apq;
    a[q][q] = aqq + t * apq;
    a[p][q] = 0.0;
    a[q][p] = 0.0;
    for r in 0..3 {
        if r != p && r != q {
            let (arp, arq) = (a[r][p], a[r][q]);
            a[r][p] = c * arp - s * arq;
            a[p][r] = a[r][p];
            a[r][q] = s * arp + c * arq;
            a[q][r] = a[r][q];
        }
        let (vrp, vrq) = (v[r][p], v[r][q]);
        v[r][p] = c * vrp - s * vrq;
        v[r][q] = s * vrp + c * vrq;
    }
}
