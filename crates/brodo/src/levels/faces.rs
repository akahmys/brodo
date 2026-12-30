//! The faces between levels: where a level's leaves end against a coarser one's.

use super::{Levels, OCTANTS, beside, coarser};
use crate::error::LevelsError;
use crate::topology::{LeafNumber, Location, Offset};
use crate::tree::{Axis, Coord};

/// One side of a leaf that lies against a coarser level: 64 voxel faces of the leaf, in four
/// quarters, one an octant.
///
/// The voxel past the face from the leaf's voxel v is w = v + `side.delta()`, a voxel of the
/// leaf's own level, and lies in voxel `coarser(w, s)` of the level `s` levels up, which
/// `coarse` holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct LevelFace {
    /// The leaf, on the finer side.
    pub leaf: LeafNumber,
    /// The side of it, along one axis.
    pub side: Offset,
    /// Its octants on that side that are not refined themselves, bit k for octant k: only
    /// their voxels' faces lie between the two levels, a refined one's being its finer
    /// leaf's.
    pub octants: u8,
    /// How many levels up the coarser side is, 1 or more.
    pub steps: usize,
    /// The leaf there, or on level 0 the leaf or tile.
    pub coarse: Location,
}

impl Levels {
    /// The faces between level `level`'s leaves and the coarser levels beside them, in leaf
    /// order and then −x, +x, −y, +y, −z, +z. Over every level, each voxel face with a leaf
    /// not refined there on its finer side and a coarser level's leaf or tile on the other is
    /// in one of them, once. None lies past level 0's leaves and tiles, where there is
    /// nothing beside. Refused as `LevelsError::NotFull` where the set is not full.
    pub fn faces(&self, level: usize) -> Result<Vec<LevelFace>, LevelsError> {
        let t = self.topology(level)?;
        if let Some((level, leaf)) = self.hole {
            return Err(LevelsError::NotFull { level, leaf });
        }
        let mut out = Vec::new();
        if level == 0 {
            return Ok(out);
        }
        let sides = sides();
        for n in t.leaf_numbers() {
            let bare = !self.refined(level, n)?;
            for (side, on_side) in &sides {
                let octants = bare & on_side;
                if octants == 0 || matches!(t.neighbour(n, *side)?, Location::Leaf(_)) {
                    continue;
                }
                let Some(past) = beside(t.leaf_origin(n)?, side.delta()) else { continue };
                if let Some((steps, coarse)) = self.above(level, past)? {
                    out.push(LevelFace { leaf: n, side: *side, octants, steps, coarse });
                }
            }
        }
        Ok(out)
    }

    /// The nearest level above `level` that holds its voxel `v`, by how many levels up it is,
    /// and what holds it there.
    fn above(&self, level: usize, v: Coord) -> Result<Option<(usize, Location)>, LevelsError> {
        for steps in 1..=level {
            let at = self.topology(level - steps)?.locate(coarser(v, steps));
            if at != Location::Background {
                return Ok(Some((steps, at)));
            }
        }
        Ok(None)
    }
}

/// A leaf's six sides, each with the octants on it.
fn sides() -> Vec<(Offset, u8)> {
    let mut out = Vec::new();
    for (axis, _) in Axis::ALL.iter().enumerate() {
        for up in [0, 1] {
            let delta = [0, 1, 2].map(|a| if a != axis { 0 } else { 2 * up - 1 });
            let on = (0..OCTANTS).filter(|k| (k >> axis & 1 == 1) == (up == 1));
            let octants = on.fold(0_u8, |m, k| m | 1 << k);
            out.extend(Offset::from_delta(delta).map(|side| (side, octants)));
        }
    }
    out
}
