//! Hermite data on levels read in place from a cache file: its entries found by their keys,
//! and the whole checked when found (docs/formats.md §12.2).

use super::super::view::{ViewCrossings, Viewed, group_table, sparse};
use super::super::{CROSSINGS, Crossing};
use super::check::check_levels;
use super::{
    HermiteLevels, KEY_FIELD, KEY_GROUP, KEY_LEVEL, KEY_SET, KEY_VERSION, PREFIX, SIGN, VERSION,
};
use crate::cache::{CacheFile, GridEntry};
use crate::error::{HermiteError, LevelsError};
use crate::levels::{self, LevelsView, number};
use crate::topology::LeafNumber;
use crate::tree::Axis;
use crate::view::GridView;
use std::collections::BTreeMap;

/// Hermite data on levels in a cache file, checked whole when found.
#[derive(Debug, Clone)]
pub struct HermiteLevelsView<'a> {
    levels: LevelsView<'a>,
    parts: Vec<(GridView<'a, u8>, ViewCrossings<'a>)>,
    group_names: Vec<String>,
}

/// Whether an entry is of the set named `set`; one that is states this version and `field`,
/// and holds no key of the format's but those every entry has and those `own` names.
fn is_of(
    extra: &BTreeMap<String, String>,
    set: &str,
    field: &str,
    own: fn(&str) -> bool,
) -> Result<bool, HermiteError> {
    let text = |key: &str| extra.get(key).map(String::as_str);
    if text(KEY_SET) != Some(set) {
        return Ok(false);
    }
    if text(KEY_VERSION) != Some(VERSION) {
        let version = text(KEY_VERSION).unwrap_or_default();
        return Err(HermiteError::UnsupportedVersion(version.to_owned()));
    }
    if text(KEY_FIELD) != Some(field) {
        return Err(HermiteError::UnknownField(text(KEY_FIELD).unwrap_or_default().to_owned()));
    }
    let every = [KEY_VERSION, KEY_SET, KEY_FIELD];
    let other = |k: &&String| k.starts_with(PREFIX) && !every.contains(&k.as_str()) && !own(k);
    match extra.keys().find(other) {
        Some(key) => Err(HermiteError::ReservedKey(key.clone())),
        None => Ok(true),
    }
}

/// The set's sign grids by level, each one of the set of levels of the same name.
fn sign_grids<'a>(
    file: &'a CacheFile,
    set: &str,
) -> Result<BTreeMap<usize, GridEntry<'a>>, HermiteError> {
    let mut found = BTreeMap::new();
    for g in file.grids() {
        let extra = &g.meta().extra;
        if !is_of(extra, set, SIGN, |k| k.starts_with(KEY_GROUP))? {
            continue;
        }
        if extra.get(levels::KEY_SET).map(String::as_str) != Some(set) {
            return Err(LevelsError::BadKey(levels::KEY_SET.to_owned()).into());
        }
        let level = number(extra, levels::KEY_LEVEL)?;
        if let Some(key) = extra.keys().find(|k| level != 0 && k.starts_with(KEY_GROUP)) {
            return Err(HermiteError::BadGroupKey(key.clone()));
        }
        if found.insert(level, g).is_some() {
            return Err(HermiteError::Twice(SIGN));
        }
    }
    Ok(found)
}

/// The bytes of the set's entries of crossings, by level, each below `count`.
fn crossings<'a>(
    file: &'a CacheFile,
    set: &str,
    count: usize,
) -> Result<BTreeMap<usize, &'a [u8]>, HermiteError> {
    let mut found = BTreeMap::new();
    for b in file.bytes_entries() {
        if !is_of(b.extra, set, CROSSINGS, |k| k == KEY_LEVEL)? {
            continue;
        }
        let level = number(b.extra, KEY_LEVEL)?;
        if level >= count {
            return Err(LevelsError::UnknownLevel(level).into());
        }
        if found.insert(level, b.bytes).is_some() {
            return Err(HermiteError::Twice(CROSSINGS));
        }
    }
    Ok(found)
}

impl<'a> HermiteLevelsView<'a> {
    /// The set named `set` in `file`, found by its keys and checked whole, its levels too, as
    /// docs/formats.md §12.2 states; of several broken rules, which is named is not promised.
    pub fn find(file: &'a CacheFile, set: &str) -> Result<HermiteLevelsView<'a>, HermiteError> {
        let levels = LevelsView::find(file, set)?;
        let signs = sign_grids(file, set)?;
        let crossings = crossings(file, set, levels.count())?;
        let mut parts = Vec::with_capacity(levels.count());
        let mut group_names = Vec::new();
        for level in 0..levels.count() {
            let g = signs.get(&level).ok_or(HermiteError::Missing(SIGN))?;
            let bytes = crossings.get(&level).ok_or(HermiteError::Missing(CROSSINGS))?;
            if level == 0 {
                group_names = group_table(g.meta(), KEY_GROUP)?;
            }
            let view: GridView<'a, u8> = g.view()?;
            let held = sparse(bytes, view.leaf_count())?;
            parts.push((view, held));
        }
        let sets = parts.iter().map(|(s, c)| Viewed::new(s, c)).collect::<Result<Vec<_>, _>>()?;
        check_levels(&sets, levels.masks(), &group_names)?;
        drop(sets);
        Ok(HermiteLevelsView { levels, parts, group_names })
    }

    /// The names of the sets `file` holds, each once, in the order of the first entry stating
    /// it, its grids before its entries of bytes; each is found, or refused, by `find`.
    pub fn names(file: &CacheFile) -> Vec<String> {
        let grids = file.grids().into_iter().map(|g| &g.meta().extra);
        let bytes = file.bytes_entries().into_iter().map(|b| b.extra);
        let mut names: Vec<String> = Vec::new();
        for name in grids.chain(bytes).filter_map(|extra| extra.get(KEY_SET)) {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    }

    /// The levels the set lies on.
    pub fn levels(&self) -> &LevelsView<'a> {
        &self.levels
    }

    fn part(&self, level: usize) -> Result<&(GridView<'a, u8>, ViewCrossings<'a>), HermiteError> {
        Ok(self.parts.get(level).ok_or(LevelsError::UnknownLevel(level))?)
    }

    /// Level `level`'s signs, as `HermiteLevels::signs` gives them.
    pub fn signs(&self, level: usize) -> Result<&GridView<'a, u8>, HermiteError> {
        Ok(&self.part(level)?.0)
    }

    /// The crossing on the edge along `axis` of level `level`'s leaf `leaf`'s point at
    /// `place` (x + 8y + 64z), if the edge holds one: none for a leaf the level has not or a
    /// place past 511.
    pub fn crossing(
        &self,
        level: usize,
        leaf: LeafNumber,
        axis: Axis,
        place: usize,
    ) -> Result<Option<Crossing>, HermiteError> {
        self.part(level)?.1.ask(leaf, axis, place)
    }

    /// Each group's name, by id; empty, every group is 0.
    pub fn group_names(&self) -> &[String] {
        &self.group_names
    }

    /// The set as [`HermiteLevels`], its levels and signs thawed and its crossings copied.
    pub fn to_hermite_levels(&self) -> Result<HermiteLevels, HermiteError> {
        let levels = self.levels.to_levels()?;
        let mut parts = Vec::with_capacity(self.parts.len());
        for (level, (signs, crossings)) in self.parts.iter().enumerate() {
            let t = levels.topology(level)?;
            parts.push((signs.thaw_on(t)?, crossings.thaw(t)?));
        }
        HermiteLevels::new(levels, parts, self.group_names.clone())
    }
}
