//! Levels of grids: a finer grid laid where a coarse one is not enough (ARCHITECTURE.md
//! §4.10, ADR-0068).
//!
//! A set of levels is ordinary topologies. Level 0 is the coarsest; each level's voxels are
//! half the size of those of the level above it, corners aligned, so that voxel v covers
//! voxels 2v to 2v + 1 of the next level along each axis. A leaf's **octant** is 4³ of its
//! voxels, what one leaf of the next level covers, numbered x + 2y + 4z by the half of the
//! leaf it lies in along each axis. A refined leaf stays in its level, and a mask says which
//! of its octants are refined.
//!
//! A field on a set of levels is one `Field` a level, on that level's topology; a level's
//! voxels are updated and gathered as any grid's, and read so too or, by `LevelsAccessor`,
//! from the level above where its own holds no leaf. What lies between levels is found
//! here: a leaf's children and parent, the faces where a level ends, and the remaps of a
//! change of the refined region. What a value becomes across a level's edge, interpolated,
//! averaged or as a flux, is the user's.
//!
//! In a cache file a set is its grids and an entry of bytes holding the masks
//! (docs/formats.md §11).
//!
//! Part of a grid refined, its field carried down to the new leaves, and the faces found
//! where the two levels meet:
//!
//! ```
//! use brodo::field::{Field, uniform};
//! use brodo::levels::{Levels, coarser};
//! use brodo::topology::Topology;
//!
//! // Two leaves side by side on level 0, and a finer level still empty.
//! let empty = Topology::new();
//! let mut e = empty.edit();
//! e.activate([0, 0, 0])?;
//! e.activate([8, 0, 0])?;
//! let levels = Levels::of(vec![e.commit()?.0, Topology::new()])?;
//! let mut fields = Vec::new();
//! for l in 0..levels.count() {
//!     fields.push(Field::new(levels.topology(l)?, 0.0_f32));
//! }
//! let first = levels.topology(0)?.leaf_numbers().next().ok_or("no leaf")?;
//! fields[0].leaf_mut(levels.topology(0)?, first)?.fill(3.0);
//!
//! // The octant holding voxel (5, 1, 2) refined, and each level's field moved.
//! let mut e = levels.edit();
//! e.refine(0, [5, 1, 2])?;
//! let (levels, remaps) = e.commit()?;
//! for (field, remap) in fields.iter_mut().zip(&remaps) {
//!     *field = field.remap(remap, &uniform)?;
//! }
//!
//! // Each new voxel takes the value of the coarse one it lies in: the user's choice.
//! let (coarse, fine) = (levels.topology(0)?, levels.topology(1)?);
//! let (above, below) = fields.split_at_mut(1);
//! for n in fine.leaf_numbers() {
//!     for (x, v) in below[0].leaf_mut(fine, n)?.iter_mut().zip(fine.leaf_voxels(n)?) {
//!         *x = above[0].value_at(coarse, coarser(v, 1))?;
//!     }
//! }
//! assert_eq!(fields[1].value_at(fine, [11, 3, 4])?, 3.0);
//!
//! // The finer leaf lies against the coarser level on four of its sides: past its −y and
//! // −z sides level 0 ends, and there is nothing.
//! assert_eq!(levels.faces(1)?.len(), 4);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use crate::error::LevelsError;
use crate::topology::{LeafNumber, Location, Topology};
use crate::tree::Coord;

mod accessor;
mod check;
mod edit;
mod faces;
mod file;
mod view;

pub use accessor::LevelsAccessor;
use check::{Shape, check};
pub use edit::LevelsEditor;
pub use faces::LevelFace;
pub(crate) use file::{KEY_LEVEL, KEY_SET};
pub use view::LevelsView;
pub(crate) use view::number;

/// The octants of a leaf.
pub const OCTANTS: usize = 8;
/// An octant's edge, in voxels.
const OCTANT_EDGE: i32 = 4;
/// The bits of a coordinate within its leaf.
const IN_LEAF: i32 = 7;

/// The voxel holding voxel `v` `steps` levels up: each coordinate halved `steps` times,
/// rounding down.
#[inline]
pub fn coarser(v: Coord, steps: usize) -> Coord {
    // A coordinate halved 31 times is 0 or −1, and stays so.
    let by = u32::try_from(steps).unwrap_or(31).min(31);
    v.map(|c| c >> by)
}

/// The octant of its leaf that voxel `v` lies in.
pub fn octant(v: Coord) -> usize {
    let [x, y, z] = v.map(|c| usize::from(c & OCTANT_EDGE != 0));
    x + 2 * y + 4 * z
}

/// The origin of the leaf holding voxel `v`.
#[inline]
fn leaf_at(v: Coord) -> Coord {
    v.map(|c| c & !IN_LEAF)
}

/// The origin of the next level's leaf over octant `k` of the leaf at `o`; none where it
/// leaves the range of coordinates.
pub(crate) fn child_origin(o: Coord, k: usize) -> Option<Coord> {
    let mut out = o;
    for (axis, c) in out.iter_mut().enumerate() {
        let half = if k >> axis & 1 == 1 { OCTANT_EDGE } else { 0 };
        *c = c.checked_add(half)?.checked_mul(2)?;
    }
    Some(out)
}

/// The origin of the leaf `step` leaves from the one at `o`; none beyond the range of
/// coordinates.
fn beside(o: Coord, step: [i32; 3]) -> Option<Coord> {
    let mut out = o;
    for (c, s) in out.iter_mut().zip(step) {
        *c = c.checked_add(8 * s)?;
    }
    Some(out)
}

/// Topologies laid over one another, each with half the voxel size of the one before, and
/// which octants of each are refined.
#[derive(Debug, Clone)]
pub struct Levels {
    topologies: Vec<Topology>,
    /// One mask a leaf, for each level but the finest.
    masks: Vec<Vec<u8>>,
    /// The first marked octant without its leaf, or leaf past the marks, as its level and
    /// its origin; none in a full set.
    hole: Option<(usize, Coord)>,
}

impl Levels {
    /// The levels `topologies` make, coarsest first, each octant a finer leaf lies over
    /// refined, so that the set is full (`is_full`). Refused if a leaf lies over no leaf of
    /// the level above, or a level but the first holds a tile.
    pub fn of(topologies: Vec<Topology>) -> Result<Levels, LevelsError> {
        let mut masks = Vec::new();
        for (l, pair) in topologies.windows(2).enumerate() {
            let [above, fine] = pair else { continue };
            let mut marks = vec![0_u8; above.leaf_count()];
            for n in fine.leaf_numbers() {
                let leaf = fine.leaf_origin(n)?;
                let v = coarser(leaf, 1);
                let mark = match above.locate(v) {
                    Location::Leaf(up) => marks.get_mut(up.get() as usize),
                    Location::Tile(..) | Location::Background => None,
                };
                *mark.ok_or(LevelsError::Unmarked { level: l + 1, leaf })? |= 1 << octant(v);
            }
            masks.push(marks);
        }
        Levels::new(topologies, masks)
    }

    /// The levels `topologies`, coarsest first, with the masks of refined octants given: for
    /// each level but the finest, one a leaf in leaf order, bit k set where octant k is
    /// refined. An octant may be marked with no leaf over it, where the next level holds only
    /// its background, and a leaf may lie past a marked octant's upper sides, as Hermite
    /// data's points there need; `is_full` tells such a set. Refused if a level but the first
    /// holds a tile, a leaf lies elsewhere, or a marked octant lies where the next level's
    /// coordinates leave the `i32` range; of several faults, which is named is not promised.
    pub fn new(topologies: Vec<Topology>, masks: Vec<Vec<u8>>) -> Result<Levels, LevelsError> {
        let origins = topologies
            .iter()
            .map(|t| t.leaf_numbers().map(|n| t.leaf_origin(n)).collect())
            .collect::<Result<Vec<Vec<Coord>>, _>>()?;
        let shapes: Vec<Shape<'_>> = topologies
            .iter()
            .zip(&origins)
            .map(|(t, leaves)| Shape {
                leaves,
                tiles: t.tile_count(),
                locate: Box::new(|v| Ok(leaf_of(t, v))),
            })
            .collect();
        let marks: Vec<&[u8]> = masks.iter().map(Vec::as_slice).collect();
        let hole = check(&shapes, &marks)?;
        drop(shapes);
        Ok(Levels { topologies, masks, hole })
    }

    /// The masks of each level but the finest.
    pub(crate) fn masks(&self) -> Vec<&[u8]> {
        self.masks.iter().map(Vec::as_slice).collect()
    }

    /// The number of levels, at least 1.
    pub fn count(&self) -> usize {
        self.topologies.len()
    }

    /// Level `level`'s topology, 0 the coarsest.
    pub fn topology(&self, level: usize) -> Result<&Topology, LevelsError> {
        self.topologies.get(level).ok_or(LevelsError::UnknownLevel(level))
    }

    /// Leaf `leaf` of level `level`'s refined octants, bit k for octant k: 0 for a leaf of
    /// the finest level, and 255 for one refined whole.
    pub fn refined(&self, level: usize, leaf: LeafNumber) -> Result<u8, LevelsError> {
        self.topology(level)?.leaf_origin(leaf)?;
        let marks = self.masks.get(level);
        Ok(marks.and_then(|m| m.get(leaf.get() as usize)).copied().unwrap_or(0))
    }

    /// The next level's leaf over octant `octant` of leaf `leaf` of level `level`; none where
    /// the octant is not refined, or is marked with no leaf over it.
    pub fn child(
        &self,
        level: usize,
        leaf: LeafNumber,
        octant: usize,
    ) -> Result<Option<LeafNumber>, LevelsError> {
        if octant >= OCTANTS {
            return Err(LevelsError::UnknownOctant(octant));
        }
        if self.refined(level, leaf)? >> octant & 1 == 0 {
            return Ok(None);
        }
        let over = child_origin(self.topology(level)?.leaf_origin(leaf)?, octant);
        Ok(over.zip(self.topologies.get(level + 1)).and_then(|(o, t)| leaf_of(t, o)))
    }

    /// The leaf of the level above whose marked octant leaf `leaf` of level `level` lies
    /// over, and that octant; none on level 0, and for a leaf past the marks.
    pub fn parent(
        &self,
        level: usize,
        leaf: LeafNumber,
    ) -> Result<Option<(LeafNumber, usize)>, LevelsError> {
        let v = coarser(self.topology(level)?.leaf_origin(leaf)?, 1);
        let Some(above) = level.checked_sub(1) else { return Ok(None) };
        let Some(up) = leaf_of(self.topology(above)?, v) else { return Ok(None) };
        let k = octant(v);
        Ok((self.refined(above, up)? >> k & 1 == 1).then_some((up, k)))
    }

    /// Whether every marked octant holds its leaf and no leaf lies past the marks, as a field
    /// given at every voxel of its region has it.
    pub fn is_full(&self) -> bool {
        self.hole.is_none()
    }

    /// Whether levels side by side, over an edge or a corner too, differ by one at most: no
    /// refined octant of a level but level 0 lies against a place of level 0's leaves and
    /// tiles its own level does not refine. The edge of level 0's leaves and tiles counts as
    /// nothing beside.
    pub fn is_graded(&self) -> Result<bool, LevelsError> {
        for (level, (t, marks)) in self.topologies.iter().zip(&self.masks).enumerate().skip(1) {
            for (n, mask) in t.leaf_numbers().zip(marks) {
                let o = t.leaf_origin(n)?;
                for k in (0..OCTANTS).filter(|k| mask >> k & 1 == 1) {
                    let Some(over) = child_origin(o, k) else { continue };
                    if !self.steps_by_one(level, over)? {
                        return Ok(false);
                    }
                }
            }
        }
        Ok(true)
    }

    /// Whether level `level` covers the 26 leaf-sized regions of the next level beside the
    /// one at `over`, but those off level 0.
    fn steps_by_one(&self, level: usize, over: Coord) -> Result<bool, LevelsError> {
        for d in crate::topology::Offset::all() {
            let Some(q) = beside(over, d.delta()) else { continue };
            // The region of this level holding it, as a voxel of the level above.
            let v = coarser(q, 2);
            let Some(above) = level.checked_sub(1) else { continue };
            let marked = match leaf_of(self.topology(above)?, v) {
                Some(up) => self.refined(above, up)? >> octant(v) & 1 == 1,
                None => false,
            };
            if !marked && self.topology(0)?.locate(coarser(v, above)) != Location::Background {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// The leaf of `t` holding voxel `v`.
fn leaf_of(t: &Topology, v: Coord) -> Option<LeafNumber> {
    match t.locate(v) {
        Location::Leaf(n) => Some(n),
        Location::Tile(..) | Location::Background => None,
    }
}

#[cfg(test)]
mod tests;
