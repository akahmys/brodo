//! Hermite data on levels of grids (ARCHITECTURE.md §4.9, §4.10, ADR-0068): a sign field and
//! crossings a level, a finer one given only where the level above is refined.
//!
//! Level 0 keeps the rules of a set alone. A finer level ends where its region does, where a
//! set alone would have to be outside, so it has rules of its own (docs/formats.md §12.2). Its
//! region is the closed blocks over the refined octants, their upper faces included, whose
//! points and edges belong to the leaves past them. A point of it that no leaf of the level
//! holds has the sign of the level above, at half its coordinates rounded down. An edge of the
//! region has a crossing exactly when its ends' signs, read so, differ, and its owner is then
//! a leaf point; and a point two levels share has one sign. Of an edge outside the region whose
//! far end no leaf holds, only a crossing's own values are checked.
//!
//! ```
//! use brodo::field::Field;
//! use brodo::hermite::{Crossing, Crossings, HermiteLevels};
//! use brodo::levels::Levels;
//! use brodo::topology::Topology;
//!
//! // One point inside, at (2, 2, 2) of level 0 and so (4, 4, 4) of level 1.
//! let empty = Topology::new();
//! let mut e = empty.edit();
//! e.activate([0, 0, 0])?;
//! let (topology, _) = e.commit()?;
//! let part = |t: &Topology, at: usize| -> Result<_, Box<dyn std::error::Error>> {
//!     let n = t.leaf_numbers().next().ok_or("no leaf")?;
//!     let mut signs = Field::new(t, 0_u8);
//!     let place = 73 * at;
//!     signs.leaf_mut(t, n)?[place] = 1;
//!     let mut b = Crossings::builder(t);
//!     let out = |axis: usize, way: f32| {
//!         let mut normal = [0.0; 3];
//!         normal[axis] = way;
//!         Crossing::new(0.5, normal, 0)
//!     };
//!     let axis = |a: usize, step: usize| [(place - step, out(a, -1.0)), (place, out(a, 1.0))];
//!     b.leaf(n, [&axis(0, 1), &axis(1, 8), &axis(2, 64)])?;
//!     Ok((signs, b.build()?))
//! };
//! // The octant at the origin refined, its leaf the one at the origin of level 1.
//! let levels = Levels::of(vec![topology.clone(), topology.clone()])?;
//! let parts = vec![part(levels.topology(0)?, 2)?, part(levels.topology(1)?, 4)?];
//! let set = HermiteLevels::new(levels, parts, vec![])?;
//! assert_eq!(set.crossings(1)?.len(), 6);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use super::{CROSSINGS, Crossings, Owned, plain_names};
use crate::cache::CacheEntry;
use crate::error::{HermiteError, LevelsError};
use crate::field::Field;
use crate::levels::Levels;
use crate::meta::GridMeta;
use std::collections::BTreeMap;

mod check;
mod view;

use check::check_levels;
pub use view::HermiteLevelsView;

/// The format's version (docs/formats.md §12).
const VERSION: &str = "1";
const KEY_VERSION: &str = "brodo.hermite_levels.version";
const KEY_SET: &str = "brodo.hermite_levels.set";
const KEY_FIELD: &str = "brodo.hermite_levels.field";
/// The level of an entry of crossings.
const KEY_LEVEL: &str = "brodo.hermite_levels.level";
const KEY_GROUP: &str = "brodo.hermite_levels.group.";
/// What the format's keys begin with.
const PREFIX: &str = "brodo.hermite_levels.";
/// The field of a sign grid.
const SIGN: &str = "sign";

/// Hermite data on levels, checked whole when made.
#[derive(Debug, Clone)]
pub struct HermiteLevels {
    levels: Levels,
    parts: Vec<(Field<u8>, Crossings)>,
    group_names: Vec<String>,
}

fn keys(set: &str, field: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        (KEY_VERSION.to_owned(), VERSION.to_owned()),
        (KEY_SET.to_owned(), set.to_owned()),
        (KEY_FIELD.to_owned(), field.to_owned()),
    ])
}

impl HermiteLevels {
    /// A set of `parts`, each level's signs and crossings on its topology of `levels`,
    /// coarsest first, with one group table for them all, indexed by id; refused unless it
    /// keeps to docs/formats.md §12.2. A level's error is given with its level
    /// (`HermiteError::OnLevel`); of several broken rules, which is named is not promised. A
    /// refused set's parts are dropped, not handed back.
    pub fn new(
        levels: Levels,
        parts: Vec<(Field<u8>, Crossings)>,
        group_names: Vec<String>,
    ) -> Result<HermiteLevels, HermiteError> {
        let group_names = plain_names(group_names);
        if parts.len() != levels.count() {
            return Err(LevelsError::UnknownLevel(parts.len().min(levels.count())).into());
        }
        let sets = parts
            .iter()
            .enumerate()
            .map(|(level, (signs, crossings))| {
                Owned::new(levels.topology(level)?, signs, crossings)
                    .map_err(|e| HermiteError::OnLevel { level, source: Box::new(e) })
            })
            .collect::<Result<Vec<_>, HermiteError>>()?;
        check_levels(&sets, &levels.masks(), &group_names)?;
        Ok(HermiteLevels { levels, parts, group_names })
    }

    /// The levels the set lies on.
    pub fn levels(&self) -> &Levels {
        &self.levels
    }

    fn part(&self, level: usize) -> Result<&(Field<u8>, Crossings), HermiteError> {
        Ok(self.parts.get(level).ok_or(LevelsError::UnknownLevel(level))?)
    }

    /// Level `level`'s signs, 1 inside, 0 outside. On a level but level 0, a point no leaf
    /// holds has the sign of the level above, not the field's background.
    pub fn signs(&self, level: usize) -> Result<&Field<u8>, HermiteError> {
        Ok(&self.part(level)?.0)
    }

    /// Level `level`'s crossings.
    pub fn crossings(&self, level: usize) -> Result<&Crossings, HermiteError> {
        Ok(&self.part(level)?.1)
    }

    /// Each group's name, by id; empty, every group is 0.
    pub fn group_names(&self) -> &[String] {
        &self.group_names
    }

    /// The cache entries of the set named `set`: a sign grid and an entry of crossings a
    /// level, and the levels' entry of masks, each named as `meta` is (docs/formats.md
    /// §12.1), for a cache file of version 2 or 3, or an archive. `meta` is level 0's, a finer
    /// level's voxel size and transform worked out from it, and may hold no key beginning
    /// `brodo.`. The levels are the set of that name too (`LevelsView::find`): other fields on
    /// them are added by `Levels::entry`.
    pub fn entries(&self, set: &str, meta: &GridMeta) -> Result<Vec<CacheEntry>, HermiteError> {
        let mut out = Vec::with_capacity(2 * self.parts.len() + 1);
        for (level, (signs, crossings)) in self.parts.iter().enumerate() {
            let mut m = self.levels.level_meta(set, level, meta)?;
            m.extra.extend(keys(set, SIGN));
            if level == 0 {
                for (id, name) in self.group_names.iter().enumerate().skip(1) {
                    m.extra.insert(format!("{KEY_GROUP}{id}"), name.clone());
                }
            }
            out.push(CacheEntry::with_reserved_keys(&m, self.levels.topology(level)?, signs)?);
            let mut extra = keys(set, CROSSINGS);
            extra.insert(KEY_LEVEL.to_owned(), level.to_string());
            let bytes = crossings.to_bytes();
            out.push(CacheEntry::bytes_with_reserved_keys(&meta.name, extra, bytes));
        }
        out.push(self.levels.masks_entry(set, &meta.name));
        Ok(out)
    }
}
