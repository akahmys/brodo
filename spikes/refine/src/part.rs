//! Question 6: a region of a shape converted alone, by colino's steps written again over its
//! hidden API, against the whole converted by colino and cut to the region.
use crate::levels::*;
use crate::shape::{cut, place};
use crate::signs::{hollow, turned_over};
use crate::time::{Item, bench, load, table, timed};
use crate::meshes;
use brodo::error::FieldError;
use brodo::field::{Field, uniform};
use brodo::hermite::{Crossing, Crossings};
use brodo::parallel::par_update;
use brodo::topology::{LeafNumber, Location, Remap, Topology};
use brodo::tree::Axis;
use colino::bvh::Bvh;
use colino::convert::{Converted, Options, Sign, convert};
use colino::distance::{cross, on_triangle, squared, sub, unit};
use colino::inside::Inside;
use colino::intersect::{crossing, nearest};
use colino::mesh::Mesh;
use colino::winding::Winding;
use rayon::prelude::*;
use std::collections::BTreeSet;
use std::hint::black_box;
use std::time::Instant;

type P = [f64; 3];
/// The finest level's leaves asked for, and the box of leaf origins outside which none is.
pub struct Region { marked: Box<dyn Fn(V) -> bool + Sync>, lo: V, hi: V }
impl Region {
    fn new(marked: impl Fn(V) -> bool + Sync + 'static) -> Region { Region { marked: Box::new(marked), lo: [-(1 << 20); 3], hi: [1 << 20; 3] } }
    /// Leaves whose centre is within `w` voxels of `c` along every axis.
    fn boxed(c: V, w: i32) -> Region {
        Region { marked: Box::new(move |o| (0..3).all(|a| (o[a] + 4 - c[a]).abs() <= w)), lo: c.map(|x| (x - w - 8).div_euclid(8) * 8), hi: c.map(|x| (x + w + 8).div_euclid(8) * 8) }
    }
    /// Marked, or past a marked leaf's upper sides.
    fn holds(&self, o: V) -> bool {
        (0..3).all(|a| o[a] >= self.lo[a] && o[a] <= self.hi[a]) && (0..8).any(|k| (self.marked)(std::array::from_fn(|i| o[i] - 8 * ((k >> i) & 1))))
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Flaw { None, Edge, Tree }
struct Part { t: Topology, sdf: Field<f32>, signs: Field<u8>, crossings: Crossings, unhit: usize, phases: Vec<(&'static str, f64)> }

fn on(t: [P; 3], p: P) -> bool { cross(sub(t[1], t[0]), sub(t[2], t[0])).iter().any(|x| *x != 0.0) && squared(p, on_triangle(p, t)) == 0.0 }
/// The triangles with area at distance 0 from `p`: none looked for unless one is.
fn touching(b: &Bvh, p: P) -> Vec<u32> {
    if b.nearest_within(p, 0.0).is_none() { return vec![]; }
    b.near_segment(p, p).into_iter().filter(|i| on(b.corners(*i).unwrap(), p)).collect()
}
fn normal(t: [P; 3]) -> P { unit(cross(sub(t[1], t[0]), sub(t[2], t[0]))).unwrap_or([0.0; 3]) }

/// The region's SDF, signs and crossings. `trees` is 1 when they share the mesh's tree, 2 when
/// each has its own, as colino's two calls do.
fn part(m: &Mesh, o: &Options, r: &Region, trees: usize, flaw: Flaw) -> Part {
    let mut phases = vec![];
    let mut clock = Instant::now();
    let mut mark = |s: &'static str| { phases.push((s, clock.elapsed().as_secs_f64())); clock = Instant::now(); };
    let (h, band) = (o.voxel_size, f64::from(o.band));
    let world = |p: P| p.map(|x| h * x);
    let near_only = || { let k = |t: &[u32; 3]| { let p = m.vertices[t[0] as usize].map(|x| (x / h).floor() as i32); r.holds(leaf_of(p)) }; Mesh::new(m.vertices.clone(), m.triangles.iter().filter(|t| k(t)).copied().collect()) };
    let winding = if flaw == Flaw::Tree { Winding::new(&near_only()).unwrap() } else { Winding::new(m).unwrap() };
    for _ in 1..trees { black_box(Winding::new(m).unwrap()); }
    mark("the mesh's tree");
    let bvh = winding.bvh();
    let inside = Inside::new(&winding, o.sign, o.accuracy);
    let sign = |p: P, touched: bool| touched || match o.sign { Sign::Winding => winding.number(p, o.accuracy) >= 0.5, _ => inside.at(p) };

    let reach = (band + 3f64.sqrt() * 4.0) * h;
    let cells = (0..bvh.len()).into_par_iter().filter_map(|i| bvh.corners(i)).fold(BTreeSet::new, |mut s, t| {
        let ix = t.map(|p| p.map(|x| x / h));
        let lo: V = std::array::from_fn(|k| (((ix.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min) - band - 0.5).ceil() as i32).div_euclid(8) * 8).max(r.lo[k]));
        let hi: V = std::array::from_fn(|k| (((ix.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max) + band - 0.5).floor() as i32).div_euclid(8) * 8).min(r.hi[k]));
        for z in (lo[2]..=hi[2]).step_by(8) { for y in (lo[1]..=hi[1]).step_by(8) { for x in (lo[0]..=hi[0]).step_by(8) {
            let p = world([x, y, z].map(|c| f64::from(c) + 4.0));
            if squared(p, on_triangle(p, t)) <= reach * reach { s.insert([x, y, z]); }
        }}}
        s
    }).reduce(BTreeSet::new, |mut a, mut b| { a.append(&mut b); a });
    let t = topology(&cells.into_iter().filter(|c| r.holds(*c)).collect());
    mark("candidate leaves");

    let width = band * h;
    let edge = width as f32;
    let centre = |v: V| world(v.map(|c| f64::from(c) + 0.5));
    let mut f = Field::new(&t, edge);
    par_update(&t, &mut f, |n, x| { for (v, x) in t.leaf_voxels(n).unwrap().zip(x) { *x = bvh.nearest(centre(v)).map_or(f64::INFINITY, |d| d.0).min(width) as f32; } Ok::<(), FieldError>(()) }).unwrap();
    let trim = |t: Topology, f: Field<f32>| {
        let mut e = t.edit();
        for n in t.leaf_numbers() { if f.leaf(&t, n).unwrap().iter().all(|x| x.abs() >= edge) { e.deactivate(t.leaf_origin(n).unwrap()).unwrap(); } }
        let (t, m) = e.commit().unwrap();
        let f = f.remap(&m, &uniform::<f32>).unwrap();
        (t, f)
    };
    let (t, mut f) = trim(t, f);
    mark("distances");
    par_update(&t, &mut f, |n, x| {
        for (v, x) in t.leaf_voxels(n).unwrap().zip(x) {
            let p = centre(v);
            if sign(p, *x == 0.0 && !touching(bvh, p).is_empty()) { *x = if *x == 0.0 { -f32::MIN_POSITIVE } else { -*x }; }
        }
        Ok::<(), FieldError>(())
    }).unwrap();
    let (t, f) = trim(t, f);
    mark("the SDF's signs");

    let corner = |v: V| world(v.map(f64::from));
    let at = |v: V| u8::from(sign(corner(v), !touching(bvh, corner(v)).is_empty()));
    let mut signs = Field::new(&t, 0u8);
    par_update(&t, &mut signs, |n, x| { for (v, x) in t.leaf_voxels(n).unwrap().zip(x) { *x = at(v); } Ok::<(), FieldError>(()) }).unwrap();
    mark("the corners' signs");
    let leaves: Vec<LeafNumber> = t.leaf_numbers().collect();
    let found: Vec<([Vec<(usize, Crossing)>; 3], usize)> = leaves.par_iter().map(|&n| {
        let (mut out, mut unhit): ([Vec<_>; 3], _) = (Default::default(), 0);
        let (mine, dist) = (signs.leaf(&t, n).unwrap(), f.leaf(&t, n).unwrap());
        for (k, list) in out.iter_mut().enumerate() { for (i, v) in t.leaf_voxels(n).unwrap().enumerate() {
            let w: V = std::array::from_fn(|a| v[a] + i32::from(a == k));
            // Past the region's leaves the sign is found on its own, but where the surface is
            // a voxel or more from `v`'s centre, and so off the edge, whose ends then agree.
            let far = match t.locate(w) { Location::Leaf(l) => signs.leaf(&t, l).unwrap()[place(w)], _ if flaw == Flaw::Edge => 0, _ if f64::from(dist[i].abs()) >= h => mine[i], _ => at(w) };
            if far == mine[i] { continue; }
            let (a, b, low) = (corner(v), corner(w), mine[i] == 1);
            let mut best: Option<(f64, u32)> = None;
            for j in bvh.near_segment(a, b) {
                if let Some(s) = crossing(a, b, bvh.corners(j).unwrap()) && best.is_none_or(|(b, _)| if low { s < b } else { s > b }) { best = Some((s, j)); }
            }
            let mut hit = best.is_some();
            let (mut s, mut j) = best.unwrap_or_else(|| {
                // None lies nearer the edge than the nearest to its lower end does.
                let d = bvh.nearest(a).unwrap().0 * (1.0 + 1e-9) + 1e-9;
                let near = bvh.near_segment(a.map(|x| x - d), b.map(|x| x + d));
                let x = near.into_iter().filter(|j| normal(bvh.corners(*j).unwrap()) != [0.0; 3]).map(|j| (nearest(a, b, bvh.corners(j).unwrap()), j)).min_by(|x, y| x.0.1.total_cmp(&y.0.1).then(x.1.cmp(&y.1))).unwrap();
                (x.0.0, x.1)
            });
            let (end, frac) = if low { (a, 0.0) } else { (b, 1.0) };
            let along = |j: u32| normal(bvh.corners(j).unwrap())[k].abs();
            if let Some(q) = touching(bvh, end).into_iter().max_by(|x, y| along(*x).total_cmp(&along(*y)).then(y.cmp(x))) { (s, j, hit) = (frac, q, true); }
            unhit += usize::from(!hit);
            let mut q = normal(bvh.corners(j).unwrap());
            if if low { q[k] < 0.0 } else { q[k] > 0.0 } { q = q.map(|x| -x); }
            list.push((i, Crossing::new(s as f32, q.map(|x| x as f32), m.group(j as usize))));
        }}
        (out, unhit)
    }).collect();
    let mut b = Crossings::builder(&t);
    for (n, (c, _)) in leaves.iter().zip(&found) { b.leaf(*n, [&c[0], &c[1], &c[2]]).unwrap(); }
    let crossings = b.build().unwrap();
    mark("the crossings");
    Part { unhit: found.iter().map(|x| x.1).sum(), t, sdf: f, signs, crossings, phases }
}

fn options(h: f64, sign: Sign) -> Options { Options::new(h).with_unit(Some("mm".into())).with_sign(sign) }
struct Differ { leaves: usize, of: usize, only: usize, sdf: usize, signs: usize, edges: usize, crossings: usize }
impl Differ { fn any(&self) -> usize { self.only + self.sdf + self.signs + self.crossings } }
/// What differs from the whole cut to the region: leaves in one alone, and the bits of values,
/// signs and crossings.
fn differ(c: &Converted, s: &brodo::hermite::Hermite, r: &Region, p: &Part) -> Differ {
    let all: Set = c.topology.leaf_numbers().map(|n| c.topology.leaf_origin(n).unwrap()).collect();
    let keep: Set = all.iter().copied().filter(|o| r.holds(*o)).collect();
    let mine: Set = p.t.leaf_numbers().map(|n| p.t.leaf_origin(n).unwrap()).collect();
    let mut d = Differ { leaves: keep.len(), of: all.len(), only: keep.symmetric_difference(&mine).count(), sdf: 0, signs: 0, edges: 0, crossings: 0 };
    let (t, signs, cr) = cut(s, &keep);
    let sdf = c.field.remap(&Remap::between(&c.topology, &t).unwrap(), &uniform).unwrap();
    for o in keep.intersection(&mine) {
        let (Location::Leaf(a), Location::Leaf(b)) = (t.locate(*o), p.t.locate(*o)) else { panic!("in both") };
        d.sdf += sdf.leaf(&t, a).unwrap().iter().zip(p.sdf.leaf(&p.t, b).unwrap()).filter(|(x, y)| x.to_bits() != y.to_bits()).count();
        d.signs += signs.leaf(&t, a).unwrap().iter().zip(p.signs.leaf(&p.t, b).unwrap()).filter(|(x, y)| x != y).count();
        for k in Axis::ALL { for i in 0..512 {
            let bits = |c: Option<Crossing>| c.map(|c| (c.fraction.to_bits(), c.normal.map(f32::to_bits), c.group));
            let (x, y) = (bits(cr.get(a, k, i)), bits(p.crossings.get(b, k, i)));
            d.edges += usize::from(x.is_some());
            d.crossings += usize::from(x != y);
        }}
    }
    d
}
pub fn same() {
    let grouped = |m: Mesh| { let n = m.triangles.len(); m.with_groups((0..n).map(|i| (i % 3) as u32).collect(), vec![String::new(), "a".into(), "b".into()]) };
    let torus = || meshes::torus(20.0, 7.0, 256);
    let slit = |g: f64| meshes::boxes(&[([-9.7; 3], [0.3, 9.7, 9.7]), ([0.3 + g, -9.7, -9.7], [9.7; 3])]);
    let turned = meshes::turned(&meshes::boxes(&[([-12.3, -7.1, -9.4], [11.8, 8.6, 10.2])]));
    let sound = vec![("torus in three groups", grouped(torus())), ("slit 0.6h", slit(0.6)), ("slit 1.7h", slit(1.7)), ("turned box", turned.clone()), ("box on lattice planes", grouped(meshes::boxes(&[([-9.0; 3], [9.0, 8.5, 10.0])]))), ("hollow box", hollow()), ("sliver rod", meshes::rod(10.0, 30.0, 1024))];
    let broken = vec![("torus, a wide hole", meshes::holed(&torus(), [10.0, -8.0, -8.0], [30.0, 8.0, 8.0])), ("torus, a wide patch turned over", turned_over(&torus(), |_, p| p[0] > 10.0 && p[1].abs() < 8.0)), ("box without a side", Mesh::new(turned.vertices.clone(), turned.triangles[2..].to_vec()))];
    println!("sign\tshape\tregion at h/2\tleaves\tof\tleaves in one alone\tSDF values\tcorner signs\tcrossed edges\tcrossings\tunhit");
    let regions: [(&str, fn() -> Region); 4] = [
        ("slab", || Region::new(|o| o[0] >= 0 && (o[1] == 0 || o[1] == -8))),
        ("quarter", || Region::new(|o| o[0] < 8 && o[1] >= 0)),
        ("scattered leaves", || Region::new(|o| (o[0] / 8 * 73 + o[1] / 8 * 179 + o[2] / 8 * 283).rem_euclid(41) == 0)),
        ("everywhere", || Region::new(|_| true)),
    ];
    let mut held = [0usize; 2];
    for (k, list) in [sound, broken].iter().enumerate() { for sign in [Sign::Winding, Sign::Parity] { for (name, m) in list {
        let o = options(0.5, sign);
        let c = convert(m, &o).unwrap();
        let what = format!("{}\t{name}", if sign == Sign::Winding { "winding" } else { "parity" });
        let s = match colino::hermite::hermite(m, &c) { Ok(s) => s, Err(e) => { println!("{what}\tcolino refuses the whole's Hermite data: {e}"); continue; } };
        for (region, make) in &regions {
            let r = make();
            let p = part(m, &o, &r, 1, Flaw::None);
            let d = differ(&c, &s.set, &r, &p);
            println!("{what}\t{region}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", d.leaves, d.of, d.only, d.sdf, d.signs, d.edges, d.crossings, p.unhit);
            assert!(d.edges > 0, "the region holds some of the surface");
            assert!(d.leaves < d.of || *region == "everywhere");
            held[k] += d.any();
        }
    }}}
    println!("# differences in all: closed meshes {}, broken ones {}", held[0], held[1]);
    let (m, o) = (torus(), options(0.5, Sign::Winding));
    let c = convert(&m, &o).unwrap();
    let s = colino::hermite::hermite(&m, &c).unwrap().set;
    for (what, flaw) in [("past the region taken as outside", Flaw::Edge), ("the tree of the region's triangles alone", Flaw::Tree)] {
        let r = (regions[1].1)();
        let d = differ(&c, &s, &r, &part(&m, &o, &r, 1, flaw));
        println!("defect: {what}, torus, quarter\t{} SDF values, {} signs, {} crossings differ", d.sdf, d.signs, d.crossings);
        assert!(d.any() > 0);
    }
}

/// The widest box about a point of the surface holding at most `share` of the leaves, those
/// past its upper sides counted.
fn widest(all: &[V], c: V, share: f64) -> Region {
    let count = |w: i32| { let r = Region::boxed(c, w); all.iter().filter(|o| r.holds(**o)).count() };
    let w = (1..400).take_while(|w| count(*w) as f64 <= share * all.len() as f64).last().expect("a region so small");
    assert!(count(w) > 0);
    Region::boxed(c, w)
}
pub fn time(which: &str) {
    let (m, name, at, tops): (Mesh, &str, P, &[u32]) = match which {
        "torus" => (meshes::torus(20.0, 7.0, 256), "torus of 131072", [27.0, 0.0, 0.0], &[1, 2, 4]),
        "fine" => (meshes::torus(20.0, 7.0, 724), "torus of 1048352", [27.0, 0.0, 0.0], &[2, 4]),
        _ => (meshes::rod(10.0, 30.0, 1024), "sliver rod of 4096", [0.0, 10.0, 0.0], &[1, 2]),
    };
    for top in tops {
        let o = options(1.0 / f64::from(*top), Sign::Winding);
        let c = convert(&m, &o).unwrap();
        let s = colino::hermite::hermite(&m, &c).unwrap().set;
        let all: Vec<V> = c.topology.leaf_numbers().map(|n| c.topology.leaf_origin(n).unwrap()).collect();
        let mid = at.map(|x| (x * f64::from(*top)).round() as i32);
        let made: Vec<(String, usize, Region)> = [("1/4", 0.25), ("1/8", 0.125), ("1/16", 0.0625), ("everywhere", 1.0)].into_iter().map(|(n, share)| {
            let r = if share == 1.0 { Region::new(|_| true) } else { widest(&all, mid, share) };
            let p = part(&m, &o, &r, 1, Flaw::None);
            let d = differ(&c, &s, &r, &p);
            assert_eq!(d.any(), 0, "{name} {n}: the same bits");
            (n.to_owned(), d.leaves, r)
        }).collect();
        let n = |x: &str| format!("{name}, h/{top}: {x}");
        let (m, o) = (&m, &o);
        let mut items: Vec<Item> = vec![
            (n("whole, SDF and Hermite data by colino"), all.len(), Box::new(move || timed(|| { let c = convert(m, o).unwrap(); black_box(colino::hermite::hermite(m, &c).unwrap()); }))),
            (n("the mesh's tree"), all.len(), Box::new(move || timed(|| { black_box(Winding::new(m).unwrap()); }))),
        ];
        for (share, leaves, r) in &made { for (trees, how) in [(2, "two trees"), (1, "one tree")] {
            if share == "everywhere" && trees == 1 { continue; }
            items.push((n(&format!("{share}, {how}")), *leaves, Box::new(move || timed(|| { black_box(part(m, o, r, trees, Flaw::None)); }))));
        }}
        bench(&mut items, if which == "torus" { 9 } else { 5 });
        for (share, leaves, r) in made.iter().filter(|x| x.0 == "1/8" || x.0 == "everywhere") {
            let mut best: Vec<(&str, f64)> = vec![];
            for i in 0..3 { let p = part(m, o, r, 1, Flaw::None).phases; if i == 0 { best = p } else { for (b, x) in best.iter_mut().zip(p) { b.1 = b.1.min(x.1); } } }
            println!("# {name}, h/{top}, {share} ({leaves} leaves), ms: {}", best.iter().map(|(s, x)| format!("{s} {:.1}", x * 1e3)).collect::<Vec<_>>().join(", "));
        }
    }
}
pub fn judge(a: &str, b: &str) {
    let ((notes, a), (_, b)) = (load(a), load(b));
    table(&a, &b);
    println!("# each part's fastest of three, the first process");
    for n in notes { println!("{n}"); }
    println!("# a region alone over the whole, first / second process: over colino's whole, then over it less one tree, as if its two calls shared one; and the region's share of the leaves");
    type M = std::collections::BTreeMap<String, (f64, f64)>;
    let whole = |m: &M, s: &str| m[&format!("{s}: whole, SDF and Hermite data by colino")].1;
    let tree = |m: &M, s: &str| m[&format!("{s}: the mesh's tree")].1;
    for (k, (n, _)) in &a {
        let Some((s, x)) = k.split_once(": ") else { continue };
        if !(x.ends_with("one tree") || x.ends_with("two trees")) { continue; }
        let g = |m: &M, d: f64| m[k].1 / (whole(m, s) - d * tree(m, s));
        println!("{k}\t{:.3} / {:.3}\t{:.3} / {:.3}\t{:.4}", g(&a, 0.0), g(&b, 0.0), g(&a, 1.0), g(&b, 1.0), n / a[&format!("{s}: whole, SDF and Hermite data by colino")].0);
    }
    println!("# every level's data, h whole and 1/8 of each finer level alone, over the finest's whole by colino");
    for (shape, top) in [("torus of 131072", 2), ("torus of 131072", 4), ("sliver rod of 4096", 2)] {
        for how in ["two trees", "one tree"] {
            let g = |m: &M| (whole(m, &format!("{shape}, h/1")) + [2, 4].iter().filter(|l| **l <= top).map(|l| m[&format!("{shape}, h/{l}: 1/8, {how}")].1).sum::<f64>()) / whole(m, &format!("{shape}, h/{top}"));
            println!("{shape}, h/{top}: levels, {how}\t{:.3} / {:.3}", g(&a), g(&b));
        }
    }
}
