//! Checking a Hermite set (ARCHITECTURE.md §4.9, ADR-0032): every rule `docs/formats.md`
//! §4 states, over a set in memory or read in place, each leaf's points and edges and the
//! faces where tiles and the background meet.

use super::*;
/// The unit step along an axis.
fn step(axis: usize) -> Coord {
    let mut e = [0; 3];
    if let Some(c) = e.get_mut(axis) {
        *c = 1;
    }
    e
}

fn plus(v: Coord, d: Coord) -> Coord {
    let ([a, b, c], [x, y, z]) = (v, d);
    [a.wrapping_add(x), b.wrapping_add(y), c.wrapping_add(z)]
}

fn minus(v: Coord, d: Coord) -> Coord {
    let ([a, b, c], [x, y, z]) = (v, d);
    [a.wrapping_sub(x), b.wrapping_sub(y), c.wrapping_sub(z)]
}

/// The point a step `d` from `v`, forward or back, or nothing beyond the `i32` range, which
/// is the background: sign 0, in no leaf (docs/formats.md §4.2).
fn neighbour(v: Coord, d: Coord, forward: bool) -> Option<Coord> {
    let step = |c: i32, k: i32| if forward { c.checked_add(k) } else { c.checked_sub(k) };
    Some([step(v[0], d[0])?, step(v[1], d[1])?, step(v[2], d[2])?])
}

pub(super) fn violation(at: Option<Coord>, axis: Option<usize>, rule: Rule) -> HermiteError {
    HermiteError::Violation { at, axis: axis.and_then(|a| Axis::ALL.get(a).copied()), rule }
}

/// Refuses a group table whose first name is not `""`, or whose other names are empty or
/// repeated; empty, it stands for `[""]`.
fn check_names(names: &[String]) -> Result<(), HermiteError> {
    let mut seen = BTreeSet::new();
    for (id, name) in names.iter().enumerate() {
        let bad = if id == 0 { !name.is_empty() } else { name.is_empty() || !seen.insert(name) };
        if bad {
            return Err(HermiteError::BadGroupName(u32::try_from(id).unwrap_or(u32::MAX)));
        }
    }
    Ok(())
}

/// A tile's level, origin and sign.
pub(super) type SignTile = (TileLevel, Coord, u8);

/// What the check reads, from a set made in memory or read from a file.
pub(super) trait Source {
    fn leaves(&self) -> Result<Cow<'_, [Coord]>, HermiteError>;
    fn tiles(&self) -> Result<Cow<'_, [SignTile]>, HermiteError>;
    /// The number of the leaf holding the voxel, if one does.
    fn leaf_at(&self, v: Coord) -> Result<Option<u32>, HermiteError>;
    /// Whether a node holds the voxel's region of `level`.
    fn holds_node(&self, level: TileLevel, v: Coord) -> Result<bool, HermiteError>;
    fn sign_at(&self, v: Coord) -> Result<u8, HermiteError>;
    fn sign_leaf(&self, n: u32) -> Result<&[u8; LEAF_VOXELS], HermiteError>;
    /// The crossing on the edge along `axis` of leaf `n`'s point at `place`, if it holds one.
    fn crossing(&self, axis: usize, n: u32, place: usize)
    -> Result<Option<Crossing>, HermiteError>;
    fn sign_background(&self) -> u8;
}

/// Checks one crossed edge's values.
fn check_crossing(c: Crossing, axis: usize, lower_inside: bool, groups: usize) -> Result<(), Rule> {
    let Crossing { fraction, normal, group } = c;
    if !(0.0..=1.0).contains(&fraction) {
        return Err(Rule::Fraction);
    }
    let length = normal.iter().map(|x| f64::from(*x) * f64::from(*x)).sum::<f64>().sqrt();
    let near = (length - 1.0).abs().partial_cmp(&NORMAL_TOLERANCE);
    if !matches!(near, Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)) {
        return Err(Rule::NormalLength);
    }
    let along = normal.get(axis).copied().unwrap_or(0.0);
    if (lower_inside && along < 0.0) || (!lower_inside && along > 0.0) {
        return Err(Rule::NormalInward);
    }
    if usize::try_from(group).map_or(true, |g| g >= groups) {
        return Err(Rule::UnnamedGroup);
    }
    Ok(())
}

/// The voxel at index `i` of a leaf at `origin`, x fastest.
fn voxel(origin: Coord, i: usize) -> Coord {
    let i = i32::try_from(i).unwrap_or(0);
    plus(origin, [i & 7, i >> 3 & 7, i >> 6])
}

/// Checks a set against the format (ADR-0032).
pub(super) fn check(s: &impl Source, names: &[String]) -> Result<(), HermiteError> {
    check_names(names)?;
    check_signs(s)?;
    // Tiles' faces before leaves, so that a change only a tile's face meets is the one
    // reported.
    for (level, origin, sign) in s.tiles()?.iter() {
        check_tile_faces(s, *level, *origin, *sign)?;
    }
    // Alone, a set has a sign at every point, the background's beyond the range.
    check_leaves(s, names, &|far, _| Ok(Some(far.map_or(Ok(0), |w| s.sign_at(w))?)))
}

/// Refuses a sign other than 0 or 1, and a background other than 0.
pub(super) fn check_signs(s: &impl Source) -> Result<(), HermiteError> {
    if s.sign_background() != 0 {
        return Err(violation(None, None, Rule::Sign));
    }
    let tiles = s.tiles()?;
    for (_, origin, sign) in tiles.iter() {
        if *sign > 1 {
            return Err(violation(Some(*origin), None, Rule::Sign));
        }
    }
    let leaves = s.leaves()?;
    for (n, origin) in (0_u32..).zip(leaves.iter()) {
        let bad = s.sign_leaf(n)?.iter().position(|sign| *sign > 1);
        if let Some(i) = bad {
            return Err(violation(Some(voxel(*origin, i)), None, Rule::Sign));
        }
    }
    Ok(())
}

/// The sign at the far end of an edge from a leaf's point, given that end, none beyond the
/// range of coordinates, and the edge's lower end, likewise; none where the rules ask nothing
/// of the edge.
pub(super) type Far<'a> =
    dyn Fn(Option<Coord>, Option<Coord>) -> Result<Option<u8>, HermiteError> + 'a;

/// Checks every leaf's points and edges, the signs beyond a leaf read by `far`.
pub(super) fn check_leaves(
    s: &impl Source,
    names: &[String],
    far: &Far<'_>,
) -> Result<(), HermiteError> {
    for (n, origin) in (0_u32..).zip(s.leaves()?.iter()) {
        check_leaf(s, n, *origin, names.len().max(1), far)?;
    }
    Ok(())
}

/// Checks a leaf's points: the crossings they own, and that an edge into the leaf from a
/// point outside every leaf crosses nothing.
fn check_leaf(
    s: &impl Source,
    n: u32,
    origin: Coord,
    groups: usize,
    far: &Far<'_>,
) -> Result<(), HermiteError> {
    let signs = s.sign_leaf(n)?;
    let within = |v: Coord| minus(v, origin).iter().all(|c| (0..8).contains(c));
    for axis in 0..3 {
        let e = step(axis);
        for (i, sign) in signs.iter().enumerate() {
            let v = voxel(origin, i);
            let crossing = s.crossing(axis, n, i)?;
            let beyond = match neighbour(v, e, true) {
                Some(w) if within(w) => signs.get(local_index(w)).copied(),
                w => far(w, Some(v))?,
            };
            match (crossing, beyond.map(|b| b == *sign)) {
                (None, Some(true) | None) => {}
                (Some(c), Some(false) | None) => check_crossing(c, axis, *sign == 1, groups)
                    .map_err(|rule| violation(Some(v), Some(axis), rule))?,
                (Some(_), Some(true)) | (None, Some(false)) => {
                    return Err(violation(Some(v), Some(axis), Rule::NoCrossing));
                }
            }
            // The point before v owns the edge into it; beyond the range it is the
            // background, which owns nothing, and the error names v.
            let u = neighbour(v, e, false);
            let owned = match u {
                Some(u) => within(u) || s.leaf_at(u)?.is_some(),
                None => false,
            };
            if !owned && far(u, u)?.is_some_and(|b| b != *sign) {
                return Err(violation(u.or(Some(v)), Some(axis), Rule::Owner));
            }
        }
    }
    Ok(())
}

/// Checks that no edge a tile's point owns, or that reaches the tile from outside every
/// leaf, crosses anything. Edges between a tile and a leaf are the leaf's to check. Across
/// each face, the region of the tile's level beyond it is one value unless a node holds it,
/// and then each of the node's regions along the face is checked in turn, so the work
/// follows the nodes the face touches, not its area.
fn check_tile_faces(
    s: &impl Source,
    level: TileLevel,
    origin: Coord,
    sign: u8,
) -> Result<(), HermiteError> {
    let far = level.edge() - 1;
    for axis in 0..3 {
        let e = step(axis);
        // The tile's upper face owns the edges out of it; the point below its lower face
        // owns the edges into it. Beyond the range lies the background, sign 0, in no leaf;
        // the error then names the tile's point.
        let upper = plus(origin, e.map(|c| c * far));
        let face = Face { axis, sign, forward: true };
        match neighbour(upper, e, true) {
            Some(o) => face.check_region(s, level, o)?,
            None if sign != 0 => return Err(violation(Some(upper), Some(axis), Rule::Owner)),
            None => {}
        }
        let face = Face { forward: false, ..face };
        match neighbour(origin, e, false) {
            Some(o) => face.check_region(s, level, o)?,
            None if sign != 0 => return Err(violation(Some(origin), Some(axis), Rule::Owner)),
            None => {}
        }
    }
    Ok(())
}

/// The outside of one face of a tile: the voxels beyond it along `axis`, after it if
/// `forward`, which must have the tile's `sign` wherever no leaf holds them.
#[derive(Clone, Copy)]
struct Face {
    axis: usize,
    sign: u8,
    forward: bool,
}

impl Face {
    /// Checks the voxels beyond the face in the region of `level` whose corner is `at`.
    // Bounded recursion: each call goes one tile level finer, root to upper to lower, so
    // three deep at most.
    fn check_region(
        self,
        s: &impl Source,
        level: TileLevel,
        at: Coord,
    ) -> Result<(), HermiteError> {
        if !s.holds_node(level, at)? {
            if s.sign_at(at)? == self.sign {
                return Ok(());
            }
            let e = step(self.axis);
            let owner = if self.forward { minus(at, e) } else { at };
            return Err(violation(Some(owner), Some(self.axis), Rule::Owner));
        }
        let finer = match level {
            TileLevel::Root => TileLevel::Upper,
            TileLevel::Upper => TileLevel::Lower,
            // A leaf's edges to a tile are the leaf's to check.
            TileLevel::Lower => return Ok(()),
        };
        let [a, b] = [step((self.axis + 1) % 3), step((self.axis + 2) % 3)];
        let edge = usize::try_from(finer.edge()).unwrap_or(usize::MAX);
        for i in (0..level.edge()).step_by(edge) {
            for j in (0..level.edge()).step_by(edge) {
                self.check_region(s, finer, plus(at, plus(a.map(|c| c * i), b.map(|c| c * j))))?;
            }
        }
        Ok(())
    }
}
