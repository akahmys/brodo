//! A set of levels checked against its rules, in memory or read in place from a file
//! (docs/formats.md §11.2, rules 4 to 7).

use super::{OCTANTS, beside, child_origin, coarser, leaf_at, octant};
use crate::error::LevelsError;
use crate::topology::LeafNumber;
use crate::tree::Coord;

/// The leaf of a level holding a voxel, by number.
type Locate<'a> = Box<dyn Fn(Coord) -> Result<Option<LeafNumber>, LevelsError> + 'a>;

/// What the check needs of one level.
pub(super) struct Shape<'a> {
    /// Its leaves' origins, by number.
    pub leaves: &'a [Coord],
    /// How many tiles it holds.
    pub tiles: usize,
    /// The leaf holding a voxel.
    pub locate: Locate<'a>,
}

/// The largest coordinate a refined leaf's origin stays under, and its negative the least it
/// may be: the next level's are twice as far out.
const REFINED_RANGE: i32 = 1 << 30;

/// Refuses a set breaking a rule, and gives the first place found where it is not full: a
/// marked octant without its leaf, or a leaf past the marks, by its level and its origin.
pub(super) fn check(
    levels: &[Shape<'_>],
    masks: &[&[u8]],
) -> Result<Option<(usize, Coord)>, LevelsError> {
    if levels.is_empty() {
        return Err(LevelsError::NoLevels);
    }
    let one_a_leaf = levels.iter().zip(masks).all(|(s, m)| s.leaves.len() == m.len());
    if masks.len() + 1 != levels.len() || !one_a_leaf {
        return Err(LevelsError::MaskCount);
    }
    if let Some((l, _)) = levels.iter().enumerate().skip(1).find(|(_, s)| s.tiles != 0) {
        return Err(LevelsError::Tile(l));
    }
    let mut hole = None;
    for (l, ((above, fine), marks)) in
        levels.iter().zip(levels.iter().skip(1)).zip(masks).enumerate()
    {
        let past = leaves_past(l + 1, above, marks, fine)?;
        let empty = octants_empty(l, above, marks, fine)?;
        hole = hole.or(past.or(empty).map(|leaf| (l + 1, leaf)));
    }
    Ok(hole)
}

/// Whether the leaf at `o` of the level below `above` lies over a marked octant.
fn marked(above: &Shape<'_>, marks: &[u8], o: Coord) -> Result<bool, LevelsError> {
    let v = coarser(o, 1);
    let mask = (above.locate)(leaf_at(v))?.and_then(|n| marks.get(n.get() as usize));
    Ok(mask.is_some_and(|m| m >> octant(v) & 1 == 1))
}

/// Refuses a leaf of level `level`, `fine`, that lies over no marked octant of `above` nor
/// past one's upper sides; gives the first that lies past one.
fn leaves_past(
    level: usize,
    above: &Shape<'_>,
    marks: &[u8],
    fine: &Shape<'_>,
) -> Result<Option<Coord>, LevelsError> {
    let mut first = None;
    for leaf in fine.leaves {
        if marked(above, marks, *leaf)? {
            continue;
        }
        let mut beyond = false;
        for k in 1..OCTANTS {
            let step = [0, 1, 2].map(|axis| if k >> axis & 1 == 1 { -1 } else { 0 });
            beyond =
                beyond || beside(*leaf, step).map_or(Ok(false), |o| marked(above, marks, o))?;
        }
        if !beyond {
            return Err(LevelsError::Unmarked { level, leaf: *leaf });
        }
        first = first.or(Some(*leaf));
    }
    Ok(first)
}

/// Refuses a marked leaf of level `level`, `above`, too far out to be refined; gives the
/// first origin where a marked octant holds no leaf of `fine`.
fn octants_empty(
    level: usize,
    above: &Shape<'_>,
    marks: &[u8],
    fine: &Shape<'_>,
) -> Result<Option<Coord>, LevelsError> {
    let mut first = None;
    for (o, mask) in above.leaves.iter().zip(marks).filter(|(_, m)| **m != 0) {
        if !o.iter().all(|c| (-REFINED_RANGE..REFINED_RANGE).contains(c)) {
            return Err(LevelsError::OutOfRange { level, leaf: *o });
        }
        if first.is_some() {
            continue;
        }
        for over in (0..OCTANTS).filter(|k| mask >> k & 1 == 1).filter_map(|k| child_origin(*o, k))
        {
            if (fine.locate)(over)?.is_none() {
                first = first.or(Some(over));
            }
        }
    }
    Ok(first)
}
