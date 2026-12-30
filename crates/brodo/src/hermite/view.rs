//! A set read in place from a cache file (ARCHITECTURE.md §4.9, ADR-0051): its entries
//! found by name, its crossings read from their bytes, and the whole checked when found.

use super::*;

/// A set's crossings read in place from its entry of bytes, its leaves' starts worked out
/// from their masks.
#[derive(Debug, Clone)]
pub(super) struct ViewCrossings<'a> {
    masks: &'a [u8],
    items: &'a [u8],
    starts: Vec<u32>,
}

impl ViewCrossings<'_> {
    fn get(&self, n: u32, axis: usize, place: usize) -> Result<Option<Crossing>, HermiteError> {
        sparse_crossing(self.masks, self.items, &self.starts, n, axis, place)
    }

    /// As `get`, but none for a leaf the set has not or a place past 511.
    pub(super) fn ask(
        &self,
        leaf: LeafNumber,
        axis: Axis,
        place: usize,
    ) -> Result<Option<Crossing>, HermiteError> {
        if place >= LEAF_VOXELS || leaf_masks(self.masks, leaf.0).is_none() {
            return Ok(None);
        }
        self.get(leaf.0, axis.index(), place)
    }

    /// The crossings copied, on `t`, the sign grid's topology thawed.
    pub(super) fn thaw(&self, t: &Topology) -> Result<Crossings, HermiteError> {
        let mut built = Crossings::builder(t);
        for n in t.leaf_numbers() {
            let mut axes: [Vec<(usize, Crossing)>; 3] = Default::default();
            for (axis, held) in axes.iter_mut().enumerate() {
                for place in 0..LEAF_VOXELS {
                    if let Some(x) = self.get(n.get(), axis, place)? {
                        held.push((place, x));
                    }
                }
            }
            let [x, y, z] = &axes;
            built.leaf(n, [x, y, z])?;
        }
        built.build()
    }
}

/// A set read in place from a cache file, checked whole when found.
#[derive(Debug, Clone)]
pub struct HermiteView<'a> {
    signs: GridView<'a, u8>,
    crossings: ViewCrossings<'a>,
    group_names: Vec<String>,
}

/// A set read from a file, or one level's part of one.
pub(super) struct Viewed<'a, 'b> {
    signs: &'b GridView<'a, u8>,
    crossings: &'b ViewCrossings<'a>,
    regions: crate::view::ViewRegions<u8>,
}

impl<'a, 'b> Viewed<'a, 'b> {
    /// The parts as the check reads them, every node of the sign grid walked.
    pub(super) fn new(
        signs: &'b GridView<'a, u8>,
        crossings: &'b ViewCrossings<'a>,
    ) -> Result<Viewed<'a, 'b>, HermiteError> {
        Ok(Viewed { signs, crossings, regions: signs.regions()? })
    }
}

impl Source for Viewed<'_, '_> {
    fn leaves(&self) -> Result<Cow<'_, [Coord]>, HermiteError> {
        Ok(Cow::Borrowed(self.regions.leaves()))
    }

    fn tiles(&self) -> Result<Cow<'_, [SignTile]>, HermiteError> {
        Ok(Cow::Borrowed(self.regions.tiles()))
    }

    fn leaf_at(&self, v: Coord) -> Result<Option<u32>, HermiteError> {
        Ok(match self.signs.locate(v)? {
            ViewLocation::Leaf(n) => Some(n.get()),
            ViewLocation::Tile(..) | ViewLocation::Background => None,
        })
    }

    fn holds_node(&self, level: TileLevel, v: Coord) -> Result<bool, HermiteError> {
        Ok(self.signs.holds_node(level, v)?)
    }

    fn sign_at(&self, v: Coord) -> Result<u8, HermiteError> {
        Ok(self.signs.get(v)?)
    }

    fn sign_leaf(&self, n: u32) -> Result<&[u8; LEAF_VOXELS], HermiteError> {
        Ok(self.signs.leaf(LeafNumber(n))?)
    }

    fn crossing(
        &self,
        axis: usize,
        n: u32,
        place: usize,
    ) -> Result<Option<Crossing>, HermiteError> {
        self.crossings.get(n, axis, place)
    }

    fn sign_background(&self) -> u8 {
        self.signs.background()
    }
}

/// Leaf `n`'s masks in a set's entry of bytes.
fn leaf_masks(masks: &[u8], n: u32) -> Option<[[u64; 8]; 3]> {
    let at = usize::try_from(n).ok()?.checked_mul(MASK_BYTES)?;
    let bytes = masks.get(at..at.checked_add(MASK_BYTES)?)?;
    let mut out = [[0_u64; 8]; 3];
    for (w, b) in out.iter_mut().flatten().zip(bytes.as_chunks::<8>().0) {
        *w = u64::from_le_bytes(*b);
    }
    Some(out)
}

/// The crossing an entry of bytes holds on leaf `n`'s point at `place` and edge along
/// `axis`, if its mask's bit is set.
fn sparse_crossing(
    masks: &[u8],
    items: &[u8],
    starts: &[u32],
    n: u32,
    axis: usize,
    place: usize,
) -> Result<Option<Crossing>, HermiteError> {
    let lost = || HermiteError::OtherTopology(CROSSINGS);
    let m = leaf_masks(masks, n).ok_or_else(lost)?;
    let (before, set) = rank(&m, axis, place).ok_or_else(lost)?;
    if !set {
        return Ok(None);
    }
    let k = starts.get(usize::try_from(n).map_err(|_| lost())?).ok_or_else(lost)?;
    let at = usize::try_from(k.checked_add(before).ok_or_else(lost)?).map_err(|_| lost())?;
    let at = at.checked_mul(CROSSING_BYTES).ok_or_else(lost)?;
    let b = items.get(at..at.checked_add(CROSSING_BYTES).ok_or_else(lost)?).ok_or_else(lost)?;
    let mut words = b.as_chunks::<4>().0.iter().copied();
    let mut next = || words.next().ok_or_else(lost);
    let fraction = f32::from_le_bytes(next()?);
    let normal =
        [f32::from_le_bytes(next()?), f32::from_le_bytes(next()?), f32::from_le_bytes(next()?)];
    Ok(Some(Crossing { fraction, normal, group: u32::from_le_bytes(next()?) }))
}

/// An entry of crossings checked against a count of leaves (docs/formats.md §4.2, rule 3): its
/// masks and its crossings, and where each leaf's start.
pub(super) fn sparse(bytes: &[u8], leaves: usize) -> Result<ViewCrossings<'_>, HermiteError> {
    let lost = || HermiteError::OtherTopology(CROSSINGS);
    let (masks, items) = bytes
        .split_at_checked(leaves.checked_mul(MASK_BYTES).ok_or_else(lost)?)
        .ok_or_else(lost)?;
    let mut starts = Vec::with_capacity(leaves.saturating_add(1));
    let mut total = 0_u32;
    starts.push(total);
    for leaf in masks.as_chunks::<MASK_BYTES>().0 {
        let ones: u32 =
            leaf.as_chunks::<8>().0.iter().map(|w| u64::from_le_bytes(*w).count_ones()).sum();
        total = total.checked_add(ones).ok_or_else(lost)?;
        starts.push(total);
    }
    let expected = usize::try_from(total).ok().and_then(|n| n.checked_mul(CROSSING_BYTES));
    if expected != Some(items.len()) {
        return Err(lost());
    }
    Ok(ViewCrossings { masks, items, starts })
}

/// The group table in a sign grid's `extra`, under keys beginning `prefix`: ids from 1 with
/// no gap.
pub(super) fn group_table(meta: &GridMeta, prefix: &str) -> Result<Vec<String>, HermiteError> {
    let mut by_id = BTreeMap::new();
    for (key, name) in &meta.extra {
        let Some(id) = key.strip_prefix(prefix) else { continue };
        let n: u32 = id.parse().map_err(|_| HermiteError::BadGroupKey(key.clone()))?;
        if n == 0 || n.to_string() != id {
            return Err(HermiteError::BadGroupKey(key.clone()));
        }
        by_id.insert(n, name.clone());
    }
    let mut names = vec![String::new()];
    for (expected, (id, name)) in (1_u32..).zip(by_id) {
        if id != expected {
            return Err(HermiteError::BadGroupName(expected));
        }
        names.push(name);
    }
    if names.len() == 1 {
        names.clear();
    }
    Ok(names)
}

/// Every key/value set of `file`'s entries, grids first, then entries of bytes.
fn extras(file: &CacheFile) -> Vec<&BTreeMap<String, String>> {
    let grids = file.grids().into_iter().map(|g| &g.meta().extra);
    grids.chain(file.bytes_entries().into_iter().map(|b| b.extra)).collect()
}

/// Checks that every entry of the set named `set` in `file` states this version, and that
/// no set of that name was written by an earlier one, whose keys began `hermite.`.
fn check_version(file: &CacheFile, set: &str) -> Result<(), HermiteError> {
    for extra in extras(file) {
        if extra.get(KEY_SET).map(String::as_str) == Some(set) {
            let v = extra.get(KEY_VERSION).map(String::as_str).unwrap_or_default();
            if v != VERSION {
                return Err(HermiteError::UnsupportedVersion(v.to_owned()));
            }
        } else if !extra.contains_key(KEY_SET)
            && extra.get(OLD_SET).map(String::as_str) == Some(set)
        {
            let v = extra.get(OLD_VERSION).cloned().unwrap_or_default();
            return Err(HermiteError::UnsupportedVersion(v));
        }
    }
    Ok(())
}

impl<'a> HermiteView<'a> {
    /// The set named `set` in `file`, its sign grid and its entry of crossings found by
    /// their keys and checked whole, as docs/formats.md §4.2 states; of several broken
    /// rules, which is named is not promised. A set written by an earlier version, its keys
    /// beginning `hermite.`, is refused with `UnsupportedVersion`.
    pub fn find(file: &'a CacheFile, set: &str) -> Result<HermiteView<'a>, HermiteError> {
        check_version(file, set)?;
        let mut sign = None;
        for g in file.grids() {
            let extra = &g.meta().extra;
            if extra.get(KEY_SET).map(String::as_str) != Some(set) {
                continue;
            }
            let field = extra.get(KEY_FIELD).cloned().unwrap_or_default();
            if field != "sign" {
                return Err(HermiteError::UnknownField(field));
            }
            if sign.replace(g).is_some() {
                return Err(HermiteError::Twice("sign"));
            }
        }
        let sign = sign.ok_or(HermiteError::Missing("sign"))?;
        let mut crossings = None;
        for b in file.bytes_entries() {
            if b.extra.get(KEY_SET).map(String::as_str) != Some(set) {
                continue;
            }
            let field = b.extra.get(KEY_FIELD).cloned().unwrap_or_default();
            if field != CROSSINGS {
                return Err(HermiteError::UnknownField(field));
            }
            let ours = [KEY_VERSION, KEY_SET, KEY_FIELD];
            if let Some(k) =
                b.extra.keys().find(|k| k.starts_with(PREFIX) && !ours.contains(&k.as_str()))
            {
                return Err(HermiteError::ReservedKey(k.clone()));
            }
            if crossings.replace(b.bytes).is_some() {
                return Err(HermiteError::Twice(CROSSINGS));
            }
        }
        let crossings = crossings.ok_or(HermiteError::Missing(CROSSINGS))?;
        let signs: GridView<'a, u8> = sign.view()?;
        let view = HermiteView {
            crossings: sparse(crossings, signs.leaf_count())?,
            signs,
            group_names: group_table(sign.meta(), KEY_GROUP)?,
        };
        check(&Viewed::new(&view.signs, &view.crossings)?, &view.group_names)?;
        Ok(view)
    }

    /// The names of the sets `file` holds, each once, in the order of the first entry
    /// stating it, by the key docs/formats.md §4.1 names; each is found, or refused, by
    /// `find`. A set written by an earlier version, of keys beginning `hermite.`, is not
    /// among them.
    pub fn names(file: &CacheFile) -> Vec<String> {
        let grids = file.grids().into_iter().map(|g| g.meta().extra.get(KEY_SET).cloned());
        let bytes = file.bytes_entries().into_iter().map(|b| b.extra.get(KEY_SET).cloned());
        let mut names: Vec<String> = Vec::new();
        for name in grids.chain(bytes).flatten() {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// The number of crossings the set holds.
    pub fn len(&self) -> usize {
        self.crossings.items.len() / CROSSING_BYTES
    }

    /// The set as a [`Hermite`], which [`Hermite::entries`] wrote: its signs thawed, its
    /// crossings and group table copied. A set `find` accepted is refused only where thawing
    /// its signs is (`HermiteError::Format`).
    pub fn to_hermite(&self) -> Result<Hermite, HermiteError> {
        let (t, signs) = self.signs.thaw()?;
        let crossings = self.crossings.thaw(&t)?;
        Hermite::new(t, signs, crossings, self.group_names.clone())
    }

    /// Whether the set holds no crossing.
    pub fn is_empty(&self) -> bool {
        self.crossings.items.is_empty()
    }

    /// The signs, 1 inside, 0 outside.
    pub fn signs(&self) -> &GridView<'a, u8> {
        &self.signs
    }

    /// The crossing on the edge along `axis` of leaf `leaf`'s point at `place`
    /// (x + 8y + 64z), if the edge holds one: none for a leaf the set has not or a place
    /// past 511, as `Crossings::get` gives.
    pub fn crossing(
        &self,
        leaf: LeafNumber,
        axis: Axis,
        place: usize,
    ) -> Result<Option<Crossing>, HermiteError> {
        self.crossings.ask(leaf, axis, place)
    }

    /// Each group's name, by id; empty, every group is 0.
    pub fn group_names(&self) -> &[String] {
        &self.group_names
    }
}
