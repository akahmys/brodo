//! A set of levels' cache entries (docs/formats.md §11.1): each level's grids, and the entry
//! of bytes holding the masks.

use std::collections::BTreeMap;

use super::Levels;
use crate::cache::{CacheEntry, reserved};
use crate::error::LevelsError;
use crate::field::{Field, Stored};
use crate::meta::GridMeta;

/// The format's version, in each entry's `brodo.levels.version`.
pub(super) const VERSION: &str = "1";
pub(super) const KEY_VERSION: &str = "brodo.levels.version";
pub(crate) const KEY_SET: &str = "brodo.levels.set";
/// A grid's level.
pub(crate) const KEY_LEVEL: &str = "brodo.levels.level";
/// The number of levels, on the entry of masks.
pub(super) const KEY_COUNT: &str = "brodo.levels.count";
/// What the format's keys begin with.
pub(super) const PREFIX: &str = "brodo.levels.";

/// The metadata of the level below the one `meta` is of: half the voxel size, corners
/// aligned.
pub(super) fn halved(meta: &GridMeta) -> GridMeta {
    let mut m = meta.clone();
    for size in &mut m.voxel_size {
        *size *= 0.5;
    }
    for [x, y, z, _] in &mut m.transform {
        for scale in [x, y, z] {
            *scale *= 0.5;
        }
    }
    m
}

fn keys(set: &str, key: &str, number: usize) -> [(String, String); 3] {
    [
        (KEY_VERSION.to_owned(), VERSION.to_owned()),
        (KEY_SET.to_owned(), set.to_owned()),
        (key.to_owned(), number.to_string()),
    ]
}

impl Levels {
    /// The cache entry of a field on level `level`, one of the set named `set`. `meta` is
    /// level 0's, whatever the level: a finer level's voxel size and transform are worked out
    /// from it, and its name and free pairs are kept. It may hold no key beginning `brodo.`,
    /// the SDF convention's included, a level's region alone not being an SDF by it.
    pub fn entry<T: Stored>(
        &self,
        set: &str,
        level: usize,
        meta: &GridMeta,
        field: &Field<T>,
    ) -> Result<CacheEntry, LevelsError> {
        let m = self.level_meta(set, level, meta)?;
        Ok(CacheEntry::with_reserved_keys(&m, self.topology(level)?, field)?)
    }

    /// Level `level`'s metadata in the set named `set`, worked out from level 0's, `meta`,
    /// with the format's keys.
    pub(crate) fn level_meta(
        &self,
        set: &str,
        level: usize,
        meta: &GridMeta,
    ) -> Result<GridMeta, LevelsError> {
        self.topology(level)?;
        if let Some(key) = meta.extra.keys().find(|k| reserved(k)) {
            return Err(LevelsError::ReservedKey(key.clone()));
        }
        let mut m = (0..level).fold(meta.clone(), |m, _| halved(&m));
        m.extra.extend(keys(set, KEY_LEVEL, level));
        Ok(m)
    }

    /// The cache entry of the masks of the set named `set`, itself named `name`: with one
    /// grid or more a level (`entry`), in any order, it makes the set in a cache file of
    /// version 2 or 3, or an archive.
    pub fn masks_entry(&self, set: &str, name: &str) -> CacheEntry {
        let extra = BTreeMap::from(keys(set, KEY_COUNT, self.count()));
        CacheEntry::bytes_with_reserved_keys(name, extra, self.masks.concat())
    }
}
