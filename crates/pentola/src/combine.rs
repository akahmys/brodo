//! A Boolean's Hermite data from its operands' (ARCHITECTURE.md §8.8, ADR-0064).
//!
//! A hard Boolean's surface is parts of its operands', so a point's side is theirs joined by
//! the operation, and an edge's crossing is one of theirs: of two, the farther from the
//! inside end for a union, which ends where both have, and the nearer for the others, which
//! end where either does. A blend's surface leaves both operands' within its reach: there a
//! point's side and an edge's crossing are the blend's value's, of the distances to the
//! operands' surfaces, and its normal the value's gradient.

use std::collections::BTreeMap;

use brodo::error::FieldError;
use brodo::hermite::{Crossing, Hermite};
use brodo::tree::Coord;

use crate::crossings::{CORNER, Edge, Hit, Lattice, Raw, Region, Rule, Surface, made, root};
use crate::csg::{Hard, Join, bevel, round};
use crate::error::SdfError;
use crate::sdf::Sdf;

/// An operand of a blend: its values, to tell where the blend may reach, and its surface.
pub(crate) struct Blended<'a> {
    /// Its SDF.
    pub(crate) sdf: &'a Sdf,
    /// Its Hermite data's surface.
    pub(crate) surface: &'a Surface,
}

/// What a Boolean's data are found from.
struct Combined<'a> {
    operation: Hard,
    join: Join,
    /// The result's values.
    result: &'a Sdf,
    lattice: Lattice<'a>,
    first: &'a Hermite,
    second: &'a Hermite,
    /// The group in the result of each of the second's.
    groups: Vec<u32>,
    /// The operands of a blend; none for a hard Boolean.
    blended: Option<[Blended<'a>; 2]>,
}

/// The group table of two sets joined, the first's groups as they are, and the group in it
/// of each of the second's: a name both hold is one group, group 0 among them.
fn joined(first: &[String], second: &[String]) -> Result<(Vec<String>, Vec<u32>), SdfError> {
    let mut names = first.to_vec();
    if names.is_empty() {
        names.push(String::new());
    }
    let id = |i: usize| u32::try_from(i).map_err(|_| SdfError::Hermite);
    let mut ids = BTreeMap::new();
    for (i, name) in names.iter().enumerate() {
        ids.insert(name.clone(), id(i)?);
    }
    let mut groups = vec![0];
    for name in second.iter().skip(1) {
        let next = id(names.len())?;
        let group = *ids.entry(name.clone()).or_insert_with(|| {
            names.push(name.clone());
            next
        });
        groups.push(group);
    }
    Ok((names, groups))
}

impl Combined<'_> {
    /// The operands' values as the union of the operation's: a difference and an
    /// intersection are the union of negated values, negated.
    fn turned(&self, a: f64, b: f64) -> (f64, f64) {
        match self.operation {
            Hard::Union => (a, b),
            Hard::Difference => (-a, b),
            Hard::Intersection => (-a, -b),
        }
    }

    /// The blend's operands where the join may reach the edges voxel `v`'s lowest corner
    /// owns.
    fn near(&self, v: Coord) -> Result<Option<&[Blended<'_>; 2]>, FieldError> {
        let Some(operands) = &self.blended else { return Ok(None) };
        let [a, b] = operands;
        let (a, b) = (a.sdf.grid().value_at(v)?, b.sdf.grid().value_at(v)?);
        let (a, b) = self.turned(f64::from(a), f64::from(b));
        let reach = self.join.reach() + CORNER * self.lattice.h;
        Ok((a.max(b) < reach).then_some(operands))
    }

    /// The blend's value at `p`, on the operands' sides `inside`, and whether its own term
    /// gives it.
    fn blend(&self, [a, b]: &[Blended<'_>; 2], p: [f64; 3], inside: (bool, bool)) -> (Hit, bool) {
        let most = self.join.reach() + self.lattice.h;
        let a = a.surface.hit(p, inside.0, most);
        let b = b.surface.hit(p, inside.1, most);
        let b = Hit { group: self.group(b.group), ..b };
        let (x, y) = self.turned(a.d, b.d);
        // Each operand's part of the gradient.
        let ((mut d, mut parts), group) =
            if y < x { ((y, (0.0, 1.0)), b.group) } else { ((x, (1.0, 0.0)), a.group) };
        let mut own = false;
        match self.join {
            Join::Hard => {}
            Join::Round(r) => {
                if x < r && y < r {
                    let length = (r - x).hypot(r - y);
                    (d, parts) = (round(x, y, r), ((r - x) / length, (r - y) / length));
                    own = true;
                }
            }
            Join::Bevel(c1, c2) => {
                let term = bevel(x, y, c1, c2);
                if term < d {
                    let length = c1.hypot(c2);
                    (d, parts) = (term, (c1 / length, c2 / length));
                    own = true;
                }
            }
        }
        // The operands' gradients turned as their values were, and the whole turned back.
        let (u, v) = self.turned(parts.0, parts.1);
        let s = if self.operation == Hard::Union { 1.0 } else { -1.0 };
        let n = [0, 1, 2].map(|k| s * (u * a.n[k] + v * b.n[k]));
        (Hit { d: s * d, n, group }, own)
    }

    /// The group in the result of the second operand's `group`.
    fn group(&self, group: u32) -> u32 {
        usize::try_from(group).ok().and_then(|g| self.groups.get(g)).copied().unwrap_or(0)
    }

    /// The operands' crossing the hard Boolean's surface takes on `edge`, if either has one
    /// out of the same end.
    fn kept(&self, [a, b]: &[Region<'_>; 2], edge: &Edge) -> Option<Raw> {
        let taken_out = self.operation == Hard::Difference;
        let same = |r: &Region<'_>, turned: bool| -> Option<Crossing> {
            r.crossing(edge).filter(|_| (r.inside(edge.place) != turned) == edge.inside)
        };
        let first = same(a, false).map(Raw::of);
        let second = same(b, taken_out).map(Raw::of).map(|c| Raw {
            normal: if taken_out { c.normal.map(|x| -x) } else { c.normal },
            group: self.group(c.group),
            ..c
        });
        let (Some(x), Some(y)) = (first, second) else { return first.or(second) };
        let farther = if edge.inside { y.fraction > x.fraction } else { y.fraction < x.fraction };
        let nearer = if edge.inside { y.fraction < x.fraction } else { y.fraction > x.fraction };
        let second = if self.operation == Hard::Union { farther } else { nearer };
        Some(if second { y } else { x })
    }
}

impl Rule for Combined<'_> {
    type Region<'a>
        = [Region<'a>; 2]
    where
        Self: 'a;

    fn region(&self, o: Coord) -> Result<[Region<'_>; 2], FieldError> {
        Ok([Region::of(self.first, o)?, Region::of(self.second, o)?])
    }

    fn inside(&self, r: &[Region<'_>; 2], v: Coord, place: usize) -> Result<bool, FieldError> {
        let [a, b] = r;
        let (a, b) = (a.inside(place), b.inside(place));
        if let Some(operands) = self.near(v)? {
            // A blend's gradient is at most √2 long, two unit ones' by a cosine and a sine.
            let value = f64::from(self.result.grid().value_at(v)?);
            if value.abs() > std::f64::consts::SQRT_2 * CORNER * self.lattice.h {
                return Ok(value < 0.0);
            }
            return Ok(self.blend(operands, self.lattice.corner(v), (a, b)).0.d < 0.0);
        }
        Ok(match self.operation {
            Hard::Union => a || b,
            Hard::Difference => a && !b,
            Hard::Intersection => a && b,
        })
    }

    fn crossing(&self, r: &[Region<'_>; 2], edge: &Edge) -> Result<Raw, FieldError> {
        let kept = self.kept(r, edge);
        let operands = match (self.near(edge.v)?, kept) {
            (Some(operands), _) => operands,
            (None, Some(kept)) => return Ok(kept),
            // The blend reaches the edge past where the values say; a hard Boolean's signs
            // differ only where an operand crosses.
            (None, None) => match &self.blended {
                Some(operands) => operands,
                None => return Ok(Raw { fraction: 0.5, normal: [0.0; 3], group: 0 }),
            },
        };
        let [a, b] = r;
        let at = |f: f64| {
            self.blend(operands, edge.at(&self.lattice, f), (a.side(edge, f), b.side(edge, f)))
        };
        let (fraction, (hit, own)) = root(edge, self.lattice.h, at, |(hit, _)| *hit);
        // Where the blend's own term does not give the surface, it is an operand's.
        Ok(match kept {
            Some(kept) if !own => kept,
            _ => Raw { fraction, normal: hit.n, group: hit.group },
        })
    }
}

/// Hermite data of the Boolean `result` holds, of `first` and `second` by `operation` and
/// `join`, on `result`'s topology and lattice; `blended` the operands where `join` is not
/// hard.
pub(crate) fn combined(
    (operation, join): (Hard, Join),
    result: &Sdf,
    (first, second): (&Hermite, &Hermite),
    blended: Option<[Blended<'_>; 2]>,
) -> Result<Hermite, SdfError> {
    let lattice = Lattice::new(result.meta())?;
    let (names, groups) = joined(first.group_names(), second.group_names())?;
    let rule = Combined { operation, join, result, lattice, first, second, groups, blended };
    made(result.grid().topology(), names, &rule)
}

#[cfg(test)]
mod tests;
