//! A field on levels read by voxel (ARCHITECTURE.md §4.10, ADR-0068).

use super::{Levels, coarser, leaf_at};
use crate::error::LevelsError;
use crate::field::{Field, LEAF_VOXELS, Value, local_index};
use crate::topology::{Location, Path, Topology};
use crate::tree::Coord;

/// Reads a field on a set of levels, one `Field` a level, by voxel. A voxel that no leaf of
/// its level holds is read from the level above, at half its coordinates, each rounded down
/// (`coarser`), and so on up to level 0, whose tile or background answers last. So the
/// background of a level but level 0 is never read, and the finest value at a place is had by
/// asking at the finest level.
///
/// It keeps the leaf that answered last, so voxels asked for leaf by leaf are read quickly.
/// Single voxels at random are read quicker by a [`ValueAccessor`](crate::accessor::ValueAccessor)
/// a level. One per thread.
///
/// ```
/// use brodo::field::Field;
/// use brodo::levels::{Levels, LevelsAccessor};
/// use brodo::topology::Topology;
///
/// // A leaf at the origin, its first octant refined.
/// let empty = Topology::new();
/// let mut e = empty.edit();
/// e.activate([0, 0, 0])?;
/// let coarse = e.commit()?.0;
/// let levels = Levels::of(vec![coarse.clone(), coarse])?;
/// let mut fields = Vec::new();
/// for (l, value) in [3.0_f32, 5.0].into_iter().enumerate() {
///     let t = levels.topology(l)?;
///     let mut f = Field::new(t, -1.0);
///     for n in t.leaf_numbers() {
///         f.leaf_mut(t, n)?.fill(value);
///     }
///     fields.push(f);
/// }
///
/// let mut read = LevelsAccessor::new(&levels, &fields)?;
/// assert_eq!(read.get(1, [7, 0, 0])?, (1, 5.0)); // level 1's own leaf
/// assert_eq!(read.get(1, [8, 0, 0])?, (0, 3.0)); // past it: voxel (4, 0, 0) of level 0
/// assert_eq!(read.get(1, [16, 0, 0])?, (0, -1.0)); // past level 0's leaf: its background
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug)]
pub struct LevelsAccessor<'a, T> {
    levels: Vec<Level<'a, T>>,
    /// The region last asked for: its level, and its origin there. Such a region lies in one
    /// leaf, or in none, of every level above, and in one tile, or in none, of level 0, so
    /// what answers for one voxel of it answers for all.
    region: (usize, Coord),
    /// The level that answered there.
    from: usize,
    /// The values of the leaf that holds it; none where a tile or the background does, whose
    /// one value is `other`.
    leaf: Option<&'a [T; LEAF_VOXELS]>,
    other: T,
}

#[derive(Debug)]
struct Level<'a, T> {
    topology: &'a Topology,
    field: &'a Field<T>,
    path: Path,
}

impl<'a, T: Value> LevelsAccessor<'a, T> {
    /// An accessor for `fields`, one a level, coarsest first, each on its level's topology.
    /// Refused if they are not one a level, or one belongs to another topology.
    pub fn new(levels: &'a Levels, fields: &'a [Field<T>]) -> Result<Self, LevelsError> {
        let (expected, found) = (levels.count(), fields.len());
        if expected != found {
            return Err(LevelsError::FieldCount { expected, found });
        }
        let mut each = Vec::new();
        for (topology, field) in levels.topologies.iter().zip(fields) {
            field.belongs_to(topology)?;
            each.push(Level { topology, field, path: Path::default() });
        }
        let other = fields.first().ok_or(LevelsError::NoLevels)?.background();
        let mut out = Self { levels: each, region: (0, [0; 3]), from: 0, leaf: None, other };
        out.find(0, [0; 3])?;
        Ok(out)
    }

    /// The level voxel `v` of level `level` was read from, `level` or one above it, and the
    /// value there. Refused if the set has no such level.
    #[inline]
    pub fn get(&mut self, level: usize, v: Coord) -> Result<(usize, T), LevelsError> {
        if self.region != (level, leaf_at(v)) {
            self.find(level, v)?;
        }
        let w = coarser(v, level - self.from);
        let value = self.leaf.and_then(|values| values.get(local_index(w)));
        Ok((self.from, value.copied().unwrap_or(self.other)))
    }

    /// Finds what answers for the leaf-sized region of level `level` holding `v`, and keeps
    /// it; what was kept stays where the set has no such level.
    #[inline(never)]
    fn find(&mut self, level: usize, v: Coord) -> Result<(), LevelsError> {
        let up = self.levels.get_mut(..=level).unwrap_or_default();
        for (from, l) in up.iter_mut().enumerate().rev() {
            let w = coarser(v, level - from);
            let found = l.topology.locate_on(&mut l.path, w);
            let leaf = match found {
                Location::Leaf(n) => Some(l.field.leaf(l.topology, n)?),
                Location::Tile(..) | Location::Background => None,
            };
            if from == 0 || leaf.is_some() {
                (self.region, self.from) = ((level, leaf_at(v)), from);
                (self.leaf, self.other) = (leaf, l.field.at(found, w));
                return Ok(());
            }
        }
        Err(LevelsError::UnknownLevel(level))
    }
}
