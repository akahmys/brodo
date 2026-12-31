//! The surface of Hermite data on levels (ARCHITECTURE.md §8.5, ADR-0068), by Dual
//! Contouring's rule for octrees (Ju et al. 2002, §3.2).
//!
//! The cells in use are those of each level that lie in its region and are not refined. A
//! crossed edge is in use when a cell of its own level holds it and no finer one does; the
//! cells round it are then its level's or coarser, one coarse cell taking two of the four
//! places where the edge lies in its face, so that its polygon has three corners or four.
//! What bounds a polygon between two cells is a face of the finer one, whose crossed edges
//! both cells' sides see alike, so the polygons close.
//!
//! A cell's vertex is placed by the crossings of its own twelve edges, which a level keeps
//! under finer leaves too, and by the finer ones on its faces only where it has none. The
//! places are worked out in level 0's lattice indices.

use brodo::error::{HermiteError, LevelsError};
use brodo::field::Field;
use brodo::hermite::{Crossing, Crossings, HermiteLevels};
use brodo::levels::{Levels, coarser, octant};
use brodo::meta::GridMeta;
use brodo::topology::{Location, Topology};
use brodo::tree::{Axis, Coord};
use colino::mesh::Mesh;

use super::{Cells, Crossed, Options, Quad, Sample, crossed, finish, solve};
use crate::error::SdfError;
use crate::sdf::voxel_size;

/// A leaf's edge, as a mask of the coordinates within it.
const IN_LEAF: i32 = 7;

/// A cell of a level, by its lowest corner.
type Cell = (u32, Coord);

/// The surface of the Hermite data on levels `set`, on level 0's lattice as `meta`'s
/// transform gives it, as one closed triangle mesh by Dual Contouring, in world coordinates
/// and the metadata's unit, its triangles counter-clockwise seen from outside.
///
/// Each place is meshed at the finest level that covers it, and the levels are joined without
/// a gap, however many levels lie between two places side by side. A set of one level gives
/// the mesh [`super::dual_contour_with`] gives of it, bit by bit.
///
/// A cell beside finer ones has its vertex by the crossings of its own edges, or by the finer
/// ones where it has none, and is otherwise as [`super::dual_contour_with`] describes, with
/// or without the repair `options` ask for. What that does not promise is not promised here
/// either; nor, where a region ends, is the mesh a manifold or free of folds, or near both
/// walls of a gap narrower than a voxel. An edge gives one triangle where one coarse cell
/// lies on two of its sides, and two elsewhere, each in its crossing's group.
///
/// `meta` is level 0's, a finer level's voxels half the size at each step. Refused as
/// [`super::dual_contour_with`] is, and as `MeshTooLarge` too where the surface leaves a
/// refined region at the end of brodo's coordinates, which the finer level cannot follow.
pub fn dual_contour_levels(
    set: &HermiteLevels,
    meta: &GridMeta,
    options: &Options,
) -> Result<Mesh, SdfError> {
    meta.check()?;
    voxel_size(meta)?;
    Ok(finish(cells(set)?, meta, options, set.group_names()))
}

/// Which cell of a set's levels is in use at a place.
struct Places<'a> {
    levels: &'a Levels,
}

impl Places<'_> {
    /// Whether voxel `v` of level `level` is refined.
    fn refined(&self, level: usize, v: Coord) -> Result<bool, SdfError> {
        Ok(match self.levels.topology(level).map_err(unknown)?.locate(v) {
            Location::Leaf(n) => {
                self.levels.refined(level, n).map_err(unknown)? >> octant(v) & 1 == 1
            }
            Location::Tile(..) | Location::Background => false,
        })
    }

    /// Whether level `level` covers its voxel `v`: the voxel above is refined.
    fn covered(&self, level: usize, v: Coord) -> Result<bool, SdfError> {
        level.checked_sub(1).map_or(Ok(true), |above| self.refined(above, coarser(v, 1)))
    }

    /// The level whose cell is in use over voxel `v` of level `level`; none where finer ones
    /// are.
    fn over(&self, level: usize, v: Coord) -> Result<Option<usize>, SdfError> {
        if self.covered(level, v)? {
            return Ok((!self.refined(level, v)?).then_some(level));
        }
        for up in (1..level).rev() {
            if self.covered(up, coarser(v, level - up))? {
                return Ok(Some(up));
            }
        }
        Ok(Some(0))
    }
}

/// A crossed edge in use, its level, and that of the cell on each of its four sides, in the
/// order `Crossed::around` gives them.
struct Used {
    edge: Crossed,
    level: usize,
    over: [usize; 4],
}

impl Used {
    /// The cells on its four sides, a coarse one on two of them given twice.
    fn around(&self) -> Result<[Cell; 4], SdfError> {
        let mut out = [(0, [0; 3]); 4];
        for ((cell, at), &up) in out.iter_mut().zip(self.edge.around()?).zip(&self.over) {
            *cell = (number(up)?, coarser(at, self.level.saturating_sub(up)));
        }
        Ok(out)
    }

    /// Its coarsest cell's level.
    fn coarsest(&self) -> Result<u32, SdfError> {
        number(self.over.iter().copied().min().unwrap_or(0))
    }
}

/// `n` as an index of the mesh.
fn number(n: usize) -> Result<u32, SdfError> {
    u32::try_from(n).map_err(|_| SdfError::MeshTooLarge)
}

/// The crossed edges in use of every level, coarsest first, each level's by leaf, axis and
/// place.
fn used(set: &HermiteLevels) -> Result<Vec<Used>, SdfError> {
    let places = Places { levels: set.levels() };
    let mut out = Vec::new();
    for level in 0..set.levels().count() {
        let (t, signs, crossings) = part(set, level)?;
        for edge in crossed(t, signs, crossings)? {
            if let Some(over) = sides(&places, level, &edge)? {
                out.push(Used { edge, level, over });
            }
        }
    }
    number(out.len())?;
    Ok(out)
}

/// The levels of the cells on `edge`'s four sides, if it is in use.
///
/// An edge a finer cell holds is left to the finer level, whose own edges lie at twice its
/// coordinates; past the range of coordinates there are none, and the surface would be open.
fn sides(places: &Places, level: usize, edge: &Crossed) -> Result<Option<[usize; 4]>, SdfError> {
    let around: Quad = edge.around()?;
    // Away from its leaf's lower faces, all four lie in one octant.
    let one = around.iter().all(|c| {
        c.map(|x| x & !IN_LEAF) == edge.v.map(|x| x & !IN_LEAF) && octant(*c) == octant(edge.v)
    });
    let mut over = [0; 4];
    let mut last = None;
    for (out, cell) in over.iter_mut().zip(around) {
        let found = match last {
            Some(up) if one => Some(up),
            _ => places.over(level, cell)?,
        };
        let Some(up) = found else {
            let held = edge.v.iter().all(|x| x.checked_mul(2).is_some());
            return if held { Ok(None) } else { Err(SdfError::MeshTooLarge) };
        };
        *out = up;
        last = Some(up);
    }
    Ok(over.contains(&level).then_some(over))
}

/// A level's topology, signs and crossings.
type Part<'a> = (&'a Topology, &'a Field<u8>, &'a Crossings);

/// The error of a lookup by a level or leaf the set has, which brodo never refuses.
fn unknown(_: LevelsError) -> SdfError {
    SdfError::Hermite
}

/// Level `level`'s topology, signs and crossings.
fn part(set: &HermiteLevels, level: usize) -> Result<Part<'_>, SdfError> {
    let of = |_: HermiteError| SdfError::Hermite;
    let t = set.levels().topology(level).map_err(unknown)?;
    Ok((t, set.signs(level).map_err(of)?, set.crossings(level).map_err(of)?))
}

/// The cells in use around the crossed edges of `set`, in level 0's lattice indices, as
/// `super::cells` gives a set alone's.
fn cells(set: &HermiteLevels) -> Result<Cells, SdfError> {
    let edges = used(set)?;
    let scales: Vec<f64> =
        std::iter::successors(Some(1.0), |h| Some(h * 0.5)).take(set.levels().count()).collect();
    let mut around: Vec<(Cell, u32)> = Vec::with_capacity(edges.len().saturating_mul(4));
    for (edge, n) in edges.iter().zip(0..) {
        let mut mine = edge.around()?;
        mine.sort_unstable();
        for (k, cell) in mine.iter().enumerate() {
            if k == 0 || mine.get(k - 1) != Some(cell) {
                around.push((*cell, n));
            }
        }
    }
    around.sort_unstable();
    let count = around.chunk_by(|a, b| a.0 == b.0).count();
    let mut out = Cells {
        vertices: Vec::with_capacity(count),
        mass: Vec::with_capacity(count),
        quads: vec![[0; 4]; edges.len()],
        groups: edges.iter().map(|e| e.edge.crossing.group).collect(),
        sizes: edges.iter().map(Used::coarsest).collect::<Result<_, _>>()?,
    };
    for mine in around.chunk_by(|a, b| a.0 == b.0) {
        let Some(&(cell, _)) = mine.first() else { continue };
        let index = number(out.vertices.len())?;
        for &(_, n) in mine {
            let n = usize::try_from(n).unwrap_or(usize::MAX);
            let (Some(edge), Some(quad)) = (edges.get(n), out.quads.get_mut(n)) else { continue };
            for (corner, at) in quad.iter_mut().zip(edge.around()?) {
                if at == cell {
                    *corner = index;
                }
            }
        }
        let numbers = mine.iter().filter_map(|m| usize::try_from(m.1).ok());
        let samples = samples(set, cell, numbers.filter_map(|n| edges.get(n)), &scales)?;
        let (m, u) = solve(&samples);
        let h = scale(&scales, usize::try_from(cell.0).unwrap_or(usize::MAX));
        let at = |p: [f64; 3]| [0, 1, 2].map(|k| (f64::from(cell.1[k]) + p[k]) * h);
        out.mass.push(at(m));
        out.vertices.push(at(u));
    }
    for quad in &mut out.quads {
        *quad = three_last(*quad);
    }
    Ok(out)
}

/// The size of a voxel `steps` levels down, in voxels.
fn scale(scales: &[f64], steps: usize) -> f64 {
    scales.get(steps).copied().unwrap_or(0.0)
}

/// What places `cell`'s vertex: the crossings of the edges in use around it, `edges`, or
/// beside finer cells those of its own twelve edges, if any is crossed.
fn samples<'a>(
    set: &HermiteLevels,
    cell: Cell,
    edges: impl Iterator<Item = &'a Used>,
    scales: &[f64],
) -> Result<Vec<Sample>, SdfError> {
    let level = usize::try_from(cell.0).unwrap_or(usize::MAX);
    let mut beside = false;
    let mut out = Vec::with_capacity(12);
    for e in edges {
        beside |= e.level != level;
        out.push(e.edge.sample(cell.1, scale(scales, e.level.saturating_sub(level))));
    }
    if beside {
        let own = own(set, level, cell.1)?;
        if !own.is_empty() {
            return Ok(own);
        }
    }
    Ok(out)
}

/// The crossings of the twelve edges of cell `cell` of level `level`.
fn own(set: &HermiteLevels, level: usize, cell: Coord) -> Result<Vec<Sample>, SdfError> {
    let (t, _, crossings) = part(set, level)?;
    let mut out = Vec::new();
    for (a, axis) in Axis::ALL.into_iter().enumerate() {
        for k in 0..4 {
            let mut v = Some(cell);
            for (across, bit) in [((a + 1) % 3, k & 1), ((a + 2) % 3, k >> 1)] {
                v = v.and_then(|mut v| {
                    let c = v.get_mut(across)?;
                    *c = c.checked_add(bit)?;
                    Some(v)
                });
            }
            let Some(v) = v else { continue };
            let Location::Leaf(n) = t.locate(v) else { continue };
            if let Some(crossing) = crossings.get(n, axis, place(v)) {
                out.push(on(v, a, crossing).sample(cell, 1.0));
            }
        }
    }
    Ok(out)
}

/// The edge from `v` along `axis` with its crossing, for its place alone.
fn on(v: Coord, axis: usize, crossing: Crossing) -> Crossed {
    Crossed { v, axis: u8::try_from(axis).unwrap_or(0), inside: false, crossing }
}

/// The place of voxel `v` in its leaf, x fastest.
fn place(v: Coord) -> usize {
    let [x, y, z] = v.map(|c| usize::try_from(c & IN_LEAF).unwrap_or(0));
    x + 8 * y + 64 * z
}

/// `quad` with a corner given twice, one cell on two sides next to each other, moved to its
/// end, as `repair` takes a triangle.
fn three_last(quad: [u32; 4]) -> [u32; 4] {
    let [a, b, c, d] = quad;
    if a == b {
        [c, d, a, a]
    } else if b == c {
        [d, a, b, b]
    } else if d == a {
        [b, c, d, d]
    } else {
        quad
    }
}
