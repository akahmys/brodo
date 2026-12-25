//! Booleans of SDFs (ARCHITECTURE.md §8.4, ADR-0064): union, difference and intersection,
//! hard, blended by a rolling ball or chamfered by a bevel. The first operand is consumed
//! and the other's leaves and tiles are joined into it, value by value.
//!
//! A blend's topology is the hard Boolean's: its union is never above the smaller value and
//! is the smaller where the other is at least the join's reach away, and its difference and
//! intersection never below the larger, so that with a band at least the reach wide every
//! region the hard Boolean leaves to the background or a tile is so in the blend too.
//!
//! The join works on leaf-sized regions, each one leaf, one tile or the background in each
//! operand: an upper node's tiles are first split into leaf-sized ones, and a root's are
//! refused.

use std::borrow::Cow;

use brodo::grid::Grid;
use brodo::topology::{Location, Topology};
use brodo::tree::TileLevel;

use crate::edit::{Edit, apply, set_tiles};
use crate::error::SdfError;
use crate::sdf::Sdf;

/// How a Boolean joins its operands near where they meet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Join {
    /// The smaller or the larger value alone.
    Hard,
    /// The rolling ball of the radius.
    Round(f64),
    /// The bevel at `c1` from the second's face on the first's and `c2` from the first's on
    /// the second's.
    Bevel(f64, f64),
}

impl Join {
    /// How far from its surface an operand's value is needed: where both of the union's
    /// operands are past it, its own term is neither's value. Nothing for a hard join; the
    /// round's radius; the bevel's c1·c2 / (c1 + c2 − √(c1² + c2²)), (1 + 1/√2)·c when
    /// symmetric, where the bevel's term meets the smaller operand's along the diagonal.
    pub(crate) fn reach(self) -> f64 {
        match self {
            Join::Hard => 0.0,
            Join::Round(r) => r,
            // c1·c2 / (c1 + c2 − √(c1² + c2²)) as (c1 + c2 + √(c1² + c2²)) / 2, the same
            // with no difference of near values, which lost every digit where one is far
            // below the other.
            Join::Bevel(c1, c2) => (c1 + c2 + c1.hypot(c2)) / 2.0,
        }
    }

    /// The union of distances `a` and `b`.
    pub(crate) fn merged(self, a: f64, b: f64) -> f64 {
        match self {
            Join::Hard => a.min(b),
            Join::Round(r) => round(a, b, r),
            Join::Bevel(c1, c2) => a.min(b).min(bevel(a, b, c1, c2)),
        }
    }

    /// Each distance's part of the gradient of their union where the join's own term gives
    /// [`Join::merged`]; none where the smaller distance does.
    pub(crate) fn parts(self, a: f64, b: f64) -> Option<(f64, f64)> {
        match self {
            Join::Hard => None,
            Join::Round(r) => (a < r && b < r).then(|| {
                let length = (r - a).hypot(r - b);
                ((r - a) / length, (r - b) / length)
            }),
            Join::Bevel(c1, c2) => (bevel(a, b, c1, c2) < a.min(b)).then(|| {
                let length = c1.hypot(c2);
                (c1 / length, c2 / length)
            }),
        }
    }
}

/// How a Boolean joins its operands: hard by default, or blended by a rolling ball
/// (`with_round`) or chamfered by a bevel (`with_bevel`), each in the SDFs' unit.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Options {
    join: Join,
}

impl Default for Options {
    fn default() -> Self {
        Options { join: Join::Hard }
    }
}

impl Options {
    /// A hard Boolean: the smaller or the larger value.
    pub fn new() -> Options {
        Options::default()
    }

    /// How the operands are joined.
    pub(crate) fn join(&self) -> Join {
        self.join
    }

    /// Blended by a rolling ball of `radius`, finite and positive: where both operands lie
    /// within the radius of the union's surface, r − |(r, r) − (a, b)| clamped below, so
    /// that between two planes the surface is the circle of the radius tangent to both.
    #[must_use]
    pub fn with_round(self, radius: f64) -> Options {
        Options { join: Join::Round(radius) }
    }

    /// Chamfered by a bevel meeting the first operand's face `c1` from the second's and the
    /// second's `c2` from the first's, each finite and positive: the union's value is the
    /// least of the two and (c1·a + c2·b − c1·c2) / √(c1² + c2²).
    #[must_use]
    pub fn with_bevel(self, c1: f64, c2: f64) -> Options {
        Options { join: Join::Bevel(c1, c2) }
    }
}

/// A hard Boolean, and the operation a blend joins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hard {
    /// The smaller value.
    Union,
    /// The larger of `a`'s and the negation of `b`'s.
    Difference,
    /// The larger value.
    Intersection,
}

impl Hard {
    /// `a` and `b` as the values whose union, times [`Hard::sign`], is the operation's: a
    /// difference and an intersection are the union of negated values, negated.
    pub(crate) fn turned(self, a: f64, b: f64) -> (f64, f64) {
        match self {
            Hard::Union => (a, b),
            Hard::Difference => (-a, b),
            Hard::Intersection => (-a, -b),
        }
    }

    /// −1 where the union of the values turned is negated, 1 where not.
    pub(crate) fn sign(self) -> f64 {
        match self {
            Hard::Union => 1.0,
            Hard::Difference | Hard::Intersection => -1.0,
        }
    }
}

/// The union of `a` and `b`: at every voxel the smaller value, joined as `options` asks,
/// on `a`'s metadata. Refused as `BadOption` when a join's length is not finite and
/// positive, as `Apart` when the SDFs' transforms, units or bands differ, as `NarrowBand`
/// when the join's reach exceeds the band, and as `UnsupportedTile` when either holds a
/// tile of the root's size.
pub fn union(a: Sdf, b: &Sdf, options: &Options) -> Result<Sdf, SdfError> {
    boolean(Hard::Union, a, b, options.join)
}

/// `a` with `b` taken out: at every voxel the larger of `a`'s value and the negation of
/// `b`'s, joined as `options` asks; refused as [`union`] is.
pub fn difference(a: Sdf, b: &Sdf, options: &Options) -> Result<Sdf, SdfError> {
    boolean(Hard::Difference, a, b, options.join)
}

/// The intersection of `a` and `b`: at every voxel the larger value, joined as `options`
/// asks; refused as [`union`] is.
pub fn intersection(a: Sdf, b: &Sdf, options: &Options) -> Result<Sdf, SdfError> {
    boolean(Hard::Intersection, a, b, options.join)
}

/// `a` joined with `b` by `operation` and `join`, after the checks [`union`] names.
pub(crate) fn boolean(operation: Hard, a: Sdf, b: &Sdf, join: Join) -> Result<Sdf, SdfError> {
    let lengths = match join {
        Join::Hard => vec![],
        Join::Round(r) => vec![r],
        Join::Bevel(c1, c2) => vec![c1, c2],
    };
    if lengths.iter().any(|x| !(x.is_finite() && *x > 0.0)) {
        return Err(SdfError::BadOption("a join's lengths are finite and positive"));
    }
    let bits = |t: &[[f64; 4]; 3]| t.map(|row| row.map(f64::to_bits));
    let same = bits(&a.meta().transform) == bits(&b.meta().transform)
        && a.meta().unit == b.meta().unit
        && a.band().to_bits() == b.band().to_bits();
    if !same {
        return Err(SdfError::Apart);
    }
    if join.reach() > a.band() {
        return Err(SdfError::NarrowBand);
    }
    let (a, meta) = a.into_parts();
    let mut a = leaf_sized(Cow::Owned(a))?.into_owned();
    let b = leaf_sized(Cow::Borrowed(b.grid()))?;
    let edits = match operation {
        Hard::Union => added(a.topology(), b.topology())?,
        Hard::Difference => taken_out(a.topology(), b.topology())?,
        Hard::Intersection => kept_in(a.topology(), b.topology())?,
    };
    a.edit(|e| apply(e, &edits))?;
    join_values(&mut a, &b, operation, join)?;
    Ok(Sdf::kept(a, meta))
}

/// `grid` with each upper node's tile split into leaf-sized tiles, its value kept, and the
/// leaf the split leaves at its origin; refused where a tile is the root's size. A borrowed
/// grid is copied only where it holds a tile to split.
fn leaf_sized(mut grid: Cow<'_, Grid<f32>>) -> Result<Cow<'_, Grid<f32>>, SdfError> {
    let t = grid.topology();
    let mut uppers = Vec::new();
    for n in t.tile_numbers() {
        match t.tile(n)? {
            (TileLevel::Lower, _) => {}
            (TileLevel::Upper, o) => uppers.push(o),
            (TileLevel::Root, o) => return Err(SdfError::UnsupportedTile(o)),
        }
    }
    if !uppers.is_empty() {
        grid.to_mut().edit(|e| uppers.iter().try_for_each(|o| e.split_tile(*o)))?;
    }
    Ok(grid)
}

/// The voxel's value from `a`'s `v` and `b`'s `w`, at most `band` either way.
fn voxel_value(operation: Hard, join: Join, v: f32, w: f32, band: f32) -> f32 {
    match (join, operation) {
        (Join::Hard, Hard::Union) => v.min(w),
        (Join::Hard, Hard::Difference) => v.max(-w),
        (Join::Hard, Hard::Intersection) => v.max(w),
        _ => {
            let x = blended(operation, f64::from(v), f64::from(w), join);
            #[expect(clippy::cast_possible_truncation, reason = "values are stored as f32")]
            let x = x as f32;
            x.clamp(-band, band)
        }
    }
}

/// `a` and `b` joined by `operation` and `join`: the union's join, the difference's and the
/// intersection's of negated values.
fn blended(operation: Hard, a: f64, b: f64, join: Join) -> f64 {
    let (a, b) = operation.turned(a, b);
    operation.sign() * join.merged(a, b)
}

/// The bevel's term of the union of distances `a` and `b`, (c1·a + c2·b − c1·c2) /
/// √(c1² + c2²): zero at (a, b) = (0, c1) and (c2, 0), the distance to the bevel's plane
/// where the faces meet at right angles.
fn bevel(a: f64, b: f64, c1: f64, c2: f64) -> f64 {
    let scale = 1.0 / c1.hypot(c2);
    c1 * scale * a + c2 * scale * b - c1 * c2 * scale
}

/// The round union of distances `a` and `b` by radius `r`: the smaller where either is at
/// least `r`, else `r` less the distance from (a, b) to (r, r), whose zero set between two
/// planes is the circle of radius `r` tangent to both.
fn round(a: f64, b: f64, r: f64) -> f64 {
    r.max(a.min(b)) - (r - a).max(0.0).hypot((r - b).max(0.0))
}

/// At every voxel of `a`, its value and `b`'s joined.
fn join_values(
    a: &mut Grid<f32>,
    b: &Grid<f32>,
    operation: Hard,
    join: Join,
) -> Result<(), SdfError> {
    let band = a.field().background();
    let joined = |v: f32, w: f32| voxel_value(operation, join, v, w, band);
    a.par_update_leaves(|t, n, out| -> Result<(), SdfError> {
        match b.topology().locate(t.leaf_origin(n)?) {
            Location::Leaf(m) => {
                let other = b.field().leaf(b.topology(), m)?;
                out.iter_mut().zip(other).for_each(|(v, w)| *v = joined(*v, *w));
            }
            Location::Tile(m, _) => {
                let w = b.field().tile(b.topology(), m)?;
                out.iter_mut().for_each(|v| *v = joined(*v, w));
            }
            Location::Background => {
                let w = b.field().background();
                out.iter_mut().for_each(|v| *v = joined(*v, w));
            }
        }
        Ok(())
    })?;
    set_tiles(a, |o, v| Ok(joined(v, b.value_at(o)?)))
}

/// The edits that give `a` a leaf or a tile wherever `b` has one.
fn added(a: &Topology, b: &Topology) -> Result<Vec<Edit>, SdfError> {
    let mut edits = Vec::new();
    for n in b.leaf_numbers() {
        let o = b.leaf_origin(n)?;
        match a.locate(o) {
            Location::Background => edits.push(Edit::Activate(o)),
            Location::Tile(..) => edits.push(Edit::Split(o)),
            Location::Leaf(_) => {}
        }
    }
    for n in b.tile_numbers() {
        let (_, o) = b.tile(n)?;
        if let Location::Background = a.locate(o) {
            edits.push(Edit::AddTile(o));
        }
    }
    Ok(edits)
}

/// The edits that take `b` out of `a`: a tile of `a` split where `b` has a leaf, and left to
/// the background where `b` has a tile; where `a` is the background nothing changes.
fn taken_out(a: &Topology, b: &Topology) -> Result<Vec<Edit>, SdfError> {
    let mut edits = Vec::new();
    for n in b.leaf_numbers() {
        let o = b.leaf_origin(n)?;
        if let Location::Tile(..) = a.locate(o) {
            edits.push(Edit::Split(o));
        }
    }
    for n in b.tile_numbers() {
        let (_, o) = b.tile(n)?;
        if let Location::Tile(..) = a.locate(o) {
            edits.push(Edit::Split(o));
            edits.push(Edit::Deactivate(o));
        }
    }
    Ok(edits)
}

/// The edits that keep of `a` what lies in `b`: a leaf or a tile of `a` left to the
/// background where `b` is the background, the larger value there being the background's;
/// a tile of `a` split where `b` has a leaf; where `a` is the background, or both hold
/// tiles, nothing changes.
fn kept_in(a: &Topology, b: &Topology) -> Result<Vec<Edit>, SdfError> {
    let mut edits = Vec::new();
    for n in a.leaf_numbers() {
        let o = a.leaf_origin(n)?;
        if let Location::Background = b.locate(o) {
            edits.push(Edit::Deactivate(o));
        }
    }
    for n in a.tile_numbers() {
        let (_, o) = a.tile(n)?;
        match b.locate(o) {
            Location::Background => {
                edits.push(Edit::Split(o));
                edits.push(Edit::Deactivate(o));
            }
            Location::Leaf(_) => edits.push(Edit::Split(o)),
            Location::Tile(..) => {}
        }
    }
    Ok(edits)
}

#[cfg(test)]
mod tests;
