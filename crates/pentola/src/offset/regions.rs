//! The leaf-sized regions an offset or a shell makes leaves, and those its band leaves
//! (ARCHITECTURE.md §8.6, ADR-0064).

use std::cmp::Ordering;
use std::collections::BTreeSet;

use brodo::grid::Grid;
use brodo::topology::{Location, Topology};
use brodo::tree::Coord;

use crate::coords::{LEAF_EDGE, coord};
use crate::edit::{Edit, apply};
use crate::error::SdfError;

/// Every leaf holding no voxel within the band made a tile inside where all of its values
/// are below zero, or left to the background where all are above.
pub(super) fn prune(grid: &mut Grid<f32>, band: f64) -> Result<(), SdfError> {
    let t = grid.topology();
    let (mut edits, mut tiles) = (Vec::new(), Vec::new());
    for n in t.leaf_numbers() {
        let values = grid.field().leaf(t, n)?;
        if values.iter().any(|v| f64::from(*v).abs() < band) {
            continue;
        }
        let o = t.leaf_origin(n)?;
        if values.iter().all(|v| *v < 0.0) {
            edits.push(Edit::Deactivate(o));
            tiles.push(o);
        } else if values.iter().all(|v| *v > 0.0) {
            edits.push(Edit::Deactivate(o));
        }
    }
    edits.extend(tiles.iter().map(|o| Edit::AddTile(*o)));
    grid.edit(|e| apply(e, &edits))?;
    let inside = -grid.field().background();
    for o in tiles {
        if let Location::Tile(n, _) = grid.topology().locate(o) {
            grid.set_tile(n, inside)?;
        }
    }
    Ok(())
}

/// How many leaf edges from the leaves the regions wanted lie at most, or nothing past
/// brodo's coordinates, for values needed within `reach` of the surface, in the unit of the
/// voxel size `h`.
///
/// A voxel needing a value lies within `reach` of the surface, which lies within a voxel's
/// diagonal, √3, of a leaf's voxel centres, so within `reach` + √3 of them; the region k leaf
/// edges away lies 8k − 7 voxels from them, so those to ⌊(reach + √3 + 7) / 8⌋ leaf edges are
/// the ones wanted.
fn rings(reach: f64, h: f64) -> Option<i64> {
    let cells = ((reach / h + 3.0_f64.sqrt() + 7.0) / 8.0).floor();
    if cells.partial_cmp(&(f64::from(i32::MAX) / 8.0)) != Some(Ordering::Less) {
        return None;
    }
    #[expect(clippy::cast_possible_truncation, reason = "a positive value checked to fit an i32")]
    let k = cells as i64;
    Some(k)
}

/// The origins of the 26 regions around the one at `o`, those past brodo's coordinates left
/// out: a multiple of a leaf's edge that fits an `i32` does with all of its region's voxels.
fn neighbours(o: Coord) -> impl Iterator<Item = Coord> {
    STEPS
        .iter()
        .filter_map(move |step| coord([0, 1, 2].map(|a| i64::from(o[a]) + step[a] * LEAF_EDGE)))
}

/// The edits that make a leaf of every leaf-sized region within `reach` of a leaf, in the
/// unit of the voxel size `h`: of the background's when `outwards`, of the tiles' otherwise.
///
/// The regions are found outwards from the leaves, a step of a leaf's edge along any of the
/// 26 directions at a time, through regions of the kind made alone: each region looked at
/// is one made or a neighbour of one, so that the work follows the regions made, which
/// `max_regions` bounds, not the leaves times the reach's cube. A region the leaves reach
/// only across the other kind is not made; where leaves part the tiles from the
/// background, as in an SDF, there is none.
pub(super) fn grown(
    t: &Topology,
    reach: f64,
    h: f64,
    outwards: bool,
    max_regions: u64,
) -> Result<Vec<Edit>, SdfError> {
    let over = |regions| SdfError::OverBudget { regions, most: max_regions };
    let mut k = rings(reach, h).ok_or(over(u64::MAX))?;
    if !outwards {
        // Inwards only tiles are made leaves, and none lies past the tiles' extent.
        k = k.min(extent(t)?);
    }
    let wanted = |c: Coord| match t.locate(c) {
        Location::Background => outwards,
        Location::Tile(..) => !outwards,
        Location::Leaf(_) => false,
    };
    let mut made = BTreeSet::new();
    let mut ring = t.leaf_numbers().map(|n| t.leaf_origin(n)).collect::<Result<Vec<_>, _>>()?;
    for _ in 0..k {
        let mut next = Vec::new();
        for c in ring.into_iter().flat_map(neighbours) {
            if wanted(c) && made.insert(c) {
                if made.len() as u64 > max_regions {
                    return Err(over(made.len() as u64));
                }
                next.push(c);
            }
        }
        if next.is_empty() {
            break;
        }
        ring = next;
    }
    let edit = if outwards { Edit::Activate } else { Edit::Split };
    Ok(made.into_iter().map(edit).collect())
}

/// The 26 steps to a region's neighbours, in leaf edges.
const STEPS: [[i64; 3]; 26] = {
    let mut out = [[0; 3]; 26];
    let mut i = 0;
    let mut n = 0;
    while n < 27 {
        let s = [n % 3 - 1, n / 3 % 3 - 1, n / 9 - 1];
        if n != 13 {
            out[i] = s;
            i += 1;
        }
        n += 1;
    }
    out
};

/// How far the leaves and tiles reach along an axis, from the lowest origin to the farthest
/// voxel, in leaf edges.
fn extent(t: &Topology) -> Result<i64, SdfError> {
    let mut lo = [i64::MAX; 3];
    let mut hi = [i64::MIN; 3];
    let mut grow = |o: Coord, edge: i64| {
        for a in 0..3 {
            lo[a] = lo[a].min(i64::from(o[a]));
            hi[a] = hi[a].max(i64::from(o[a]) + edge);
        }
    };
    for n in t.leaf_numbers() {
        grow(t.leaf_origin(n)?, LEAF_EDGE);
    }
    for n in t.tile_numbers() {
        let (level, o) = t.tile(n)?;
        grow(o, i64::from(level.edge()));
    }
    Ok((0..3).map(|a| (hi[a] - lo[a]).max(0) / LEAF_EDGE).max().unwrap_or(0))
}
