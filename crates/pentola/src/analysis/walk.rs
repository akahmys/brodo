//! The walk that joins touching units, descending the levels with an explicit stack.

use std::collections::{BTreeMap, BTreeSet};

use super::leaves::Leaves;
use super::root::{RootRegion, RootRegions};
use super::units::Units;
use super::{LOG, Region, forward, is_forward};
use brodo::field::leaf_place;
use brodo::topology::{Location, Topology};
use brodo::tree::{Coord, Place, align};

/// A root region to the labelling walk: the outside or an empty region, by its unit, or a
/// key's region, classified, and its key.
#[derive(Debug, Clone, Copy)]
pub(super) enum AtRoot {
    Free(u32),
    Key(Kind, Coord),
}

/// What a region is at its level: one unit throughout, or split into children.
#[derive(Debug, Clone, Copy)]
pub(super) enum Kind {
    Uniform(u32),
    Split,
}

/// Work on the explicit stack.
#[derive(Debug, Clone, Copy)]
pub(super) enum Work {
    /// Join the touching children inside a region.
    Inside(Coord, usize),
    /// Join across two touching regions of one size, the second at offset `e`.
    Pair(Coord, Coord, usize, [i32; 3]),
    /// Join a region to a uniform unit touching it at offset `e`.
    Mixed(Coord, usize, u32, [i32; 3]),
}

/// The place, in the other of two regions `n` children a side apart along `e`, of the
/// neighbour by step `f` of the child at `c`.
fn across(c: [i32; 3], f: [i32; 3], e: [i32; 3], n: i32) -> [i32; 3] {
    [0, 1, 2].map(|k| c[k] + f[k] - e[k] * n)
}

/// The children per axis of a region at `level`.
fn per_axis(level: usize) -> i32 {
    1 << (LOG[level] - LOG[level + 1])
}

fn child(o: Coord, level: usize, c: [i32; 3]) -> Coord {
    [0, 1, 2].map(|k| o[k] + (c[k] << LOG[level + 1]))
}

fn children(level: usize) -> impl Iterator<Item = [i32; 3]> {
    let n = per_axis(level);
    (0..n).flat_map(move |z| (0..n).flat_map(move |y| (0..n).map(move |x| [x, y, z])))
}

/// Whether a child at `c` lies on the side of its region facing offset `e`.
fn on_side(c: [i32; 3], e: [i32; 3], n: i32) -> bool {
    (0..3).all(|k| match e[k] {
        1 => c[k] == n - 1,
        -1 => c[k] == 0,
        _ => true,
    })
}

/// A node's empty places as runs along x, each one unit (ADR-0013's amendment of
/// 2026-12-16): a node holding few children has some n² runs, not n³ places.
#[derive(Debug, Clone, Default)]
pub(super) struct Runs {
    /// The places per axis.
    n: i32,
    /// For each row, y + n·z, the index of its first run; one more after the last row.
    starts: Vec<u32>,
    /// Each run's first and last x, and its unit, row by row, x ascending.
    runs: Vec<(i32, i32, u32)>,
}

impl Runs {
    /// The runs of a node's places, `empty` of each x fastest, each made a unit with
    /// `background`'s condition and those touching under `reach` joined.
    fn new(empty: &[bool], n: i32, units: &mut Units, background: bool, reach: i32) -> Self {
        let mut out = Self { n, starts: Vec::new(), runs: Vec::new() };
        for row in 0..n * n {
            out.starts.push(out.next());
            out.add_row(
                |x| empty.get(usize::try_from(row * n + x).unwrap_or(usize::MAX)),
                || units.add(background),
            );
        }
        out.starts.push(out.next());
        out.join(units, reach);
        out
    }

    /// The index the next run is given.
    fn next(&self) -> u32 {
        u32::try_from(self.runs.len()).unwrap_or(u32::MAX)
    }

    /// Adds the runs of one row, whose place x is empty as `empty` says, each of a unit `unit`
    /// makes.
    fn add_row<'a>(
        &mut self,
        empty: impl Fn(i32) -> Option<&'a bool>,
        mut unit: impl FnMut() -> u32,
    ) {
        let mut first = None;
        // One place past the row's end, which is not empty, ends its last run.
        for x in 0..=self.n {
            let free = x < self.n && empty(x) == Some(&true);
            match first {
                None if free => first = Some(x),
                Some(x0) if !free => {
                    self.runs.push((x0, x - 1, unit()));
                    first = None;
                }
                _ => {}
            }
        }
    }

    /// Joins the runs that touch under `reach`: each row's against those of the rows after it
    /// that it touches, along y, along z, and diagonally.
    fn join(&self, units: &mut Units, reach: i32) {
        let n = self.n;
        for (z, y) in (0..n).flat_map(|z| (0..n).map(move |y| (z, y))) {
            for (dy, dz) in [(1_i32, 0_i32), (0, 1), (1, 1), (-1, 1)] {
                let apart = dy.abs() + dz;
                let (by, bz) = (y + dy, z + dz);
                if apart > reach || !(0..n).contains(&by) || !(0..n).contains(&bz) {
                    continue;
                }
                let tol = (reach - apart).min(1);
                for &(x0, x1, u) in self.row(y, z) {
                    for &(q0, q1, v) in self.row(by, bz) {
                        if q0 <= x1 + tol && x0 <= q1 + tol {
                            units.join(u, v);
                        }
                    }
                }
            }
        }
    }

    fn row(&self, y: i32, z: i32) -> &[(i32, i32, u32)] {
        let at = |r: i32| usize::try_from(r).ok().and_then(|r| self.starts.get(r)).copied();
        let row = y + self.n * z;
        match (at(row), at(row + 1)) {
            (Some(a), Some(b)) => self.runs.get(a as usize..b as usize).unwrap_or(&[]),
            _ => &[],
        }
    }

    /// The unit of the empty place at `c`, if it is one.
    pub(super) fn unit(&self, c: [i32; 3]) -> Option<u32> {
        let row = self.row(c[1], c[2]);
        let i = row.partition_point(|r| r.1 < c[0]);
        row.get(i).filter(|r| r.0 <= c[0]).map(|r| r.2)
    }

    /// Each run, as its first and last place and its unit.
    pub(super) fn each(&self) -> impl Iterator<Item = ([i32; 3], [i32; 3], u32)> + '_ {
        (0..self.n * self.n).flat_map(move |row| {
            let (y, z) = (row % self.n, row / self.n);
            self.row(y, z).iter().map(move |&(x0, x1, u)| ([x0, y, z], [x1, y, z], u))
        })
    }
}

/// The place of `o` in the node holding it at `level`, as a child at `level`.
pub(super) fn local(o: Coord, level: usize) -> [i32; 3] {
    let node = align(o, LOG[level - 1]);
    [0, 1, 2].map(|k| (o[k] - node[k]) >> LOG[level])
}

/// The labelling as it goes: the units made and joined, and the work left.
pub(super) struct Walk<'a> {
    pub(super) t: &'a Topology,
    pub(super) units: Units,
    pub(super) leaves: &'a Leaves,
    pub(super) tile_base: u32,
    pub(super) empty: BTreeMap<(usize, Coord), Runs>,
    /// How many coordinates two touching places may differ in: 1, 2 or 3.
    pub(super) reach: i32,
    pub(super) background: bool,
    pub(super) offsets: Vec<[i32; 3]>,
    pub(super) stack: Vec<Work>,
}

impl Walk<'_> {
    /// Whether each place of the node at `level` - 1 holding `o` is empty, x fastest: at
    /// level 1 an upper node's, at 2 a lower node's.
    fn empty_places(&self, level: usize, o: Coord) -> Vec<bool> {
        let places =
            if level == 1 { self.t.upper_places(align(o, LOG[0])) } else { self.t.lower_places(o) };
        places.into_iter().map(|p| matches!(p, Place::Empty)).collect()
    }

    /// The unit of an empty place at `level` (1: in an upper node, 2: in a lower node): its
    /// run's, the node's runs made when one of its places is first needed. Units beyond a
    /// `u32` set the overflow the labelling is then refused for; the walk goes on with
    /// unit 0, its labels never read.
    fn empty_unit(&mut self, level: usize, o: Coord) -> u32 {
        let node = align(o, LOG[level - 1]);
        if !self.empty.contains_key(&(level, node)) {
            let empty = self.empty_places(level, o);
            let runs = Runs::new(
                &empty,
                per_axis(level - 1),
                &mut self.units,
                self.background,
                self.reach,
            );
            self.empty.insert((level, node), runs);
        }
        let unit = self.empty.get(&(level, node)).and_then(|r| r.unit(local(o, level)));
        unit.unwrap_or_else(|| {
            self.units.overflow = true;
            0
        })
    }

    /// The unit of the voxel at child `c` of the leaf numbered `n` at `r`: a leaf's
    /// voxels are found from its number once, not each from the root.
    fn voxel(&self, n: usize, r: Coord, c: [i32; 3]) -> u32 {
        self.leaves.unit(n, leaf_place(child(r, 2, c)))
    }

    /// The number of the leaf at `r`, which classifying it at level 2 found split.
    fn leaf_number(&self, r: Coord) -> usize {
        match self.t.locate(r) {
            Location::Leaf(n) => n.get() as usize,
            Location::Tile(..) | Location::Background => 0,
        }
    }

    fn classify(&mut self, r: Coord, level: usize) -> Kind {
        // A leaf's voxels are found by the leaf's own paths (`run`, `pair`, `kinds`), so no
        // region below level 2 is classified.
        match (level, self.t.locate(r)) {
            (2, Location::Leaf(_)) => Kind::Split,
            (_, Location::Tile(n, l)) if l.edge_log2() >= LOG[level] => {
                Kind::Uniform(self.tile_base + n.get())
            }
            (0, _) if self.t.has_upper_node(r) => Kind::Split,
            (1, _) if self.t.has_lower_node(r) => Kind::Split,
            _ => Kind::Uniform(self.empty_unit(level, r)),
        }
    }

    pub(super) fn run(&mut self) {
        while let Some(w) = self.stack.pop() {
            match w {
                Work::Inside(r, l) => self.inside(r, l),
                Work::Pair(a, b, l, e) => self.pair(a, b, l, e),
                Work::Mixed(r, l, u, e) => match self.classify(r, l) {
                    Kind::Uniform(x) => self.units.join(x, u),
                    Kind::Split if l == 2 => {
                        let n = self.leaf_number(r);
                        for c in children(l).filter(|c| on_side(*c, e, per_axis(l))) {
                            self.units.join(self.voxel(n, r, c), u);
                        }
                    }
                    Kind::Split => {
                        let n = per_axis(l);
                        for c in children(l).filter(|c| on_side(*c, e, n)) {
                            self.stack.push(Work::Mixed(child(r, l, c), l + 1, u, e));
                        }
                    }
                },
            }
        }
    }

    /// Each child's kind, x fastest, of a node, `None` for an empty place: those are its
    /// runs', joined as the runs were made. A node's places are read from its masks,
    /// looking up only its tiles and children.
    fn kinds(&mut self, r: Coord, l: usize) -> Vec<Option<Kind>> {
        let empty = self.empty_places(l + 1, r);
        children(l)
            .zip(empty)
            .map(|(c, e)| (!e).then(|| self.classify(child(r, l, c), l + 1)))
            .collect()
    }

    /// Joins the touching children of a split region, classifying each held child once:
    /// each pair with a held child is looked at from it, two uniform units joined at once
    /// and a pair with a split child put on the stack; two empty places were joined as the
    /// node's runs were made. A leaf's voxels were joined as its components were found.
    fn inside(&mut self, r: Coord, l: usize) {
        if l == 2 || matches!(self.classify(r, l), Kind::Uniform(_)) {
            return;
        }
        let n = per_axis(l);
        let kinds = self.kinds(r, l);
        let at = |c: [i32; 3]| usize::try_from(c[0] + n * (c[1] + n * c[2])).unwrap_or(0);
        let offsets = self.offsets.clone();
        for c in children(l) {
            let Some(kc) = kinds.get(at(c)).copied().flatten() else { continue };
            if matches!(kc, Kind::Split) {
                self.stack.push(Work::Inside(child(r, l, c), l + 1));
            }
            for e in &offsets {
                let d = [c[0] + e[0], c[1] + e[1], c[2] + e[2]];
                if !d.iter().all(|x| (0..n).contains(x)) {
                    continue;
                }
                let (a, b) = (child(r, l, c), child(r, l, d));
                let kd = match kinds.get(at(d)).copied().flatten() {
                    // A pair of held children is looked at once, from the first.
                    Some(_) if !is_forward(e) => continue,
                    Some(k) => k,
                    None => Kind::Uniform(self.empty_unit(l + 1, b)),
                };
                match (kc, kd) {
                    (Kind::Uniform(x), Kind::Uniform(y)) => self.units.join(x, y),
                    (Kind::Split, Kind::Uniform(y)) => {
                        self.stack.push(Work::Mixed(a, l + 1, y, *e))
                    }
                    (Kind::Uniform(x), Kind::Split) => {
                        self.stack.push(Work::Mixed(b, l + 1, x, e.map(|v| -v)))
                    }
                    (Kind::Split, Kind::Split) => self.stack.push(Work::Pair(a, b, l + 1, *e)),
                }
            }
        }
    }

    fn pair(&mut self, a: Coord, b: Coord, l: usize, e: [i32; 3]) {
        match (self.classify(a, l), self.classify(b, l)) {
            (Kind::Uniform(x), Kind::Uniform(y)) => self.units.join(x, y),
            (Kind::Split, Kind::Uniform(y)) => self.stack.push(Work::Mixed(a, l, y, e)),
            (Kind::Uniform(x), Kind::Split) => self.stack.push(Work::Mixed(b, l, x, e.map(|c| -c))),
            (Kind::Split, Kind::Split) if l == 2 => {
                let (na, nb, n) = (self.leaf_number(a), self.leaf_number(b), per_axis(l));
                for c in children(l).filter(|c| on_side(*c, e, n)) {
                    let x = self.voxel(na, a, c);
                    for f in &self.offsets {
                        let t = across(c, *f, e, n);
                        if t.iter().all(|x| (0..n).contains(x)) {
                            let y = self.voxel(nb, b, t);
                            self.units.join(x, y);
                        }
                    }
                }
            }
            (Kind::Split, Kind::Split) => {
                let n = per_axis(l);
                for c in children(l).filter(|c| on_side(*c, e, n)) {
                    for f in &self.offsets {
                        let t = across(c, *f, e, n);
                        if t.iter().all(|x| (0..n).contains(x)) {
                            self.stack.push(Work::Pair(child(a, l, c), child(b, l, t), l + 1, *f));
                        }
                    }
                }
            }
        }
    }
}

impl Walk<'_> {
    /// What a root region is to the walk: the outside's unit or an empty region's, or a
    /// key's region classified.
    fn root_kind(&mut self, root: &RootRegions, r: Region, outside: u32) -> AtRoot {
        match root.locate(r) {
            RootRegion::Outside => AtRoot::Free(outside),
            RootRegion::Empty(u) => AtRoot::Free(u),
            RootRegion::Key(key) => AtRoot::Key(self.classify(key, 0), key),
        }
    }

    /// Joins across every pair of touching root regions one of which holds a key, and
    /// queues every upper node: the regions in z, y, x order, each against its neighbours
    /// in the order of `forward`, so that the work is queued in one order. Empty regions
    /// and the outside were joined as `RootRegions` was made.
    pub(super) fn root(&mut self, root: &RootRegions, outside: u32) {
        let offsets = self.offsets.clone();
        let mut regions = BTreeSet::new();
        for k in root.keys.keys() {
            regions.insert([k[2], k[1], k[0]]);
            for e in forward(&offsets) {
                regions.insert([0, 1, 2].map(|i| k[2 - i] - i64::from(e[2 - i])));
            }
        }
        for [z, y, x] in regions {
            let c = [x, y, z];
            let at = self.root_kind(root, c, outside);
            if let AtRoot::Key(Kind::Split, a) = at {
                self.stack.push(Work::Inside(a, 0));
            }
            for e in forward(&offsets) {
                let d = [0, 1, 2].map(|k| c[k] + i64::from(e[k]));
                match (at, self.root_kind(root, d, outside)) {
                    (AtRoot::Free(_), AtRoot::Free(_)) => {}
                    (
                        AtRoot::Free(x) | AtRoot::Key(Kind::Uniform(x), _),
                        AtRoot::Free(y) | AtRoot::Key(Kind::Uniform(y), _),
                    ) => self.units.join(x, y),
                    (
                        AtRoot::Key(Kind::Split, a),
                        AtRoot::Free(y) | AtRoot::Key(Kind::Uniform(y), _),
                    ) => self.stack.push(Work::Mixed(a, 0, y, *e)),
                    (
                        AtRoot::Free(x) | AtRoot::Key(Kind::Uniform(x), _),
                        AtRoot::Key(Kind::Split, b),
                    ) => self.stack.push(Work::Mixed(b, 0, x, e.map(|v| -v))),
                    (AtRoot::Key(Kind::Split, a), AtRoot::Key(Kind::Split, b)) => {
                        self.stack.push(Work::Pair(a, b, 0, *e))
                    }
                }
            }
        }
    }
}
