//! The inside of a mesh converted whole, past its band: the regions holding no leaf, as tiles
//! (ARCHITECTURE.md §5.1, ADR-0027).

use std::collections::BTreeSet;

use brodo::field::{Field, uniform};
use brodo::topology::Topology;
use brodo::tree::{Coord, TileLevel};

use super::{CELL, Options, cell_range};
use crate::error::ConvertError;
use crate::inside::Inside;
use crate::winding::Winding;

/// The topology and field with the inside regions holding no leaf as tiles of −`edge`.
pub(super) fn with_inside(
    t: Topology,
    f: Field<f32>,
    winding: &Winding,
    signs: &Inside<'_>,
    o: &Options,
    edge: f32,
) -> Result<(Topology, Field<f32>), ConvertError> {
    let mut e = t.edit();
    for (level, at) in inside(&t, winding, signs, o)? {
        e.add_tile(level, at)?;
    }
    let (t, remap) = e.commit()?;
    let mut f = f.remap(&remap, &uniform::<f32>)?;
    for n in t.tile_numbers().collect::<Vec<_>>() {
        f.set_tile(&t, n, -edge)?;
    }
    Ok((t, f))
}

/// The root regions, 4096³ voxels, overlapping cells `first` to `last`.
fn root_regions(first: [i64; 3], last: [i64; 3]) -> Result<Vec<Coord>, ConvertError> {
    let range = |k: usize| (first[k] * CELL).div_euclid(4096)..=(last[k] * CELL).div_euclid(4096);
    let at = |v: i64| i32::try_from(v * 4096).map_err(|_| ConvertError::OutOfRange);
    let mut out = Vec::new();
    for z in range(2) {
        for y in range(1) {
            for x in range(0) {
                out.push([at(x)?, at(y)?, at(z)?]);
            }
        }
    }
    Ok(out)
}

/// The regions that hold a leaf, by level, each by its lowest voxel; a lower node's is its
/// leaf's.
struct Holding {
    roots: BTreeSet<Coord>,
    uppers: BTreeSet<Coord>,
    leaves: BTreeSet<Coord>,
}

impl Holding {
    fn of(t: &Topology) -> Result<Holding, ConvertError> {
        let leaves: BTreeSet<Coord> =
            t.leaf_numbers().map(|n| t.leaf_origin(n)).collect::<Result<_, _>>()?;
        let align = |c: &Coord, edge: i32| c.map(|x| x.div_euclid(edge) * edge);
        let uppers = leaves.iter().map(|c| align(c, 128)).collect();
        let roots = leaves.iter().map(|c| align(c, 4096)).collect();
        Ok(Holding { roots, uppers, leaves })
    }

    /// Whether the region of `level` at `at` holds a leaf.
    fn holds(&self, level: TileLevel, at: Coord) -> bool {
        match level {
            TileLevel::Root => self.roots.contains(&at),
            TileLevel::Upper => self.uppers.contains(&at),
            TileLevel::Lower => self.leaves.contains(&at),
        }
    }
}

/// The inside regions holding no leaf, each at the largest level that holds none.
fn inside(
    t: &Topology,
    winding: &Winding,
    signs: &Inside<'_>,
    o: &Options,
) -> Result<Vec<(TileLevel, Coord)>, ConvertError> {
    let holding = Holding::of(t)?;
    let Some((lo, hi)) = winding.bounds() else { return Ok(Vec::new()) };
    let band = f64::from(o.band);
    let (lo, hi) = (o.index(lo).map(|c| c - band), o.index(hi).map(|c| c + band));
    let (first, last) = cell_range(lo, hi)?;
    let overlaps = |at: Coord, edge: i64| {
        (0..3).all(|k| {
            let (a, b) = (i64::from(at[k]), i64::from(at[k]) + edge);
            a < last[k] * CELL + CELL && b > first[k] * CELL
        })
    };
    let mut stack: Vec<(TileLevel, Coord)> =
        root_regions(first, last)?.into_iter().map(|at| (TileLevel::Root, at)).collect();
    let mut out = Vec::new();
    while let Some((level, at)) = stack.pop() {
        if !holding.holds(level, at) {
            let half = f64::from(level.edge()) / 2.0;
            let centre = o.world(at.map(|c| f64::from(c) + half));
            if signs.at(centre) {
                out.push((level, at));
            }
            continue;
        }
        let (child, edge) = match level {
            TileLevel::Root => (TileLevel::Upper, 128),
            TileLevel::Upper => (TileLevel::Lower, 8),
            TileLevel::Lower => continue,
        };
        let n = level.edge() / edge;
        for i in (0..n * n * n).rev() {
            let c = [at[0] + i % n * edge, at[1] + i / n % n * edge, at[2] + i / (n * n) * edge];
            if overlaps(c, i64::from(edge)) {
                stack.push((child, c));
            }
        }
    }
    Ok(out)
}
