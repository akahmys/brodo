//! Question 5: a voxel read across two to five levels. The rule is docs/formats.md §12.1's: a
//! voxel of a level in no leaf there is read from the level above, at half its coordinates
//! rounded down, up to level 0, whose tile or background answers last.
use crate::meshes;
use crate::time::{Item, bench, load, table, timed};
use brodo::accessor::ValueAccessor;
use brodo::field::Field;
use brodo::levels::{Levels, coarser, octant};
use brodo::topology::{Location, Topology};
use brodo::tree::TileLevel;
use colino::convert::Options;
use colino::mesh::Mesh;
use colino::region::Source;
use std::collections::{BTreeMap, BTreeSet};
use std::hint::black_box;

type V = [i32; 3];
const COUNTS: [usize; 4] = [2, 3, 4, 5];
/// Leaf-sized regions a timed reading takes.
const TAKEN: usize = 2048;
/// The levels and a field on each.
struct Scene { levels: Levels, fields: Vec<Field<f32>> }
impl Scene {
    fn top(&self) -> usize { self.levels.count() - 1 }
    fn t(&self, l: usize) -> &Topology { self.levels.topology(l).unwrap() }
    fn accessors(&self) -> Vec<ValueAccessor<'_, f32>> { (0..=self.top()).map(|l| ValueAccessor::new(self.t(l), &self.fields[l]).unwrap()).collect() }
}

/// Reads as a user would write it over brodo 3.1.1 and `coarser`: way A.
struct Hand<'a> { acc: Vec<ValueAccessor<'a, f32>> }
impl Hand<'_> {
    #[inline]
    fn get(&mut self, level: usize, v: V) -> (usize, f32) {
        for l in (1..=level).rev() {
            let w = coarser(v, level - l);
            if matches!(self.acc[l].locate(w), Location::Leaf(_)) { return (l, self.acc[l].get(w)); }
        }
        (0, self.acc[0].get(coarser(v, level)))
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Flaw { None, NoClimb, Truncated, NoLevelInKey }
#[derive(Clone, Copy)]
enum Answer<'a> { Leaf(&'a [f32; 512]), One(f32) }
/// The reader proposed, way B: it keeps the region last asked for. Eight voxels a side of a
/// level lie in one leaf, or in none, of every level above, so one answer serves them all.
struct Kept<'a> { s: &'a Scene, acc: Vec<ValueAccessor<'a, f32>>, level: usize, at: V, from: usize, answer: Answer<'a>, flaw: Flaw }
fn place(v: V) -> usize { ((v[0] & 7) | (v[1] & 7) << 3 | (v[2] & 7) << 6) as usize }
impl<'a> Kept<'a> {
    fn new(s: &'a Scene, flaw: Flaw) -> Kept<'a> { Kept { s, acc: s.accessors(), level: usize::MAX, at: [0; 3], from: 0, answer: Answer::One(0.0), flaw } }
    #[inline]
    fn get(&mut self, level: usize, v: V) -> (usize, f32) {
        let at = v.map(|c| c & !7);
        if at != self.at || level != self.level && (self.flaw != Flaw::NoLevelInKey || self.level == usize::MAX) { self.find(level, v, at); }
        match self.answer {
            Answer::Leaf(x) => (self.from, x[place(self.up(v, level.saturating_sub(self.from)))]),
            Answer::One(x) => (self.from, x),
        }
    }
    #[inline]
    fn up(&self, v: V, steps: usize) -> V { if self.flaw == Flaw::Truncated { v.map(|c| c / (1 << steps)) } else { coarser(v, steps) } }
    #[inline(never)]
    fn find(&mut self, level: usize, v: V, at: V) {
        (self.level, self.at) = (level, at);
        for l in (0..=level).rev() {
            let w = self.up(v, level - l);
            if let Location::Leaf(n) = self.acc[l].locate(w) {
                (self.from, self.answer) = (l, Answer::Leaf(self.s.fields[l].leaf(self.s.t(l), n).unwrap()));
                return;
            }
            if l == 0 || self.flaw == Flaw::NoClimb { (self.from, self.answer) = (l, Answer::One(self.acc[l].get(w))); return; }
        }
    }
}
/// The reader made after the first one's times were seen: it keeps only the level that answers
/// in the region last asked for, and reads through that level's accessor.
struct Light<'a> { acc: Vec<ValueAccessor<'a, f32>>, level: usize, at: V, from: usize }
impl<'a> Light<'a> {
    fn new(s: &'a Scene) -> Light<'a> { Light { acc: s.accessors(), level: usize::MAX, at: [0; 3], from: 0 } }
    #[inline]
    fn get(&mut self, level: usize, v: V) -> (usize, f32) {
        let at = v.map(|c| c & !7);
        if at != self.at || level != self.level {
            (self.level, self.at) = (level, at);
            self.from = (1..=level).rev().find(|l| matches!(self.acc[*l].locate(coarser(v, level - l)), Location::Leaf(_))).unwrap_or(0);
        }
        (self.from, self.acc[self.from].get(coarser(v, level.saturating_sub(self.from))))
    }
}
/// Reads by going down the marks from level 0: the finest leaf they lead to.
struct Down<'a> { s: &'a Scene, acc: Vec<ValueAccessor<'a, f32>> }
impl Down<'_> {
    #[inline]
    fn get(&mut self, level: usize, v: V) -> (usize, f32) {
        let mut best = 0;
        for l in 0..=level {
            let w = coarser(v, level - l);
            let Location::Leaf(n) = self.acc[l].locate(w) else { break };
            best = l;
            if l < level && self.s.levels.refined(l, n).unwrap() >> octant(w) & 1 == 0 { break; }
        }
        (best, self.acc[best].get(coarser(v, level - best)))
    }
}

/// The leaves and tiles as plain lists, and the answer found from them alone.
struct Lists { leaves: Vec<BTreeMap<V, Vec<f32>>>, tiles: Vec<(i64, V, f32)>, background: f32 }
impl Lists {
    fn of(s: &Scene) -> Lists {
        let leaves = (0..=s.top()).map(|l| { let t = s.t(l); t.leaf_numbers().map(|n| (t.leaf_origin(n).unwrap(), s.fields[l].leaf(t, n).unwrap().to_vec())).collect() }).collect();
        let t = s.t(0);
        let tiles = t.tile_numbers().map(|n| { let (level, o): (TileLevel, V) = t.tile(n).unwrap(); (i64::from(level.edge()), o, s.fields[0].value_at(t, o).unwrap()) }).collect();
        Lists { leaves, tiles, background: s.fields[0].background() }
    }
    fn get(&self, level: usize, v: V) -> (usize, f32) {
        for l in (0..=level).rev() {
            let w: V = v.map(|c| i64::from(c).div_euclid(1 << (level - l)) as i32);
            let o = w.map(|c| c.div_euclid(8) * 8);
            if let Some(x) = self.leaves[l].get(&o) { let p: V = std::array::from_fn(|a| w[a] - o[a]); return (l, x[(p[0] + 8 * p[1] + 64 * p[2]) as usize]); }
        }
        let w = v.map(|c| i64::from(c).div_euclid(1 << level));
        let tile = self.tiles.iter().find(|(e, o, _)| (0..3).all(|a| (0..*e).contains(&(w[a] - i64::from(o[a])))));
        (0, tile.map_or(self.background, |t| t.2))
    }
}
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
    fn shuffle<T>(&mut self, x: &mut [T]) { for i in (1..x.len()).rev() { x.swap(i, self.below(i + 1)); } }
}

fn topology(s: &BTreeSet<V>) -> Topology { crate::levels::topology(s) }
/// The leaves over the octants `mark` takes of the leaves held, with each leaf's mask; a leaf
/// past the marks of the level above, not in `region`, is not refined.
fn refine(t: &Topology, region: Option<&BTreeSet<V>>, mark: impl Fn(V) -> bool) -> (Vec<u8>, BTreeSet<V>) {
    let (mut masks, mut finer) = (vec![], BTreeSet::new());
    for n in t.leaf_numbers() {
        let o = t.leaf_origin(n).unwrap();
        let mut m = 0;
        for k in 0..8usize {
            let c: V = std::array::from_fn(|a| o[a] + 4 * (k >> a & 1) as i32);
            if region.is_none_or(|r| r.contains(&o)) && mark(c) { m |= 1 << k; finer.insert(c.map(|x| 2 * x)); }
        }
        masks.push(m);
    }
    (masks, finer)
}
/// Whether the octant at `c` of level `l` has its centre within `w` of `at`.
fn near(c: V, l: usize, at: [f64; 3], w: f64) -> bool { (0..3).all(|a| ((f64::from(c[a]) + 2.0) * 0.5f64.powi(l as i32) - at[a]).abs() < w) }
/// Flow: 8³ leaves, each finer level a box 0.6 as wide about the middle; a full set.
fn flow(count: usize) -> Scene {
    let mut sets = vec![topology(&crate::exact::cube(8))];
    let mut masks = vec![];
    for l in 1..count {
        let (m, finer) = refine(&sets[l - 1], None, |c| near(c, l - 1, [32.0; 3], 32.0 * 0.6f64.powi(l as i32)));
        masks.push(m);
        sets.push(topology(&finer));
    }
    let fields = sets.iter().enumerate().map(|(l, t)| {
        let mut f = Field::new(t, -1.0 - l as f32);
        for n in t.leaf_numbers() { for (i, x) in f.leaf_mut(t, n).unwrap().iter_mut().enumerate() { *x = (n.get() * 512 + i as u32) as f32 + 0.125 * l as f32; } }
        f
    }).collect();
    let levels = Levels::new(sets, masks).unwrap();
    assert!(levels.is_full());
    Scene { levels, fields }
}
/// A shape's SDF: level 0 whole at h = 1, each finer level a region by colino alone, a box 0.65
/// as wide about a point of the surface.
fn shape(m: &Mesh, at: [f64; 3], count: usize) -> Scene {
    let source = Source::new(m).unwrap();
    let options = |l: usize| Options::new(0.5f64.powi(l as i32)).with_unit(Some("mm".into()));
    let c = source.convert(&options(0)).unwrap();
    assert!(c.topology.tile_count() > 0, "a tile inside");
    let (mut sets, mut fields, mut masks, mut region) = (vec![c.topology], vec![c.field], vec![], None);
    for l in 1..count {
        let (m, finer) = refine(&sets[l - 1], region.as_ref(), |c| near(c, l - 1, at, 24.0 * 0.65f64.powi(l as i32 - 1)));
        let r = source.convert_region(&options(l), &finer.iter().copied().collect::<Vec<_>>()).unwrap();
        masks.push(m);
        sets.push(r.topology);
        fields.push(r.field);
        region = Some(finer);
    }
    let levels = Levels::new(sets, masks).unwrap();
    assert!(!levels.is_full(), "marks with no leaf, or leaves past them");
    Scene { levels, fields }
}
fn scenes(which: &str) -> Vec<(String, Scene)> {
    COUNTS.iter().map(|&n| (format!("{which}, {n} levels"), match which {
        "flow" => flow(n),
        "torus" => shape(&meshes::torus(80.0, 28.0, 256), [108.0, 0.0, 0.0], n),
        _ => shape(&meshes::rod(40.0, 60.0, 1024), [0.0, 40.0, 0.0], n),
    })).collect()
}
/// Regions of the finest level whose answer lies `up` levels above it, each once.
fn regions(s: &Scene, lists: &Lists, up: usize, rng: &mut Rng) -> Vec<V> {
    let (top, from) = (s.top(), s.top() - up);
    let t = s.t(from);
    let mut origins: Vec<V> = t.leaf_numbers().map(|n| t.leaf_origin(n).unwrap()).collect();
    rng.shuffle(&mut origins);
    let mut out = BTreeSet::new();
    for _ in 0..4096 {
        for o in &origins {
            if out.len() == TAKEN { return out.into_iter().collect(); }
            let v: V = o.map(|x| ((x + rng.below(8) as i32) << up) & !7);
            if lists.get(top, v).0 == from { out.insert(v); }
        }
        if up == 0 { break; }
    }
    out.into_iter().collect()
}

/// Every reader's answers against the lists': asked at every level, of every voxel of its
/// leaves and of the 26 regions about each, then of voxels anywhere, in turn at every level.
pub fn correct() {
    println!("scene\tleaves a level\tread\tanswered by level\tby a tile\thand wrong\treader wrong\tlight wrong\tdown: answers other than the rule's\tof them from another level\tflaw, no climb: wrong\tflaw, rounded to zero: wrong\tflaw, level left out: wrong");
    let mut wrong = 0;
    for which in ["flow", "torus", "rod"] { for (name, s) in scenes(which) { wrong += compare(&name, &s); } }
    // A leaf a level at each end of the coordinates of the finest level.
    for count in COUNTS { for low in [true, false] {
        let (mut sets, mut masks) = (vec![], vec![]);
        for l in 0..count {
            let half = 1i64 << (31 - (count - 1 - l));
            let o = if low { -half } else { half - 8 } as i32;
            sets.push(topology(&BTreeSet::from([[o; 3]])));
            if l + 1 < count { masks.push(vec![if low { 1 } else { 128 }]); }
        }
        let fields = sets.iter().enumerate().map(|(l, t)| { let mut f = Field::new(t, -1.0 - l as f32); for (i, x) in f.leaf_mut(t, t.leaf_numbers().next().unwrap()).unwrap().iter_mut().enumerate() { *x = (l * 512 + i) as f32; } f }).collect();
        let s = Scene { levels: Levels::new(sets, masks).unwrap(), fields };
        wrong += compare(&format!("{} end of the coordinates, {count} levels", if low { "lower" } else { "upper" }), &s);
    }}
    println!("# wrong in all, by hand and by the two readers\t{wrong}");
    assert_eq!(wrong, 0);
}
fn compare(name: &str, s: &Scene) -> usize {
    let lists = Lists::of(s);
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut asked: Vec<(usize, V)> = vec![];
    for l in 0..=s.top() {
        let mut held: Vec<V> = lists.leaves[l].keys().copied().collect();
        rng.shuffle(&mut held);
        for o in held.iter().take(256) {
            for k in 0..27 {
                let d = [k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1];
                let Some(q) = (0..3).map(|a| o[a].checked_add(8 * d[a])).collect::<Option<Vec<_>>>() else { continue };
                asked.extend((0..512).map(|i| (l, [q[0] + i % 8, q[1] + i / 8 % 8, q[2] + i / 64])));
            }
        }
        // Anywhere: a box half as wide again as level 0's leaves.
        for _ in 0..100_000 {
            let o = held[rng.below(held.len())];
            let w = 1i64 << (6 + rng.below(3));
            asked.push((l, o.map(|x| (i64::from(x) + rng.below(2 * w as usize) as i64 - w).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)));
        }
    }
    // The same voxel asked at another level next, so that what is kept must tell levels apart.
    let turns: Vec<(usize, V)> = asked.iter().step_by(97).flat_map(|(_, v)| (0..=s.top()).map(|l| (l, *v))).collect();
    asked.extend(turns);
    let truth: Vec<(usize, u32)> = asked.iter().map(|(l, v)| { let (k, x) = lists.get(*l, *v); (k, x.to_bits()) }).collect();
    let mut from = vec![0usize; s.top() + 1];
    for t in &truth { from[t.0] += 1; }
    let in_tile = asked.iter().zip(&truth).filter(|((l, v), t)| t.0 == 0 && matches!(s.t(0).locate(coarser(*v, *l)), Location::Tile(..))).count();
    let miss = |get: &mut dyn FnMut(usize, V) -> (usize, f32)| asked.iter().zip(&truth).map(|((l, v), t)| { let (k, x) = get(*l, *v); (usize::from((k, x.to_bits()) != *t), usize::from(k != t.0)) }).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    let mut hand = Hand { acc: s.accessors() };
    let mut down = Down { s, acc: s.accessors() };
    let mut light = Light::new(s);
    let c = miss(&mut |l, v| light.get(l, v)).0;
    let a = miss(&mut |l, v| hand.get(l, v)).0;
    let d = miss(&mut |l, v| down.get(l, v));
    let mut by = |flaw| { let mut k = Kept::new(s, flaw); miss(&mut |l, v| k.get(l, v)).0 };
    let (b, flaws) = (by(Flaw::None), [Flaw::NoClimb, Flaw::Truncated, Flaw::NoLevelInKey].map(&mut by));
    let sum = |x: Vec<usize>| x.iter().map(ToString::to_string).collect::<Vec<_>>().join("+");
    println!("{name}\t{}\t{}\t{}\t{in_tile}\t{a}\t{b}\t{c}\t{}\t{}\t{}\t{}\t{}", sum(lists.leaves.iter().map(BTreeMap::len).collect()), asked.len(), sum(from), d.0, d.1, flaws[0], flaws[1], flaws[2]);
    assert!(flaws[0] > 0 && flaws[2] > 0, "the comparison sees each flaw");
    a + b + c
}

/// Each reader over the same voxels, asked at the finest level, on one thread.
pub fn time(which: &str) {
    for (name, s) in &scenes(which) {
        let (lists, top) = (Lists::of(s), s.top());
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        let mut own: Vec<V> = lists.leaves[top].keys().copied().collect();
        own.truncate(TAKEN);
        let voxels = |o: &V| { let o = *o; (0..512).map(move |i| [o[0] + i % 8, o[1] + i / 8 % 8, o[2] + i / 64]) };
        let mut lines: Vec<(String, Vec<V>, bool)> = vec![("own leaves in order".into(), own.iter().flat_map(voxels).collect(), true)];
        // Each voxel's six neighbours, as a stencil asks, some past the level's edge.
        let six: Vec<V> = own.iter().take(TAKEN / 6).flat_map(voxels).flat_map(|v| (0..6).map(move |d| { let mut w = v; w[d / 2] += if d % 2 == 0 { -1 } else { 1 }; w })).collect();
        let past = six.iter().filter(|v| lists.get(top, **v).0 != top).count();
        assert!(past > 0);
        println!("# {name}: leaves {}; of a voxel's six neighbours {past} of {} answered from above", lists.leaves.iter().map(|l| l.len().to_string()).collect::<Vec<_>>().join("+"), six.len());
        lines.push(("six neighbours".into(), six, true));
        for up in 0..=top {
            let r = regions(s, &lists, up, &mut rng);
            assert!(r.len() >= 32, "{name}: {} regions {up} up", r.len());
            let mut v: Vec<V> = r.iter().flat_map(voxels).collect();
            assert!(v.iter().step_by(61).all(|v| lists.get(top, *v).0 == top - up));
            println!("# {name}: {} regions answered {up} up", r.len());
            lines.push((format!("answered {up} up, by region"), v.clone(), false));
            rng.shuffle(&mut v);
            lines.push((format!("answered {up} up, at random"), v, false));
        }
        let mut items: Vec<Item> = vec![];
        for (what, v, lone) in &lines {
            let n = v.len();
            if *lone { items.push((format!("{name}: {what}: one accessor"), n, Box::new(move || { let mut a = ValueAccessor::new(s.t(top), &s.fields[top]).unwrap(); timed(|| { black_box(v.iter().fold(0.0f32, |x, v| x + a.get(*v))); }) }))); }
            items.push((format!("{name}: {what}: hand"), n, Box::new(move || { let mut a = Hand { acc: s.accessors() }; timed(|| { black_box(v.iter().fold(0.0f32, |x, v| { let (l, y) = a.get(top, *v); x + y + l as f32 })); }) })));
            items.push((format!("{name}: {what}: reader"), n, Box::new(move || { let mut a = Kept::new(s, Flaw::None); timed(|| { black_box(v.iter().fold(0.0f32, |x, v| { let (l, y) = a.get(top, *v); x + y + l as f32 })); }) })));
            items.push((format!("{name}: {what}: light"), n, Box::new(move || { let mut a = Light::new(s); timed(|| { black_box(v.iter().fold(0.0f32, |x, v| { let (l, y) = a.get(top, *v); x + y + l as f32 })); }) })));
            items.push((format!("{name}: {what}: down"), n, Box::new(move || { let mut a = Down { s, acc: s.accessors() }; timed(|| { black_box(v.iter().fold(0.0f32, |x, v| { let (l, y) = a.get(top, *v); x + y + l as f32 })); }) })));
        }
        bench(&mut items, 9);
    }
}
pub fn judge(a: &str, b: &str) {
    let ((notes, a), (_, b)) = (load(a), load(b));
    for n in notes { println!("{n}"); }
    table(&a, &b);
    let names: BTreeSet<&str> = a.keys().filter_map(|k| k.strip_suffix(": reader")).collect();
    println!("# ns a voxel, the faster process");
    println!("item\tone accessor\thand\treader\tlight\tdown");
    for n in &names {
        let ns = |x: &str| a.get(&format!("{n}: {x}")).map_or("-".into(), |t| format!("{:.2}", t.1.min(b[&format!("{n}: {x}")].1) * 1e9 / t.0));
        println!("{n}\t{}", ["one accessor", "hand", "reader", "light", "down"].map(ns).join("\t"));
    }
    for who in ["reader", "light"] {
        println!("# the {who}'s time over one accessor's, the hand's and the way down's, first / second process");
        println!("item\tover one accessor\tover hand\tover down");
        // On its own leaves over one accessor; over the hand's, own leaves, neighbours, by region, at random.
        let (mut own, mut hand, mut above) = (0.0f64, [0.0f64; 4], 0.0f64);
        for n in &names {
            let r = |x: &str| [&a, &b].map(|m| m.get(&format!("{n}: {x}")).map(|t| m[&format!("{n}: {who}")].1 / t.1));
            let show = |r: [Option<f64>; 2]| r[0].map_or("-".into(), |x| format!("{x:.3} / {:.3}", r[1].unwrap()));
            println!("{n}\t{}\t{}\t{}", show(r("one accessor")), show(r("hand")), show(r("down")));
            let top = |r: [Option<f64>; 2]| r.into_iter().flatten().fold(0.0, f64::max);
            let k = ["own leaves in order", "six neighbours", "by region", "at random"].iter().position(|e| n.ends_with(e)).unwrap();
            if k == 0 { own = own.max(top(r("one accessor"))); }
            hand[k] = hand[k].max(top(r("hand")));
            let Some((scene, rest)) = n.split_once(": answered ") else { continue };
            let (up, order) = rest.split_once(" up, ").unwrap();
            let up: f64 = up.parse().unwrap();
            let each = |m: &BTreeMap<String, (f64, f64)>, k: f64| m[&format!("{scene}: answered {k} up, {order}: {who}")];
            for m in [&a, &b] { let (x, y) = (each(m, up), each(m, 0.0)); if up > 0.0 { above = above.max(x.1 / x.0 / (y.1 / y.0) / (up + 1.0)); } }
        }
        println!("# {who}, the most: over one accessor on its own leaves {own:.3} (at most 1.1); over the hand's (at most 1): own leaves {:.3}, six neighbours {:.3}, by region {:.3}, at random {:.3}; answered from above, over the levels visited {above:.3} (at most 1)", hand[0], hand[1], hand[2], hand[3]);
    }
}
