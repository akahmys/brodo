//! The root's empty regions (ADR-0013), as runs between its keys, each one unit.

use std::collections::BTreeMap;

use super::units::Units;
use super::{Region, region_of};
use brodo::topology::Topology;
use brodo::tree::Coord;

/// Root regions along x, none holding a key, and their unit.
#[derive(Debug, Clone, Copy)]
pub(super) struct Run {
    x: (i64, i64),
    unit: u32,
}

/// Root regions along y at each z of a slab: one run across the box, or, at a key's y in a
/// key's z, the runs between its keys.
#[derive(Debug, Clone)]
pub(super) struct Row {
    y: (i64, i64),
    runs: Vec<Run>,
}

/// Root regions along z, and their rows.
#[derive(Debug, Clone)]
pub(super) struct Slab {
    z: (i64, i64),
    rows: Vec<Row>,
}

/// What a root region is.
#[derive(Debug, Clone, Copy)]
pub(super) enum RootRegion {
    Outside,
    Key(Coord),
    Empty(u32),
}

/// The root's empty regions (ADR-0013): within the keys' bounding box, grown by one region
/// along each axis, as runs of keyless z, of keyless y in a keyed z, and of x between the
/// keys of a keyed row, each one unit; the regions beyond the box are the outside's.
#[derive(Debug, Clone)]
pub(super) struct RootRegions {
    lo: Region,
    hi: Region,
    pub(super) keys: BTreeMap<Region, Coord>,
    slabs: Vec<Slab>,
}

impl RootRegions {
    /// Makes a unit for each run, in z, y, x order, and joins the runs that touch, and
    /// those on the box's rim to `outside`.
    pub(super) fn new(
        t: &Topology,
        units: &mut Units,
        background: bool,
        outside: u32,
        reach: i64,
    ) -> Self {
        let keys: BTreeMap<Region, Coord> = t.root_keys().map(|k| (region_of(k), k)).collect();
        let mut by_z: BTreeMap<i64, BTreeMap<i64, Vec<i64>>> = BTreeMap::new();
        for &[x, y, z] in keys.keys() {
            by_z.entry(z).or_default().entry(y).or_default().push(x);
        }
        let Some((lo, hi)) = bounds(&keys) else {
            return Self { lo: [0; 3], hi: [0; 3], keys, slabs: vec![] };
        };
        let mut unit = || units.add(background);
        let whole = |unit: u32, y| Row { y, runs: vec![Run { x: (lo[0], hi[0]), unit }] };
        let mut slabs = vec![];
        let mut z = lo[2];
        for (&kz, rows) in &by_z {
            if z < kz {
                slabs.push(Slab { z: (z, kz - 1), rows: vec![whole(unit(), (lo[1], hi[1]))] });
            }
            let mut out = vec![];
            let mut y = lo[1];
            for (&ky, xs) in rows {
                if y < ky {
                    out.push(whole(unit(), (y, ky - 1)));
                }
                out.push(Row { y: (ky, ky), runs: between(xs, (lo[0], hi[0]), &mut unit) });
                y = ky + 1;
            }
            out.push(whole(unit(), (y, hi[1])));
            slabs.push(Slab { z: (kz, kz), rows: out });
            z = kz + 1;
        }
        slabs.push(Slab { z: (z, hi[2]), rows: vec![whole(unit(), (lo[1], hi[1]))] });
        let root = Self { lo, hi, keys, slabs };
        root.join(units, outside, reach);
        root
    }

    /// Joins every two touching runs, `reach` being how many coordinates two touching
    /// regions may differ in: a run on the rim and the outside, beyond it; runs of the rows
    /// of a slab, along y; and of the next slab's rows, along z.
    fn join(&self, units: &mut Units, outside: u32, reach: i64) {
        let (lo, hi) = (self.lo, self.hi);
        for (i, s) in self.slabs.iter().enumerate() {
            for row in &s.rows {
                for r in &row.runs {
                    let rim = [(s.z, 2), (row.y, 1), (r.x, 0)];
                    if rim.iter().any(|((a, b), k)| *a == lo[*k] || *b == hi[*k]) {
                        units.join(outside, r.unit);
                    }
                }
            }
            for w in s.rows.windows(2) {
                touch(units, &w[0], &w[1], 1, reach);
            }
            let Some(next) = self.slabs.get(i + 1) else { continue };
            for a in &s.rows {
                let first = next.rows.partition_point(|b| b.y.1 < a.y.0 - 1);
                for b in next.rows[first..].iter().take_while(|b| b.y.0 <= a.y.1 + 1) {
                    let dy = i64::from(b.y.0 > a.y.1 || a.y.0 > b.y.1);
                    touch(units, a, b, 1 + dy, reach);
                }
            }
        }
    }

    /// Each empty run, as its least and greatest root region and its unit.
    pub(super) fn runs(&self) -> impl Iterator<Item = (Region, Region, u32)> + '_ {
        self.slabs.iter().flat_map(|s| {
            s.rows.iter().flat_map(move |row| {
                row.runs
                    .iter()
                    .map(move |r| ([r.x.0, row.y.0, s.z.0], [r.x.1, row.y.1, s.z.1], r.unit))
            })
        })
    }

    /// What a root region is.
    pub(super) fn locate(&self, r: Region) -> RootRegion {
        if self.slabs.is_empty() || (0..3).any(|k| r[k] < self.lo[k] || r[k] > self.hi[k]) {
            return RootRegion::Outside;
        }
        let s = &self.slabs[self.slabs.partition_point(|s| s.z.1 < r[2])];
        let row = &s.rows[s.rows.partition_point(|w| w.y.1 < r[1])];
        match row.runs.get(row.runs.partition_point(|q| q.x.1 < r[0])) {
            Some(q) if q.x.0 <= r[0] => RootRegion::Empty(q.unit),
            _ => self.keys.get(&r).map_or(RootRegion::Outside, |k| RootRegion::Key(*k)),
        }
    }
}

/// The keys' bounding box, grown by one region along each axis; nothing for no key.
fn bounds(keys: &BTreeMap<Region, Coord>) -> Option<(Region, Region)> {
    let mut all = keys.keys();
    let first = *all.next()?;
    let (lo, hi) = all.fold((first, first), |(lo, hi), c| {
        ([0, 1, 2].map(|k| lo[k].min(c[k])), [0, 1, 2].map(|k| hi[k].max(c[k])))
    });
    Some((lo.map(|c| c - 1), hi.map(|c| c + 1)))
}

/// The runs along x from `lo` to `hi` between the keys at `xs`, ascending, each of a unit
/// `unit` makes; the last reaches `hi`, which no key does.
fn between(xs: &[i64], (lo, hi): (i64, i64), unit: &mut impl FnMut() -> u32) -> Vec<Run> {
    let mut runs = vec![];
    let mut x = lo;
    for &kx in xs {
        if x < kx {
            runs.push(Run { x: (x, kx - 1), unit: unit() });
        }
        x = kx + 1;
    }
    runs.push(Run { x: (x, hi), unit: unit() });
    runs
}

/// Joins the runs of two rows whose regions differ in `apart` coordinates besides x, where
/// their x overlaps or, if `reach` allows one more, touches.
fn touch(units: &mut Units, a: &Row, b: &Row, apart: i64, reach: i64) {
    if apart > reach {
        return;
    }
    let tol = (reach - apart).min(1);
    for r in &a.runs {
        let first = b.runs.partition_point(|q| q.x.1 < r.x.0 - tol);
        for q in b.runs[first..].iter().take_while(|q| q.x.0 <= r.x.1 + tol) {
            units.join(r.unit, q.unit);
        }
    }
}
