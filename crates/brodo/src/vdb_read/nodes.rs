//! A grid's tree read (docs/formats.md §9.4 to §9.6): its topology, each node's masks and
//! places, and the values of its nodes and leaves, each counted against the read's limit.

use super::compression::stored;
use super::*;

/// A leaf's origin and value mask, from the topology.
pub(super) type LeafMask = (Coord, Vec<u64>);

/// The topology (docs/formats.md §9.4, §9.7 rule 6): the background, the tiles kept, and
/// each leaf's origin and value mask in the file's order.
pub(super) fn topology<T: Value>(
    c: &mut Cursor<'_>,
    flags: u32,
    budget: &mut Budget,
) -> Result<(T, Tree<T>, Vec<LeafMask>), VdbError> {
    if c.i32("buffer count")? != 1 {
        return Err(VdbError::Malformed("buffer count"));
    }
    let background = c.value::<T>("background")?;
    let mut tree = Tree { tiles: BTreeMap::new() };
    let mut leaves = Vec::new();
    let (tiles, uppers) = (c.u32("root's tile count")?, c.u32("root's node count")?);
    let mut origins = BTreeSet::new();
    for _ in 0..tiles {
        let o = root_origin(c, &mut origins)?;
        let value = c.value::<T>("root tile")?;
        let active = match c.u8("root tile")? {
            0 => false,
            1 => true,
            _ => return Err(VdbError::Malformed("root tile")),
        };
        if active || !value.same(background) {
            budget.take(TILE)?;
            tree.tiles.insert((TileLevel::Root, o), value);
        }
    }
    let node = Node { flags, background };
    for _ in 0..uppers {
        let o = root_origin(c, &mut origins)?;
        budget.take(UPPER_NODE)?;
        node.upper(c, o, &mut tree, &mut leaves, budget)?;
    }
    Ok((background, tree, leaves))
}

/// An origin at the root, a multiple of its edge, refused if seen before.
fn root_origin(c: &mut Cursor<'_>, seen: &mut BTreeSet<Coord>) -> Result<Coord, VdbError> {
    let o = [c.i32("origin")?, c.i32("origin")?, c.i32("origin")?];
    if o.iter().any(|x| x % ROOT_EDGE != 0) || !seen.insert(o) {
        return Err(VdbError::Malformed("root's origin"));
    }
    Ok(o)
}

/// A node's level: log₂ of its side in places, of a child's edge, and its tiles' level.
#[derive(Clone, Copy)]
struct Level {
    log: u32,
    child: u32,
    level: TileLevel,
}

/// What every node of a grid reads its values with.
struct Node<T> {
    flags: u32,
    background: T,
}

impl<T: Value> Node<T> {
    /// An upper node at `origin`, then its lower nodes.
    fn upper(
        &self,
        c: &mut Cursor<'_>,
        origin: Coord,
        tree: &mut Tree<T>,
        leaves: &mut Vec<LeafMask>,
        budget: &mut Budget,
    ) -> Result<(), VdbError> {
        let upper = Level { log: UPPER_LOG, child: UPPER_CHILD, level: TileLevel::Upper };
        let lower = Level { log: LOWER_LOG, child: LOWER_CHILD, level: TileLevel::Lower };
        for o in self.places(c, origin, &upper, LOWER_NODE, tree, budget)? {
            for lo in self.places(c, o, &lower, T::LEAF, tree, budget)? {
                leaves.push((lo, c.mask(512, "leaf mask")?));
            }
        }
        Ok(())
    }

    /// A node's masks and values (docs/formats.md §9.5): its tiles kept into `tree`, and its
    /// children's origins returned in place order, each child counted at `charge`.
    fn places(
        &self,
        c: &mut Cursor<'_>,
        origin: Coord,
        at: &Level,
        charge: u64,
        tree: &mut Tree<T>,
        budget: &mut Budget,
    ) -> Result<Vec<Coord>, VdbError> {
        let Level { log, child, level } = *at;
        let n = 1_usize << (3 * log);
        let children = c.mask(n, "child mask")?;
        let active = c.mask(n, "value mask")?;
        let values = node_values::<T>(c, n, &active, self.flags, self.background)?;
        let mut out = Vec::new();
        for (p, v) in values.into_iter().enumerate() {
            let o = place_origin(origin, p, log, child)?;
            if bit(&children, p) {
                budget.take(charge)?;
                out.push(o);
            } else if bit(&active, p) || !v.same(self.background) {
                budget.take(TILE)?;
                tree.tiles.insert((level, o), v);
            }
        }
        Ok(out)
    }
}

/// The origin of place `p` of a node at `origin`, z fastest (docs/formats.md §9.4).
fn place_origin(origin: Coord, p: usize, log: u32, child: u32) -> Result<Coord, VdbError> {
    let side = (1_usize << log) - 1;
    let local = [p >> (2 * log), (p >> log) & side, p & side];
    let mut out = origin;
    for (o, l) in out.iter_mut().zip(local) {
        let step = i32::try_from(l << child).map_err(|_| VdbError::Malformed("origin"))?;
        *o = o.checked_add(step).ok_or(VdbError::Malformed("origin"))?;
    }
    Ok(out)
}

/// A node's `places` values, as `values` reads them, in place order.
fn node_values<T: Value>(
    c: &mut Cursor<'_>,
    places: usize,
    mask: &[u64],
    flags: u32,
    background: T,
) -> Result<Vec<T>, VdbError> {
    let mut out = Vec::with_capacity(places);
    values(c, places, mask, flags, background, |_, v| {
        out.push(v);
        Ok(())
    })?;
    Ok(out)
}

/// A node's `places` values (docs/formats.md §9.8), `mask` its active places, each given
/// to `put` with its place, in place order.
pub(super) fn values<T: Value>(
    c: &mut Cursor<'_>,
    places: usize,
    mask: &[u64],
    flags: u32,
    background: T,
    mut put: impl FnMut(usize, T) -> Result<(), VdbError>,
) -> Result<(), VdbError> {
    let indicator = c.u8("indicator")?;
    let inactive = match indicator {
        0 | 1 | 3 | 6 => 0,
        2 | 4 => 1,
        5 => 2,
        _ => return Err(VdbError::Malformed("indicator")),
    };
    let stored_inactive = (0..inactive)
        .map(|_| c.value::<T>("inactive value"))
        .collect::<Result<Vec<T>, VdbError>>()?;
    let select =
        if (3..=5).contains(&indicator) { c.mask(places, "selection mask")? } else { Vec::new() };
    let all = indicator == 6 || flags & ACTIVE_MASK == 0;
    let active: u32 = mask.iter().map(|w| w.count_ones()).sum();
    let count = if all {
        places
    } else {
        usize::try_from(active).map_err(|_| VdbError::Malformed("values"))?
    };
    let raw = count.checked_mul(T::SIZE).ok_or(VdbError::Malformed("values"))?;
    let data = stored(c, raw, flags)?;
    let mut stored = (0..count).map(|k| data.get(k * T::SIZE..(k + 1) * T::SIZE).and_then(T::get));
    let first = stored_inactive.first().copied().unwrap_or(background);
    let second = stored_inactive.get(1).copied().unwrap_or(background);
    for p in 0..places {
        let v = if all || bit(mask, p) {
            stored.next().flatten().ok_or(VdbError::Malformed("values"))?
        } else {
            let s = bit(&select, p);
            match indicator {
                0 => background,
                1 => background.neg(),
                2 => first,
                3 if s => background,
                3 => background.neg(),
                4 if s => background,
                4 => first,
                5 if s => second,
                _ => first,
            }
        };
        put(p, v)?;
    }
    Ok(())
}
