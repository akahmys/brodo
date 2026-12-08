//! The walk that joins touching units, descending the levels with an explicit stack.

use std::collections::{BTreeMap, BTreeSet};

use super::leaves::Leaves;
use super::root::{RootRegion, RootRegions};
use super::units::Units;
use super::{LOG, Region, forward};
use brodo::field::leaf_place;
use brodo::topology::{Location, Topology};
use brodo::tree::{Coord, Place, align, child_place};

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

/// The place of the region at `o`, of the size at `level`, in its node, x fastest.
pub(super) fn place(o: Coord, level: usize) -> u32 {
    child_place(o, LOG[level], LOG[level - 1] - LOG[level])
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

pub(super) struct Walk<'a> {
    pub(super) t: &'a Topology,
    pub(super) units: Units,
    pub(super) leaves: &'a Leaves,
    pub(super) tile_base: u32,
    pub(super) empty: BTreeMap<(usize, Coord), u32>,
    pub(super) background: bool,
    pub(super) offsets: Vec<[i32; 3]>,
    pub(super) stack: Vec<Work>,
}

impl Walk<'_> {
    /// The unit of an empty place at `level` (1: in an upper node, 2: in a lower node).
    /// Each node's places get consecutive units when first needed, all excluded; a place
    /// found empty takes the background's condition.
    fn empty_unit(&mut self, level: usize, o: Coord) -> u32 {
        let node = align(o, LOG[level - 1]);
        let base = match self.empty.get(&(level, node)) {
            Some(b) => *b,
            None => {
                let n = per_axis(level - 1);
                let b = self.units.len();
                for _ in 0..n * n * n {
                    self.units.add(false);
                }
                self.empty.insert((level, node), b);
                b
            }
        };
        // Units beyond a `u32` set the overflow the labelling is then refused for; the walk
        // goes on with unit 0, its labels never read.
        let Some(u) = base.checked_add(place(o, level)) else {
            self.units.overflow = true;
            return 0;
        };
        if let Some(m) = self.units.meets.get_mut(u as usize) {
            *m = self.background;
        }
        u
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

    /// Every child's kind, x fastest, of a region above a leaf. An upper node's are read
    /// from its masks, looking up only its tiles, since most of its places are usually
    /// empty.
    fn kinds(&mut self, r: Coord, l: usize) -> Vec<Kind> {
        if l > 0 {
            return children(l).map(|c| self.classify(child(r, l, c), l + 1)).collect();
        }
        let places = self.t.upper_places(r);
        children(l)
            .zip(places)
            .map(|(c, p)| match p {
                Place::Child => Kind::Split,
                Place::Tile => self.classify(child(r, l, c), l + 1),
                Place::Empty => Kind::Uniform(self.empty_unit(1, child(r, l, c))),
            })
            .collect()
    }

    /// Joins the touching children of a split region, classifying each child once: most
    /// pairs are two uniform units, joined at once, and only pairs with a split child go on
    /// the stack. A leaf's voxels were joined as its components were found.
    fn inside(&mut self, r: Coord, l: usize) {
        if l == 2 || matches!(self.classify(r, l), Kind::Uniform(_)) {
            return;
        }
        let n = per_axis(l);
        let kinds = self.kinds(r, l);
        let at = |c: [i32; 3]| usize::try_from(c[0] + n * (c[1] + n * c[2])).unwrap_or(0);
        let forward: Vec<[i32; 3]> = self
            .offsets
            .iter()
            .copied()
            .filter(|e| e.iter().find(|x| **x != 0).is_some_and(|x| *x > 0))
            .collect();
        for c in children(l) {
            let kc = kinds[at(c)];
            if matches!(kc, Kind::Split) {
                self.stack.push(Work::Inside(child(r, l, c), l + 1));
            }
            for e in &forward {
                let d = [c[0] + e[0], c[1] + e[1], c[2] + e[2]];
                if d.iter().all(|x| (0..n).contains(x)) {
                    let (a, b) = (child(r, l, c), child(r, l, d));
                    match (kc, kinds[at(d)]) {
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
