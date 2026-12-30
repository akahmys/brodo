//! Checking Hermite data on levels of grids (ARCHITECTURE.md §4.9, ADR-0068): level 0 by the
//! rules of a set alone, a finer level by those `docs/formats.md` §12.2 states, over a set in
//! memory or read in place.

use super::super::check::{Source, check, check_leaves, check_signs, violation};
use crate::error::{HermiteError, Rule};
use crate::levels::{OCTANTS, child_origin, coarser, octant};
use crate::tree::Coord;

/// The points of the level above along a side of a block, both ends counted.
const ACROSS: i32 = 5;

/// A finer level, and those above it, coarsest first.
struct Finer<'a, S> {
    own: &'a S,
    above: &'a [S],
    /// The masks of the level right above.
    marks: &'a [u8],
}

/// A block's point as the level above has it.
#[derive(Clone, Copy)]
struct Point {
    /// Whether a leaf of the finer level holds it.
    held: bool,
    /// Its sign on the levels above; 0 beyond the range.
    sign: u8,
}

/// Checks a set on levels: a set a level, coarsest first, and the masks of each but the
/// finest.
pub(super) fn check_levels<S: Source>(
    sets: &[S],
    masks: &[&[u8]],
    names: &[String],
) -> Result<(), HermiteError> {
    let on =
        |level: usize| move |e: HermiteError| HermiteError::OnLevel { level, source: Box::new(e) };
    for (level, own) in sets.iter().enumerate() {
        let above = sets.get(..level).unwrap_or_default();
        let marks = level.checked_sub(1).and_then(|l| masks.get(l));
        match marks {
            None => check(own, names),
            Some(marks) => {
                let own_marks = masks.get(level).copied().unwrap_or_default();
                Finer { own, above, marks }.check(own_marks, names)
            }
        }
        .map_err(on(level))?;
    }
    Ok(())
}

impl<S: Source> Finer<'_, S> {
    fn check(&self, own_marks: &[u8], names: &[String]) -> Result<(), HermiteError> {
        check_signs(self.own)?;
        for (o, mask) in self.own.leaves()?.iter().zip(own_marks) {
            if *mask != 0 && !self.marked(*o)? {
                return Err(violation(Some(*o), None, Rule::Refined));
            }
        }
        if let Some(up) = self.above.last() {
            for (o, mask) in up.leaves()?.iter().zip(self.marks) {
                for k in (0..OCTANTS).filter(|k| mask >> k & 1 == 1) {
                    if let Some(corner) = child_origin(*o, k) {
                        self.check_block(corner)?;
                    }
                }
            }
        }
        check_leaves(self.own, names, &|far, low| self.far(far, low))
    }

    /// Whether the level above has refined the octant under the leaf-sized region at `o`.
    fn marked(&self, o: Coord) -> Result<bool, HermiteError> {
        let v = coarser(o, 1);
        let Some(up) = self.above.last() else { return Ok(false) };
        let Some(n) = up.leaf_at(v)? else { return Ok(false) };
        let mask = usize::try_from(n).ok().and_then(|n| self.marks.get(n));
        Ok(mask.is_some_and(|m| m >> octant(v) & 1 == 1))
    }

    /// The sign the levels above give at `v`: that of the nearest of them with a leaf there,
    /// or level 0's.
    fn sign_above(&self, v: Coord) -> Result<u8, HermiteError> {
        let mut p = v;
        for (level, s) in self.above.iter().enumerate().rev() {
            p = coarser(p, 1);
            if level == 0 || s.leaf_at(p)?.is_some() {
                return s.sign_at(p);
            }
        }
        Ok(0)
    }

    /// Whether an edge from one leaf-sized region into the next, its lower end `low`, lies in a
    /// block, its faces included: in the one over `low`'s region, or in one whose upper faces
    /// `low` lies in, that region starting where the block ends. Along the edge `low` is its
    /// region's last point, so no block that ends there is taken.
    fn in_block(&self, low: Coord) -> Result<bool, HermiteError> {
        let corner = low.map(|c| c & !7);
        for step in 0..OCTANTS {
            let mut o = corner;
            let mut ends = true;
            for (a, (x, l)) in o.iter_mut().zip(low).enumerate() {
                if step >> a & 1 == 1 {
                    ends &= l == *x && *x != i32::MIN;
                    *x = x.wrapping_sub(8);
                }
            }
            if ends && self.marked(o)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The sign at the far end of an edge, as `Far` says: a leaf's; on an edge of a block, the
    /// levels' above; and beyond the range, after the edge, 0.
    fn far(&self, far: Option<Coord>, low: Option<Coord>) -> Result<Option<u8>, HermiteError> {
        let Some(low) = low else { return Ok(None) };
        let Some(w) = far else { return Ok(Some(0)) };
        if self.own.leaf_at(w)?.is_some() {
            return Ok(Some(self.own.sign_at(w)?));
        }
        Ok(if self.in_block(low)? { Some(self.sign_above(w)?) } else { None })
    }

    /// Checks the block at `corner`: that at each point the level above has too, a leaf's sign
    /// is that of the levels above, and that no edge with neither end in a leaf crosses
    /// anything. The points of a voxel of the level above, all read from its one point, need
    /// no check among themselves; an edge with one end in a leaf is that leaf's to check.
    fn check_block(&self, corner: Coord) -> Result<(), HermiteError> {
        let mut points = Vec::with_capacity(125);
        for i in 0..ACROSS * ACROSS * ACROSS {
            let c = [i % ACROSS, i / ACROSS % ACROSS, i / ACROSS / ACROSS];
            points.push(self.point(corner, c)?);
        }
        for (i, p) in points.iter().enumerate() {
            let c = [i % 5, i / 5 % 5, i / 25];
            for (axis, (at, step)) in c.into_iter().zip([1, 5, 25]).enumerate() {
                let Some(q) = points.get(i + step).filter(|_| at < 4) else { continue };
                if !p.held && !q.held && p.sign != q.sign {
                    let mut low = corner;
                    for (a, (x, c)) in low.iter_mut().zip(c).enumerate() {
                        let odd = i32::from(a == axis);
                        *x = x.saturating_add(2 * i32::try_from(c).unwrap_or(0) + odd);
                    }
                    return Err(violation(Some(low), Some(axis), Rule::Owner));
                }
            }
        }
        Ok(())
    }

    /// The point of the block at `corner` that lies on point `c` of the level above, counted
    /// from the block's corner.
    fn point(&self, corner: Coord, c: [i32; 3]) -> Result<Point, HermiteError> {
        let mut v = corner;
        for (x, c) in v.iter_mut().zip(c) {
            let Some(at) = x.checked_add(2 * c) else {
                return Ok(Point { held: false, sign: 0 });
            };
            *x = at;
        }
        let sign = self.sign_above(v)?;
        let held = self.own.leaf_at(v)?.is_some();
        if held && self.own.sign_at(v)? != sign {
            return Err(violation(Some(v), None, Rule::Shared));
        }
        Ok(Point { held, sign })
    }
}
