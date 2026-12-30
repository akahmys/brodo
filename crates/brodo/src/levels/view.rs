//! A set of levels read in place from a cache file: its entries found by their keys, and the
//! whole checked when found (docs/formats.md §11.2).

use super::Levels;
use super::check::{Shape, check};
use super::file::{KEY_COUNT, KEY_LEVEL, KEY_SET, KEY_VERSION, PREFIX, VERSION, halved};
use crate::cache::{BytesEntry, CacheFile, GridEntry};
use crate::error::LevelsError;
use crate::field::{ForType, Stored, with_type};
use crate::meta::GridMeta;
use crate::topology::{LeafNumber, Topology};
use crate::tree::{Coord, TileLevel};
use crate::view::ViewLocation;
use std::collections::BTreeMap;

/// A set of levels in a cache file, checked whole when found.
#[derive(Debug, Clone)]
pub struct LevelsView<'a> {
    /// Each level's grids, in the file's order.
    grids: Vec<Vec<GridEntry<'a>>>,
    /// The masks of each level but the finest.
    masks: Vec<&'a [u8]>,
    full: bool,
}

/// A grid's leaves and tiles, whatever its values' type.
#[derive(PartialEq)]
struct Regions {
    leaves: Vec<Coord>,
    tiles: Vec<(TileLevel, Coord)>,
}

struct RegionsOf<'a>(GridEntry<'a>);

impl ForType for RegionsOf<'_> {
    type Out = Result<Regions, LevelsError>;
    fn run<T: Stored>(self) -> Self::Out {
        let regions = self.0.view::<T>()?.regions()?;
        let tiles = regions.tiles().iter().map(|(level, o, _)| (*level, *o)).collect();
        Ok(Regions { leaves: regions.leaves().to_vec(), tiles })
    }
}

/// A level as the check takes it, its leaves found through `grid`.
struct ShapeOf<'a, 'b>(GridEntry<'a>, &'b Regions);

impl<'a: 'b, 'b> ForType for ShapeOf<'a, 'b> {
    type Out = Result<Shape<'b>, LevelsError>;
    fn run<T: Stored>(self) -> Self::Out {
        let view = self.0.view::<T>()?;
        Ok(Shape {
            leaves: &self.1.leaves,
            tiles: self.1.tiles.len(),
            locate: Box::new(move |v| {
                Ok(match view.locate(v)? {
                    ViewLocation::Leaf(n) => Some(n),
                    ViewLocation::Tile(..) | ViewLocation::Background => None,
                })
            }),
        })
    }
}

struct TopologyOf<'a>(GridEntry<'a>);

impl ForType for TopologyOf<'_> {
    type Out = Result<Topology, LevelsError>;
    fn run<T: Stored>(self) -> Self::Out {
        Ok(self.0.view::<T>()?.thaw()?.0)
    }
}

/// The number the pair `key` holds, in decimal with no leading zero.
pub(crate) fn number(extra: &BTreeMap<String, String>, key: &str) -> Result<usize, LevelsError> {
    let bad = || LevelsError::BadKey(key.to_owned());
    let text = extra.get(key).ok_or_else(bad)?;
    let n: usize = text.parse().map_err(|_| bad())?;
    if n.to_string() == *text { Ok(n) } else { Err(bad()) }
}

/// Whether an entry is of the set named `set`; one that is states this version and holds no
/// key of the format's but `own` and those every entry has.
fn is_of(extra: &BTreeMap<String, String>, set: &str, own: &str) -> Result<bool, LevelsError> {
    if extra.get(KEY_SET).map(String::as_str) != Some(set) {
        return Ok(false);
    }
    let version = extra.get(KEY_VERSION).map(String::as_str).unwrap_or_default();
    if version != VERSION {
        return Err(LevelsError::UnsupportedVersion(version.to_owned()));
    }
    let ours = [KEY_VERSION, KEY_SET, own];
    match extra.keys().find(|k| k.starts_with(PREFIX) && !ours.contains(&k.as_str())) {
        Some(key) => Err(LevelsError::BadKey(key.clone())),
        None => Ok(true),
    }
}

/// The set's one entry of masks.
fn masks_of<'a>(file: &'a CacheFile, set: &str) -> Result<BytesEntry<'a>, LevelsError> {
    let mut found = None;
    for b in file.bytes_entries() {
        if is_of(b.extra, set, KEY_COUNT)? && found.replace(b).is_some() {
            return Err(LevelsError::TwoMasks);
        }
    }
    found.ok_or_else(|| LevelsError::Missing("entry of masks".to_owned()))
}

/// Whether two grids lie alike: one unit, and one voxel size and transform by their bits.
fn same_place(a: &GridMeta, b: &GridMeta) -> bool {
    let bits = |m: &GridMeta| {
        let numbers = m.voxel_size.iter().chain(m.transform.iter().flatten());
        numbers.map(|x| x.to_bits()).collect::<Vec<_>>()
    };
    a.unit == b.unit && bits(a) == bits(b)
}

impl<'a> LevelsView<'a> {
    /// The set named `set` in `file`, found by its keys and checked whole, as docs/formats.md
    /// §11.2 states; of several broken rules, which is named is not promised.
    pub fn find(file: &'a CacheFile, set: &str) -> Result<LevelsView<'a>, LevelsError> {
        let entry = masks_of(file, set)?;
        let count = number(entry.extra, KEY_COUNT)?;
        if count == 0 {
            return Err(LevelsError::NoLevels);
        }
        let mut by_level: BTreeMap<usize, Vec<GridEntry<'a>>> = BTreeMap::new();
        for g in file.grids() {
            if is_of(&g.meta().extra, set, KEY_LEVEL)? {
                let level = number(&g.meta().extra, KEY_LEVEL)?;
                if level >= count {
                    return Err(LevelsError::UnknownLevel(level));
                }
                by_level.entry(level).or_default().push(g);
            }
        }
        // A level without a grid leaves fewer than the count, which may be any number.
        if by_level.len() != count {
            let gap = by_level.keys().zip(0..).find(|(l, i)| *l != i).map(|(_, i)| i);
            let level = gap.unwrap_or(by_level.len());
            return Err(LevelsError::Missing(format!("grid of level {level}")));
        }
        let grids: Vec<Vec<GridEntry<'a>>> = by_level.into_values().collect();
        check_places(&grids)?;
        let regions = check_regions(&grids)?;
        let masks = split(entry.bytes, &regions)?;
        let shapes = grids
            .iter()
            .filter_map(|level| level.first())
            .zip(&regions)
            .map(|(g, r)| with_type(g.value_type(), ShapeOf(*g, r)))
            .collect::<Result<Vec<_>, _>>()?;
        let full = check(&shapes, &masks)?.is_none();
        drop(shapes);
        Ok(LevelsView { grids, masks, full })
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

    /// The masks of each level but the finest.
    pub(crate) fn masks(&self) -> &[&'a [u8]] {
        &self.masks
    }

    /// The number of levels, at least 1.
    pub fn count(&self) -> usize {
        self.grids.len()
    }

    /// Level `level`'s grids, in the file's order, all on one topology; at least one.
    pub fn grids(&self, level: usize) -> Result<&[GridEntry<'a>], LevelsError> {
        self.grids.get(level).map(Vec::as_slice).ok_or(LevelsError::UnknownLevel(level))
    }

    /// Leaf `leaf` of level `level`'s refined octants, as `Levels::refined` gives them; 0 for
    /// a leaf the level has not.
    pub fn refined(&self, level: usize, leaf: LeafNumber) -> Result<u8, LevelsError> {
        self.grids(level)?;
        let marks = self.masks.get(level);
        Ok(marks.and_then(|m| m.get(leaf.get() as usize)).copied().unwrap_or(0))
    }

    /// Whether every marked octant holds its leaf and no leaf lies past the marks, as
    /// `Levels::is_full` says.
    pub fn is_full(&self) -> bool {
        self.full
    }

    /// The set as [`Levels`], each level's topology thawed. `GridView::thaw_on` then thaws
    /// each of a level's grids on `Levels::topology`.
    pub fn to_levels(&self) -> Result<Levels, LevelsError> {
        let topologies = self
            .grids
            .iter()
            .filter_map(|level| level.first())
            .map(|g| with_type(g.value_type(), TopologyOf(*g)))
            .collect::<Result<Vec<_>, _>>()?;
        Levels::new(topologies, self.masks.iter().map(|m| m.to_vec()).collect())
    }
}

/// Rule 3: a level's grids lie alike, and as the level above's halved.
fn check_places(grids: &[Vec<GridEntry<'_>>]) -> Result<(), LevelsError> {
    let mut expected: Option<GridMeta> = None;
    for (l, level) in grids.iter().enumerate() {
        for g in level {
            let at = expected.get_or_insert_with(|| g.meta().clone());
            if !same_place(at, g.meta()) {
                return Err(LevelsError::Spacing(l));
            }
        }
        expected = expected.as_ref().map(halved);
    }
    Ok(())
}

/// Rule 2: a level's grids hold the same leaves and tiles; each level's.
fn check_regions(grids: &[Vec<GridEntry<'_>>]) -> Result<Vec<Regions>, LevelsError> {
    let mut out = Vec::with_capacity(grids.len());
    for (l, level) in grids.iter().enumerate() {
        let mut first: Option<Regions> = None;
        for g in level {
            let regions = with_type(g.value_type(), RegionsOf(*g))?;
            if first.as_ref().is_some_and(|f| *f != regions) {
                return Err(LevelsError::OtherTopology(l));
            }
            first.get_or_insert(regions);
        }
        out.extend(first);
    }
    Ok(out)
}

/// Rule 4: the entry's bytes cut into a mask a leaf for each level but the finest.
fn split<'a>(bytes: &'a [u8], levels: &[Regions]) -> Result<Vec<&'a [u8]>, LevelsError> {
    let (mut rest, mut out) = (bytes, Vec::new());
    for r in levels.iter().take(levels.len().saturating_sub(1)) {
        let (masks, after) = rest.split_at_checked(r.leaves.len()).ok_or(LevelsError::MaskCount)?;
        out.push(masks);
        rest = after;
    }
    if rest.is_empty() { Ok(out) } else { Err(LevelsError::MaskCount) }
}
