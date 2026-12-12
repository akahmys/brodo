use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;

#[test]
fn splitting_a_root_tile_leaves_its_siblings_as_tiles() {
    let mut t = Tree::new();
    t.add_tile(TileLevel::Root, [0, 0, 0]).unwrap();
    let id = t.split_tile([5, 130, 9]).unwrap();
    assert_eq!(t.leaf_origin(id), Ok([0, 128, 8]));
    assert_eq!(t.tile_count(TileLevel::Root), 0);
    assert_eq!(t.tile_count(TileLevel::Upper), 32 * 32 * 32 - 1);
    assert_eq!(t.tile_count(TileLevel::Lower), 16 * 16 * 16 - 1);
    assert_eq!(t.probe([5, 130, 9]), Probe::Leaf(id));
    assert_eq!(t.probe([0, 0, 0]), Probe::Tile(TileLevel::Upper));
    assert_eq!(t.probe([0, 128, 0]), Probe::Tile(TileLevel::Lower));
    assert_eq!(t.probe([4095, 4095, 4095]), Probe::Tile(TileLevel::Upper));
    assert_eq!(t.probe([4096, 0, 0]), Probe::Background);
}

#[test]
fn activation_inside_a_tile_changes_nothing() {
    let mut t = Tree::new();
    t.add_tile(TileLevel::Upper, [200, 0, 0]).unwrap();
    assert_eq!(t.activate([130, 5, 5]), Ok(Activation::InTile(TileLevel::Upper)));
    assert_eq!(t.leaf_count(), 0);
    assert_eq!(t.tile_count(TileLevel::Upper), 1);
}

#[test]
fn a_tile_is_refused_where_anything_is() {
    let mut t = Tree::new();
    t.activate([0, 0, 0]).unwrap();
    for (level, v) in [
        (TileLevel::Lower, [1, 1, 1]),
        (TileLevel::Upper, [100, 0, 0]),
        (TileLevel::Root, [-0, 4000, 0]),
    ] {
        assert_eq!(t.add_tile(level, v), Err(TreeError::Occupied { level, voxel: v }));
    }
    t.add_tile(TileLevel::Lower, [8, 0, 0]).unwrap();
    assert!(t.add_tile(TileLevel::Lower, [9, 0, 0]).is_err());
    t.add_tile(TileLevel::Root, [-1, 0, 0]).unwrap();
    assert!(t.add_tile(TileLevel::Lower, [-5, 0, 0]).is_err());
    assert!(t.add_tile(TileLevel::Upper, [-5, 0, 0]).is_err());
}

#[test]
fn merges_take_leaves_and_tiles_and_refuse_an_empty_place() {
    let mut t = Tree::new();
    t.activate([0, 0, 0]).unwrap();
    t.merge(TileLevel::Lower, [3, 3, 3]).unwrap();
    assert_eq!(t.probe([0, 0, 0]), Probe::Tile(TileLevel::Lower));
    assert_eq!(t.leaf_count(), 0);
    let none = TreeError::NotMergeable { level: TileLevel::Lower, voxel: [0, 0, 0] };
    assert_eq!(t.merge(TileLevel::Lower, [0, 0, 0]), Err(none));
    let empty = TreeError::HoldsEmpty { level: TileLevel::Upper, voxel: [0, 0, 0] };
    assert_eq!(t.merge(TileLevel::Upper, [0, 0, 0]), Err(empty));
    for i in 1..4096 {
        let v = [i % 16 * 8, i / 16 % 16 * 8, i / 256 * 8];
        if i % 2 == 0 { t.activate(v).map(|_| ()) } else { t.add_tile(TileLevel::Lower, v) }
            .unwrap();
    }
    t.merge(TileLevel::Upper, [127, 0, 64]).unwrap();
    assert_eq!(t.probe([5, 120, 9]), Probe::Tile(TileLevel::Upper));
    assert_eq!(
        (t.leaf_count(), t.tile_count(TileLevel::Lower), t.tile_count(TileLevel::Upper)),
        (0, 0, 1)
    );
    assert_eq!(
        t.merge(TileLevel::Root, [0, 0, 0]),
        Err(TreeError::MergeUnsupported(TileLevel::Root))
    );
}

#[test]
fn compaction_drops_what_the_root_no_longer_reaches() {
    let mut t = Tree::new();
    for x in 0..40 {
        t.activate([x * 8, 0, 0]).unwrap();
    }
    // 40 leaves over three lower nodes; the first node's 16 merge into tiles.
    for x in 0..16 {
        t.merge(TileLevel::Lower, [x * 8, 0, 0]).unwrap();
    }
    assert_eq!(t.arena_lens(), [1, 3, 40]);
    let c = t.compacted().unwrap();
    assert_eq!(c.arena_lens(), [1, 3, 24]);
    let walk = |t: &Tree| -> Vec<Coord> { t.leaves().map(|(_, o)| o).collect() };
    assert_eq!(walk(&c), walk(&t));
    assert_eq!(c.tiles(), t.tiles());
    for x in -1..60 {
        let v = [x * 4, 1, 2];
        let kind = |p: Probe| match p {
            Probe::Leaf(_) => None,
            Probe::Tile(l) => Some(Some(l)),
            Probe::Background => Some(None),
        };
        assert_eq!(kind(c.probe(v)), kind(t.probe(v)), "at {v:?}");
    }
}

#[test]
fn only_a_tile_splits() {
    let mut t = Tree::new();
    assert_eq!(t.split_tile([0, 0, 0]), Err(TreeError::NotATile([0, 0, 0])));
    t.activate([0, 0, 0]).unwrap();
    assert_eq!(t.split_tile([0, 0, 0]), Err(TreeError::NotATile([0, 0, 0])));
    assert_eq!(t.split_tile([8, 0, 0]), Err(TreeError::NotATile([8, 0, 0])));
    assert_eq!(t.leaf_origin(LeafId(1)), Err(TreeError::UnknownLeaf(1)));
}

// ---- Reference tier: the tree against a model holding regions as plain sets.

fn span(level: TileLevel) -> u32 {
    level.edge_log2()
}

const LEVELS: [TileLevel; 3] = [TileLevel::Root, TileLevel::Upper, TileLevel::Lower];

/// Leaves by origin and tiles by level and origin, with no nodes and no numbering.
#[derive(Default)]
struct Model {
    leaves: BTreeSet<Coord>,
    tiles: BTreeSet<(TileLevel, Coord)>,
}

#[derive(Debug, PartialEq)]
enum Seen {
    Leaf(Coord),
    Tile(TileLevel),
    Background,
}

impl Model {
    fn tile_at(&self, v: Coord) -> Option<TileLevel> {
        LEVELS.into_iter().find(|l| self.tiles.contains(&(*l, align(v, span(*l)))))
    }

    fn probe(&self, v: Coord) -> Seen {
        match self.tile_at(v) {
            Some(l) => Seen::Tile(l),
            None if self.leaves.contains(&align(v, LEAF_LOG2)) => Seen::Leaf(align(v, LEAF_LOG2)),
            None => Seen::Background,
        }
    }

    /// What deactivating gives: the removed leaf's origin, the background, or the
    /// level of the tile refusing it.
    fn deactivate(&mut self, v: Coord) -> Result<Option<Coord>, TileLevel> {
        if let Some(l) = self.tile_at(v) {
            return Err(l);
        }
        let o = align(v, LEAF_LOG2);
        Ok(self.leaves.remove(&o).then_some(o))
    }

    /// What removing the tile holding `v` gives: its level, or nothing outside a tile.
    fn remove_tile(&mut self, v: Coord) -> Option<TileLevel> {
        let l = self.tile_at(v)?;
        self.tiles.remove(&(l, align(v, span(l))));
        Some(l)
    }

    /// The nodes a tree holding exactly these leaves and tiles needs: upper, lower.
    fn nodes(&self) -> [usize; 2] {
        let below_root = self.tiles.iter().filter(|(l, _)| *l != TileLevel::Root);
        let lower: BTreeSet<Coord> = self
            .leaves
            .iter()
            .copied()
            .chain(below_root.clone().filter(|(l, _)| *l == TileLevel::Lower).map(|(_, o)| *o))
            .map(|o| align(o, LOWER_SPAN_LOG2))
            .collect();
        let upper: BTreeSet<Coord> = lower
            .iter()
            .copied()
            .chain(below_root.map(|(_, o)| *o))
            .map(|o| align(o, UPPER_SPAN_LOG2))
            .collect();
        [upper.len(), lower.len()]
    }

    /// The result's kind, and the leaf origin where there is one.
    fn activate(&mut self, v: Coord) -> (u8, Option<Coord>) {
        if self.tile_at(v).is_some() {
            return (2, None);
        }
        let o = align(v, LEAF_LOG2);
        (u8::from(self.leaves.insert(o)), Some(o))
    }

    /// Whether two aligned cubes meet: one holds the other.
    fn meet(a: (u32, Coord), b: (u32, Coord)) -> bool {
        let m = a.0.max(b.0);
        align(a.1, m) == align(b.1, m)
    }

    fn add_tile(&mut self, level: TileLevel, v: Coord) -> bool {
        let r = (span(level), align(v, span(level)));
        // A region meets what holds it (a tile at its level or above) or what it holds
        // (a leaf or smaller tile whose origin lies in it, found by a range on x).
        let x = r.1[0]..r.1[0] + (1 << r.0);
        let inside = |o: &Coord| Self::meet(r, (LEAF_LOG2, *o)) && x.contains(&o[0]);
        let from = |x0: i32| [x0, i32::MIN, i32::MIN];
        let busy = LEVELS.iter().any(|l| {
            (span(*l) >= r.0 && self.tiles.contains(&(*l, align(v, span(*l)))))
                || (span(*l) < r.0
                    && self
                        .tiles
                        .range((*l, from(x.start))..(*l, from(x.end)))
                        .any(|(_, o)| inside(o)))
        }) || self.leaves.range(from(x.start)..from(x.end)).any(inside);
        if !busy {
            self.tiles.insert((level, r.1));
        }
        !busy
    }

    fn split(&mut self, v: Coord) -> Option<Coord> {
        let top = self.tile_at(v)?;
        self.tiles.remove(&(top, align(v, span(top))));
        for (parent, child) in
            [(TileLevel::Root, TileLevel::Upper), (TileLevel::Upper, TileLevel::Lower)]
        {
            if span(parent) > span(top) {
                continue;
            }
            let o = align(v, span(parent));
            let n = 1 << (span(parent) - span(child));
            for (x, y, z) in
                (0..n).flat_map(|x| (0..n).flat_map(move |y| (0..n).map(move |z| (x, y, z))))
            {
                let c = [
                    o[0] + (x << span(child)),
                    o[1] + (y << span(child)),
                    o[2] + (z << span(child)),
                ];
                if c != align(v, span(child)) {
                    self.tiles.insert((child, c));
                }
            }
        }
        let leaf = align(v, LEAF_LOG2);
        self.leaves.insert(leaf);
        Some(leaf)
    }

    /// The leaf-sized regions of the lower node's region holding `v`.
    fn regions(v: Coord) -> impl Iterator<Item = Coord> {
        let o = align(v, LOWER_SPAN_LOG2);
        (0..4096).map(move |i| [o[0] + i % 16 * 8, o[1] + i / 16 % 16 * 8, o[2] + i / 256 * 8])
    }

    fn merge(&mut self, level: TileLevel, v: Coord) -> bool {
        match level {
            TileLevel::Root => false,
            TileLevel::Lower => {
                let o = align(v, LEAF_LOG2);
                let ok = self.tile_at(v).is_none() && self.leaves.remove(&o);
                if ok {
                    self.tiles.insert((TileLevel::Lower, o));
                }
                ok
            }
            TileLevel::Upper => {
                let covered = matches!(self.tile_at(v), Some(TileLevel::Root | TileLevel::Upper));
                let full = Self::regions(v).all(|r| {
                    self.leaves.contains(&r) || self.tiles.contains(&(TileLevel::Lower, r))
                });
                if covered || !full {
                    return false;
                }
                for r in Self::regions(v) {
                    self.leaves.remove(&r);
                    self.tiles.remove(&(TileLevel::Lower, r));
                }
                self.tiles.insert((TileLevel::Upper, align(v, LOWER_SPAN_LOG2)));
                true
            }
        }
    }
}

#[derive(Debug, Clone)]
enum Op {
    Activate(Coord),
    Deactivate(Coord),
    AddTile(TileLevel, Coord),
    Split(Coord),
    RemoveTile(Coord),
    Merge(TileLevel, Coord),
    /// Every leaf-sized region of a lower node's region made a leaf, or a tile.
    Fill(Coord, bool),
    /// The tree replaced by its compacted copy.
    Compact,
}

/// Coordinates near the boundaries of every level, negative ones included, so that
/// edits meet each other and cross node and root boundaries.
fn coord() -> impl Strategy<Value = Coord> {
    let anchors = [-4097, -4096, -129, -128, -9, -8, -1, 0, 7, 8, 127, 128, 4095, 4096];
    let axis = (prop::sample::select(anchors.to_vec()), 0..3_i32).prop_map(|(a, d)| a + d);
    [axis.clone(), axis.clone(), axis]
}

/// A tile level; Root tiles are rarer, as splitting one makes 36 862 tiles, which the model
/// holds one by one.
fn level() -> impl Strategy<Value = TileLevel> {
    prop_oneof![1 => Just(TileLevel::Root), 3 => Just(TileLevel::Upper), 3 => Just(TileLevel::Lower)]
}

/// Edits on a few shared coordinates, each moved by a voxel or two, so that most
/// splits find a tile and most activations meet a leaf or a tile.
fn ops() -> impl Strategy<Value = Vec<Op>> {
    #[derive(Debug, Clone, Copy)]
    enum Kind {
        Activate,
        Deactivate,
        AddTile(TileLevel),
        Split,
        RemoveTile,
        Merge(TileLevel),
        Fill(bool),
        Compact,
    }
    let kind = prop_oneof![
        6 => Just(Kind::Activate),
        4 => Just(Kind::Deactivate),
        4 => level().prop_map(Kind::AddTile),
        4 => Just(Kind::Split),
        3 => Just(Kind::RemoveTile),
        2 => Just(Kind::Merge(TileLevel::Lower)),
        2 => Just(Kind::Merge(TileLevel::Upper)),
        1 => Just(Kind::Merge(TileLevel::Root)),
        1 => any::<bool>().prop_map(Kind::Fill),
        1 => Just(Kind::Compact),
    ];
    let edit = (kind, 0..6_usize, [0..2_i32, 0..2, 0..2]);
    (prop::collection::vec(coord(), 6), prop::collection::vec(edit, 1..40)).prop_map(
        |(pool, edits)| {
            edits
                .into_iter()
                .map(|(kind, i, d)| {
                    let v = [0, 1, 2].map(|k| pool[i][k] + d[k]);
                    match kind {
                        Kind::Activate => Op::Activate(v),
                        Kind::Deactivate => Op::Deactivate(v),
                        Kind::AddTile(l) => Op::AddTile(l, v),
                        Kind::Split => Op::Split(v),
                        Kind::RemoveTile => Op::RemoveTile(v),
                        Kind::Merge(l) => Op::Merge(l, v),
                        Kind::Fill(leaves) => Op::Fill(v, leaves),
                        Kind::Compact => Op::Compact,
                    }
                })
                .collect()
        },
    )
}

fn seen(t: &Tree, v: Coord) -> Seen {
    match t.probe(v) {
        Probe::Leaf(id) => Seen::Leaf(t.leaf_origin(id).unwrap()),
        Probe::Tile(l) => Seen::Tile(l),
        Probe::Background => Seen::Background,
    }
}

/// The voxels to compare after each edit: the edit's voxel and its neighbours one
/// voxel, one leaf, one lower node and one upper node away along each axis.
fn probes(v: Coord) -> Vec<Coord> {
    let mut out = vec![v];
    for axis in 0..3 {
        for d in [-4096, -128, -8, -1, 1, 8, 128, 4096] {
            let mut p = v;
            p[axis] += d;
            out.push(p);
        }
    }
    out
}

/// The origin of the leaf holding `v`, read from its entry, if a leaf holds it.
fn held(t: &Tree, v: Coord) -> Option<Coord> {
    match t.probe(v) {
        Probe::Leaf(id) => Some(t.leaves[to_usize(id.0)]),
        Probe::Tile(_) | Probe::Background => None,
    }
}

fn deactivate(t: &mut Tree, m: &mut Model, v: Coord) -> Result<(), TestCaseError> {
    // The leaf's origin is read before the edit could reuse its entry.
    let held = held(t, v);
    let got = match t.deactivate(v) {
        Ok(Deactivation::Removed) => Ok(held),
        Ok(Deactivation::Background) => Ok(None),
        Err(TreeError::InTile { level, voxel }) if voxel == v => Err(level),
        Err(e) => return Err(TestCaseError::fail(format!("{e}"))),
    };
    prop_assert_eq!(got, m.deactivate(v));
    Ok(())
}

/// Makes every leaf-sized region of the lower node's region holding `v` a leaf, or a
/// tile.
fn fill(t: &mut Tree, m: &mut Model, v: Coord, leaves: bool) -> Result<(), TestCaseError> {
    for r in Model::regions(v) {
        if leaves {
            let got = matches!(t.activate(r).unwrap(), Activation::InTile(_));
            prop_assert_eq!(got, m.activate(r).0 == 2);
        } else {
            prop_assert_eq!(
                t.add_tile(TileLevel::Lower, r).is_ok(),
                m.add_tile(TileLevel::Lower, r)
            );
        }
    }
    Ok(())
}

fn step(t: &mut Tree, m: &mut Model, op: &Op) -> Result<Coord, TestCaseError> {
    let v = match *op {
        Op::Activate(v) => {
            let activated = t.activate(v).unwrap();
            let origin = held(t, v);
            let got = match activated {
                Activation::Created => (1, origin),
                Activation::Existing => (0, origin),
                Activation::InTile(_) => (2, None),
            };
            prop_assert_eq!(got, m.activate(v));
            v
        }
        Op::Deactivate(v) => {
            deactivate(t, m, v)?;
            v
        }
        Op::AddTile(l, v) => {
            prop_assert_eq!(t.add_tile(l, v).is_ok(), m.add_tile(l, v));
            v
        }
        Op::Split(v) => {
            let got = t.split_tile(v).ok().map(|id| t.leaf_origin(id).unwrap());
            prop_assert_eq!(got, m.split(v));
            v
        }
        Op::RemoveTile(v) => {
            prop_assert_eq!(t.remove_tile(v).ok(), m.remove_tile(v));
            v
        }
        Op::Merge(l, v) => {
            prop_assert_eq!(t.merge(l, v).is_ok(), m.merge(l, v), "merge {:?} at {:?}", l, v);
            v
        }
        Op::Fill(v, leaves) => {
            fill(t, m, v, leaves)?;
            v
        }
        Op::Compact => {
            *t = t.compacted().unwrap();
            [0, 0, 0]
        }
    };
    Ok(v)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn tree_matches_the_model(ops in ops()) {
        let mut t = Tree::new();
        let mut m = Model::default();
        for op in &ops {
            let v = step(&mut t, &mut m, op)?;
            for p in probes(v) {
                prop_assert_eq!(seen(&t, p), m.probe(p), "at {:?} after {:?}", p, op);
            }
            prop_assert_eq!(t.leaf_count(), m.leaves.len());
        }
        for l in LEVELS {
            prop_assert_eq!(t.tile_count(l), m.tiles.iter().filter(|(x, _)| *x == l).count());
        }
        // Once per case: the iterators list exactly the model's leaves and tiles.
        let leaves: BTreeSet<Coord> = t.leaves().map(|(_, o)| o).collect();
        prop_assert_eq!(&leaves, &m.leaves);
        let tiles: BTreeSet<(TileLevel, Coord)> = t.tiles().into_iter().collect();
        prop_assert_eq!(&tiles, &m.tiles);
        // A compacted copy holds the same, with no unreachable arena entry.
        let c = t.compacted().unwrap();
        let lens = c.arena_lens();
        prop_assert_eq!(lens[2], m.leaves.len());
        // No node is left empty: exactly those the leaves and tiles need.
        prop_assert_eq!([lens[0], lens[1]], m.nodes());
        prop_assert_eq!(c.tiles(), t.tiles());
    }
}
