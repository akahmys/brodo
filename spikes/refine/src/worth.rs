//! Question 4: what levels cost for their accuracy, beside the finest grid everywhere, the
//! coarse one everywhere, and way F, today's one grid with a tile wherever it is not refined.
use crate::exact::{boxed, cube, under};
use crate::flow::*;
use crate::levels::*;
use crate::shape::{conv, cut};
use crate::surface::{Defect as Flaw, Place, contour, data};
use crate::time::{Item, bench, load, table, timed};
use crate::{live, meshes};
use brodo::error::FieldError;
use brodo::field::Field;
use brodo::gather::{GATHER_VOXELS, gather};
use brodo::hermite::Hermite;
use brodo::parallel::par_update;
use brodo::topology::{Location, TileNumber, Topology};
use brodo::tree::TileLevel;
use colino::mesh::Mesh;
use pentola::contour::dual_contour;
use rayon::prelude::*;
use std::hint::black_box;

type P = [f64; 3];
/// The domain is 8³ leaves of level 0, 64 of its voxels a side.
const N: i32 = 8;
const REGIONS: [(&str, P, P); 4] = [
    ("1/64", [32.0, 28.0, 24.0], [48.0, 44.0, 40.0]),
    ("1/8", [16.0; 3], [48.0; 3]),
    ("1/4", [16.0, 16.0, 0.0], [48.0, 48.0, 64.0]),
    ("1/2", [16.0, 0.0, 0.0], [48.0, 64.0, 64.0]),
];
const END: f64 = 0.5;
/// Two Gaussians spreading alone, D 1: a broad one, and a narrow one on its slope.
fn exact(t: f64) -> impl Fn(P) -> f64 + Sync {
    move |p| [([32.0, 32.0, 32.0], 6.0f64), ([40.0, 36.0, 32.0], 1.5)].iter().map(|(m, s): &(P, f64)| {
        let w = s * s + 2.0 * t;
        (s * s / w).powf(1.5) * (-(0..3).map(|i| (p[i] - m[i]).powi(2)).sum::<f64>() / (2.0 * w)).exp()
    }).sum()
}
fn sets(top: usize, lo: P, hi: P) -> Vec<Set> {
    let d = cube(N);
    let mut s = vec![Set::new(); top + 1];
    s[0] = d.clone();
    s[top] = under(&d, top, boxed(lo, hi));
    close(s)
}
fn build(s: &[Set]) -> Levels { Levels::build(s.iter().map(topology).collect(), false) }
fn whole(l: usize) -> Topology { topology(&under(&cube(N), l, |_, _| true)) }
/// The largest difference from the exact in the box and out of it.
fn off(values: impl Iterator<Item = (P, f64)>, lo: P, hi: P) -> (f64, f64) {
    let g = exact(END);
    values.fold((0.0, 0.0), |(a, b), (p, u)| {
        let e = (u - g(p)).abs();
        if (0..3).all(|i| p[i] > lo[i] && p[i] < hi[i]) { (f64::max(a, e), b) } else { (a, f64::max(b, e)) }
    })
}
fn centre(v: V, h: f64) -> P { v.map(|c| (f64::from(c) + 0.5) * h) }
fn steps(top: usize) -> usize { (END * 8.0 * 4f64.powi(top as i32)) as usize }

fn run_whole(l: usize) -> (Topology, Field<f64>) {
    let (t, h) = (whole(l), 0.5f64.powi(l as i32));
    let g = exact(0.0);
    let mut now = Field::new(&t, 0.0);
    par_update(&t, &mut now, |n, out| -> Result<(), FieldError> { for (v, x) in t.leaf_voxels(n).unwrap().zip(out) { *x = g(centre(v, h)); } Ok(()) }).unwrap();
    let mut next = now.clone();
    for _ in 0..steps(l) { plain_step(&t, &now, &mut next, 0.125); std::mem::swap(&mut now, &mut next); }
    (t, now)
}
fn values<'a>(t: &'a Topology, f: &'a Field<f64>, h: f64, keep: impl Fn(usize, V) -> bool + 'a) -> impl Iterator<Item = (P, f64)> + 'a {
    t.leaf_numbers().flat_map(move |n| t.leaf_voxels(n).unwrap().zip(*f.leaf(t, n).unwrap()).map(move |(v, u)| (n.get() as usize, v, u)))
        .filter(move |(n, v, _)| keep(*n, *v)).map(move |(_, v, u)| (centre(v, h), u))
}

/// Way F: leaves of the finest grid in the region, tiles of 8³ voxels in the rest. What lies
/// past each face is tabulated, as way A's relation is.
struct Tiled { t: Topology, leaf: Vec<[Next; 6]>, tile: Vec<[Next; 6]> }
#[derive(Clone, Copy, PartialEq)]
enum Next { Leaf(u32), Tile(u32), Out }
impl Tiled {
    fn new(top: usize, lo: P, hi: P) -> Tiled {
        let d = cube(N);
        let fine = under(&d, top, boxed(lo, hi));
        let empty = Topology::new();
        let mut e = empty.edit();
        for o in under(&d, top, |_, _| true) { if fine.contains(&o) { e.activate(o).unwrap(); } else { e.add_tile(TileLevel::Lower, o).unwrap(); } }
        let t = e.commit().unwrap().0;
        assert_eq!(TileLevel::Lower.edge(), 8);
        let round = |o: V| std::array::from_fn(|d| match t.locate(add(o, step_of(d).map(|x| 8 * x))) {
            Location::Leaf(n) => Next::Leaf(n.get()),
            Location::Tile(n, _) => Next::Tile(n.get()),
            _ => Next::Out,
        });
        let leaf = t.leaf_numbers().map(|n| round(t.leaf_origin(n).unwrap())).collect();
        let tile = t.tile_numbers().map(|n| round(t.tile(n).unwrap().1)).collect();
        Tiled { t, leaf, tile }
    }
    fn field<R: Real>(&self, top: usize, g: impl Fn(P) -> f64 + Sync) -> Field<R> {
        let (t, h) = (&self.t, 0.5f64.powi(top as i32));
        let mut f = Field::new(t, R::of(0.0));
        par_update(t, &mut f, |n, out| -> Result<(), FieldError> { for (v, x) in t.leaf_voxels(n).unwrap().zip(out) { *x = R::of(g(centre(v, h))); } Ok(()) }).unwrap();
        for n in t.tile_numbers() { f.set_tile(t, n, R::of(g(t.tile(n).unwrap().1.map(|c| (f64::from(c) + 4.0) * h)))).unwrap(); }
        f
    }
    /// One step; a face between a voxel and a tile spans 4 1/2 voxels, between tiles 8.
    fn step<R: Real>(&self, now: &Field<R>, next: &mut Field<R>, lam: f64) {
        let t = &self.t;
        let (one, across) = (R::of(lam), R::of(lam / 4.5));
        par_update(t, next, |n, out| -> Result<(), FieldError> {
            let sides = &self.leaf[n.get() as usize];
            if !sides.iter().any(|s| matches!(s, Next::Tile(_))) { return plain(t, now, n, one, out); }
            let mut g = [now.background(); GATHER_VOXELS];
            gather(t, now, n, &mut g)?;
            for (i, x) in out.iter_mut().enumerate() {
                let p = [i % 8, i / 8 % 8, i / 64];
                let c = (p[0] + 1) + 10 * (p[1] + 1) + 100 * (p[2] + 1);
                let mut u = g[c];
                for (d, s) in sides.iter().enumerate() {
                    let q = if d % 2 == 0 { c - [1, 10, 100][d / 2] } else { c + [1, 10, 100][d / 2] };
                    let edge = p[d / 2] == if d % 2 == 0 { 0 } else { 7 };
                    u = u + if edge && matches!(s, Next::Tile(_)) { across } else { one } * (g[q] - g[c]);
                }
                *x = u;
            }
            Ok(())
        }).unwrap();
        let leaves = now.leaves(t).unwrap();
        let new: Vec<R> = self.tile.par_iter().enumerate().map(|(n, sides)| {
            let u = now.tile(t, TileNumber::new(n as u32)).unwrap();
            let mut x = u;
            for (d, s) in sides.iter().enumerate() {
                x = x + match s {
                    Next::Tile(m) => R::of(lam / 64.0) * (now.tile(t, TileNumber::new(*m)).unwrap() - u),
                    Next::Out => R::of(lam / 64.0) * (now.background() - u),
                    Next::Leaf(m) => {
                        let (v, a, at) = (&leaves[*m as usize], d / 2, if d % 2 == 0 { 7 } else { 0 });
                        let s: R = (0..64).map(|k| { let mut p = [0; 3]; p[a] = at; p[(a + 1) % 3] = k % 8; p[(a + 2) % 3] = k / 8; v[p[0] + 8 * p[1] + 64 * p[2]] - u }).sum();
                        R::of(lam / 4.5 / 512.0) * s
                    }
                };
            }
            x
        }).collect();
        for (n, x) in new.into_iter().enumerate() { next.set_tile(t, TileNumber::new(n as u32), x).unwrap(); }
    }
}

fn bytes<T>(make: impl FnOnce() -> T) -> usize { let a = live(); let x = make(); let b = live() - a; drop(x); b }

/// The quick kernel gives the first one's values, but for rounding, over 20 steps.
fn same_step(lv: &Levels) {
    for flux in [Flux::Constant, Flux::Sloped] {
        let start = fields::<f64>(lv, |p| (p[0] * 0.3).sin() * (p[1] * 0.2).cos() + (p[2] * 0.5).sin() + 0.1 * p[0]);
        let (mut a, mut b) = (start.clone(), start.clone());
        let (mut c, mut d) = (blank(lv), blank(lv));
        for _ in 0..20 {
            step(lv, &Table, &a, &mut c, 0.125, Pick::All, Defect::None, flux);
            quick(lv, &b, &mut d, 0.125, flux);
            std::mem::swap(&mut a, &mut c);
            std::mem::swap(&mut b, &mut d);
        }
        let (mut most, mut moved) = (0.0, 0.0);
        for l in 0..a.len() {
            // A covered leaf is written by the averaging alone, in both.
            for ((x, y), z) in a[l].leaves(&lv.t[l]).unwrap().iter().zip(b[l].leaves(&lv.t[l]).unwrap()).zip(start[l].leaves(&lv.t[l]).unwrap()) {
                for ((x, y), z) in x.iter().zip(y).zip(z) { most = f64::max(most, (x - y).abs()); moved = f64::max(moved, (x - z).abs()); }
            }
        }
        assert!(most < 1e-12 && moved > 1e-2, "the kernels differ by {most}, the field moved {moved}");
    }
}
/// Errors, leaves and bytes of the flow.
pub fn flow() {
    println!("# the quick kernel gives gate A's values within 1e-12 on every set to h/4, asserted");
    println!("# largest error at time {END} in the region's box and out of it, D 1, a voxel of level 0 as the unit, f64; bytes are of topologies, what lies across faces, and one f32 field");
    println!("finest\tregion\tgrid\tsteps\tleaves\ttiles\tMB\tleaves, of the finest everywhere\tbytes, of the finest everywhere\terror in the box\tover the finest everywhere's\terror out of it\tover the coarse everywhere's");
    let row = |finest: &str, region: &str, grid: &str, steps: usize, leaves: usize, tiles: usize, b: usize, all: (usize, usize), e: Option<(f64, f64)>, to: (f64, f64)| {
        let e = e.map_or("-\t-\t-\t-".into(), |e| format!("{:.2e}\t{:.3}\t{:.2e}\t{:.3}", e.0, e.0 / to.0, e.1, e.1 / to.1));
        println!("{finest}\t{region}\t{grid}\t{steps}\t{leaves}\t{tiles}\t{:.2}\t{:.3}\t{:.3}\t{e}", b as f64 / 1e6, leaves as f64 / all.0 as f64, b as f64 / all.1 as f64);
    };
    let held = |l: usize| bytes(|| { let t = whole(l); let f = Field::new(&t, 0f32); (t, f) });
    let (ct, cf) = run_whole(0);
    let coarse: Vec<(f64, f64)> = REGIONS.iter().map(|r| off(values(&ct, &cf, 1.0, |_, _| true), r.1, r.2)).collect();
    for top in 1..=3usize {
        let h = 0.5f64.powi(top as i32);
        let name = format!("h/{}", 1 << top);
        let all = (512usize << (3 * top), held(top));
        let (t, f) = run_whole(top);
        assert_eq!(t.leaf_count(), all.0);
        for (k, (region, lo, hi)) in REGIONS.into_iter().enumerate() {
            let s = sets(top, lo, hi);
            let share = s[top].len() as f64 / all.0 as f64;
            assert_eq!(share, [1.0 / 64.0, 0.125, 0.25, 0.5][k], "the region's share of the domain");
            let near = k < 2;
            let fine = if near { off(values(&t, &f, h, |_, _| true), lo, hi) } else { (1.0, 1.0) };
            let to = (fine.0, coarse[k].1);
            if near {
                row(&name, region, "coarse everywhere", steps(0), 512, 0, held(0), all, Some(coarse[k]), to);
                row(&name, region, "finest everywhere", steps(top), all.0, 0, all.1, all, Some(fine), to);
            }
            let b = bytes(|| { let lv = build(&s); let f = blank::<f32>(&lv); (lv, f) });
            let lv = build(&s);
            let leaves = s.iter().map(Set::len).sum();
            if top < 3 { same_step(&lv); }
            for (what, flux) in [("levels, constant", Flux::Constant), ("levels, sloped", Flux::Sloped)] {
                let e = near.then(|| {
                    let mut now = fields::<f64>(&lv, exact(0.0));
                    let mut next = blank(&lv);
                    for _ in 0..steps(top) { step(&lv, &Table, &now, &mut next, 0.125, Pick::All, Defect::None, flux); std::mem::swap(&mut now, &mut next); }
                    (0..=top).map(|l| off(values(&lv.t[l], &now[l], 0.5f64.powi(l as i32), |n, v| lv.rel[l].refined[n] >> octant(v.map(|x| x.rem_euclid(8))) & 1 == 0), lo, hi)).fold((0.0, 0.0), |a, b| (f64::max(a.0, b.0), f64::max(a.1, b.1)))
                });
                if near || flux == Flux::Constant { row(&name, region, what, steps(top), leaves, 0, b, all, e, to); }
            }
            let b = bytes(|| { let w = Tiled::new(top, lo, hi); let f = Field::new(&w.t, 0f32); (w, f) });
            let w = Tiled::new(top, lo, hi);
            let e = near.then(|| {
                let mut now = w.field::<f64>(top, exact(0.0));
                let sum = |f: &Field<f64>| f.leaves(&w.t).unwrap().iter().flatten().sum::<f64>() + 512.0 * w.t.tile_numbers().map(|n| f.tile(&w.t, n).unwrap()).sum::<f64>();
                let first = sum(&now);
                let mut next = now.clone();
                for _ in 0..steps(top) { w.step(&now, &mut next, 0.125); std::mem::swap(&mut now, &mut next); }
                assert!((sum(&now) / first - 1.0).abs() < 1e-4, "way F keeps its sum but for what leaves the domain");
                let tiles: Vec<_> = w.t.tile_numbers().map(|n| (w.t.tile(n).unwrap().1.map(|c| (f64::from(c) + 4.0) * h), now.tile(&w.t, n).unwrap())).collect();
                off(values(&w.t, &now, h, |_, _| true).chain(tiles), lo, hi)
            });
            row(&name, region, "one grid and tiles", steps(top), w.t.leaf_count(), w.t.tile_count(), b, all, e, to);
        }
    }
}

struct Sh { name: &'static str, mesh: Mesh, near: fn(P) -> bool }
fn shapes() -> Vec<Sh> {
    vec![
        Sh { name: "torus", mesh: meshes::torus(20.0, 7.0, 256), near: |p| p[0] >= 0.0 && p[1].abs() < 8.0 },
        Sh { name: "sliver rod", mesh: meshes::rod(10.0, 30.0, 1024), near: |p| p[0].abs() < 8.0 && p[1] >= 0.0 && p[2].abs() < 8.0 },
    ]
}
/// The share of the mesh's area in the region, each triangle cut into small ones.
fn share(m: &Mesh, near: fn(P) -> bool) -> f64 {
    let (mut all, mut part) = (0.0, 0.0);
    for t in &m.triangles {
        let [a, b, c] = t.map(|i| m.vertices[i as usize]);
        let (u, v): (P, P) = (std::array::from_fn(|i| b[i] - a[i]), std::array::from_fn(|i| c[i] - a[i]));
        let area = (0..3).map(|i| (u[(i + 1) % 3] * v[(i + 2) % 3] - u[(i + 2) % 3] * v[(i + 1) % 3]).powi(2)).sum::<f64>().sqrt() / 2.0;
        const K: u32 = 60;
        let mut hits = 0u32;
        for i in 0..K { for j in 0..K {
            let (x, y) = ((f64::from(i) + 0.5) / f64::from(K), (f64::from(j) + 0.5) / f64::from(K));
            let (x, y) = if x + y > 1.0 { (1.0 - x, 1.0 - y) } else { (x, y) };
            hits += u32::from(near(std::array::from_fn(|i| a[i] + x * u[i] + y * v[i])));
        }}
        all += area;
        part += area * f64::from(hits) / f64::from(K * K);
    }
    part / all
}
fn hermite(m: &Mesh, l: usize) -> Hermite { colino::hermite::hermite(m, &conv(m, 0.5f64.powi(l as i32))).unwrap().set }
fn every(t: &Topology) -> Set { t.leaf_numbers().map(|n| t.leaf_origin(n).unwrap()).collect() }
/// Leaves and bytes of the shapes' Hermite data, marks and upper leaves with them.
pub fn shape() {
    println!("# Hermite data round a surface; the levels' with their marks and the leaves past the region's upper sides");
    println!("shape\ttriangles\tregion's share of the surface\tfinest\tleaves by level\tleaves\tfinest everywhere\tratio\tMB\tfinest everywhere MB\tratio");
    for s in shapes() {
        let part = share(&s.mesh, s.near);
        let full: Vec<Hermite> = (0..=3).map(|l| hermite(&s.mesh, l)).collect();
        for top in 1..=3 {
            let near = s.near;
            let refined = move |_: usize, p: P| near(p);
            let d = data(&full[..=top], &refined, true);
            let per: Vec<usize> = d.held.iter().map(|h| h.0.leaf_count()).collect();
            // Each made anew, since a clone shares what it can.
            let b: usize = (0..=top).map(|l| bytes(|| cut(&full[l], &every(&d.held[l].0))) + per[l]).sum();
            let all = bytes(|| cut(&full[top], &every(full[top].topology())));
            let (a, w) = (per.iter().sum::<usize>(), full[top].topology().leaf_count());
            println!("{}\t{}\t{part:.4}\th/{}\t{}\t{a}\t{w}\t{:.3}\t{:.2}\t{:.2}\t{:.3}", s.name, s.mesh.triangles.len(), 1 << top, per.iter().map(ToString::to_string).collect::<Vec<_>>().join("+"), a as f64 / w as f64, b as f64 / 1e6, all as f64 / 1e6, b as f64 / all as f64);
        }
    }
}

/// The steps' times. All of one finest level take as many steps to the same end.
pub fn flow_time() {
    let g = |p: P| (p[0] * 0.1).sin() + p[1] * 0.01 + p[2] * 0.02;
    for top in 0..=3usize {
        let t = whole(top);
        let mut now = Field::new(&t, 0f32);
        for (n, v) in t.leaf_numbers().zip(0..) { now.leaf_mut(&t, n).unwrap().fill(v as f32 * 1e-6); }
        let mut next = now.clone();
        let made: Vec<_> = if top == 0 { vec![] } else { REGIONS.iter().map(|(r, lo, hi)| {
            let lv = build(&sets(top, *lo, *hi));
            let f = fields::<f32>(&lv, g);
            let w = Tiled::new(top, *lo, *hi);
            let tiled = w.field::<f32>(top, g);
            (r, lv, f, w, tiled)
        }).collect() };
        let mut items: Vec<Item> = vec![(format!("h/{} everywhere", 1 << top), t.leaf_count(), Box::new(|| timed(|| plain_step(&t, &now, &mut next, 0.125))))];
        for (r, lv, f, w, tiled) in &made {
            let n: usize = lv.t.iter().map(Topology::leaf_count).sum();
            for (what, flux) in [("constant", Flux::Constant), ("sloped", Flux::Sloped)] {
                let mut out = blank::<f32>(lv);
                items.push((format!("h/{}, {r}: levels, {what}", 1 << top), n, Box::new(move || timed(|| step(lv, &Table, f, &mut out, 0.125, Pick::All, Defect::None, flux)))));
            }
            for (what, flux) in [("constant", Flux::Constant), ("sloped", Flux::Sloped)] {
                let mut out = blank::<f32>(lv);
                items.push((format!("h/{}, {r}: levels, {what}, quick", 1 << top), n, Box::new(move || timed(|| quick(lv, f, &mut out, 0.125, flux)))));
            }
            let mut out = tiled.clone();
            items.push((format!("h/{}, {r}: one grid and tiles", 1 << top), w.t.leaf_count(), Box::new(move || timed(|| w.step(tiled, &mut out, 0.125)))));
        }
        bench(&mut items, 15);
    }
}
/// From the mesh to the surface. The levels convert the whole shape at every level, then cut,
/// since colino converts no region alone (question 6).
pub fn shape_time() {
    for s in shapes() {
        // The rod's slivers take ten seconds to convert at h/4.
        for top in 1..=if s.name == "torus" { 2 } else { 1usize } {
            let near = s.near;
            let refined = move |_: usize, p: P| near(p);
            let full: Vec<Hermite> = (0..=top).map(|l| hermite(&s.mesh, l)).collect();
            let meta = conv(&s.mesh, 0.5f64.powi(top as i32)).meta;
            let (d, one) = (data(&full, &refined, true), data(&full[top..], &|_, _| false, true));
            let (m, full, d, one, meta, refined) = (&s.mesh, &full, &d, &one, &meta, &refined);
            let n = |x: &str| format!("{}, h/{}: {x}", s.name, 1 << top);
            let mut items: Vec<Item> = vec![
                (n("finest converted"), full[top].topology().leaf_count(), Box::new(move || timed(|| { black_box(hermite(m, top)); }))),
                (n("every level converted"), full.iter().map(|f| f.topology().leaf_count()).sum(), Box::new(move || timed(|| for l in 0..=top { black_box(hermite(m, l)); }))),
                (n("levels cut"), d.held.iter().map(|h| h.0.leaf_count()).sum(), Box::new(move || timed(|| { black_box(data(full, refined, true)); }))),
                (n("finest contoured by pentola"), full[top].topology().leaf_count(), Box::new(move || timed(|| { black_box(dual_contour(&full[top], meta).unwrap()); }))),
                (n("finest contoured by the spike"), full[top].topology().leaf_count(), Box::new(move || timed(|| { black_box(contour(one, Place::Own, Flaw::None)); }))),
                (n("levels contoured by the spike"), d.held.iter().map(|h| h.0.leaf_count()).sum(), Box::new(move || timed(|| { black_box(contour(d, Place::Own, Flaw::None)); }))),
            ];
            bench(&mut items, 5);
        }
    }
}
pub fn judge(a: &str, b: &str) {
    let ((_, a), (_, b)) = (load(a), load(b));
    table(&a, &b);
    println!("# over the finest everywhere, first / second process");
    let both = |f: &dyn Fn(&std::collections::BTreeMap<String, (f64, f64)>) -> f64| format!("{:.3} / {:.3}", f(&a), f(&b));
    for k in a.keys().filter(|k| k.contains(": levels, ") || k.contains("tiles")) {
        let w = format!("{} everywhere", &k[..3]);
        println!("a step, {k}\t{}", both(&|m| m[k].1 / m[&w].1));
    }
    for k in a.keys().filter(|k| k.ends_with(": finest converted")) {
        let s = &k[..k.len() - "finest converted".len()];
        let g = |m: &std::collections::BTreeMap<String, (f64, f64)>, x: &str| m[&format!("{s}{x}")].1;
        println!("{s}mesh to surface, the whole converted\t{}", both(&|m| (g(m, "every level converted") + g(m, "levels cut") + g(m, "levels contoured by the spike")) / (g(m, "finest converted") + g(m, "finest contoured by the spike"))));
        println!("{s}contouring alone, both by the spike\t{}", both(&|m| g(m, "levels contoured by the spike") / g(m, "finest contoured by the spike")));
    }
}
