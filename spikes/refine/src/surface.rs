//! Question 1: Hermite data's surface across levels, by Dual Contouring's rule for octrees
//! (Ju et al. 2002, §3.2): a polygon for each crossed edge no finer cell's edge lies in, of the
//! cells that hold it. The data are what question 2 found a set must hold: each level cut to
//! the region, with the leaves past its upper sides.
use crate::levels::*;
use crate::shape::{conv, cut, place};
use crate::solve::{Sample, solve};
use crate::{meshes, repair};
use brodo::field::Field;
use brodo::hermite::{Crossing, Crossings, Hermite};
use brodo::meta::GridMeta;
use brodo::topology::{Location, Topology};
use brodo::tree::Axis;
use colino::mesh::Mesh;
use pentola::contour::{Options, dual_contour_with};
use pentola::nearest::Nearest;
use pentola::surface::Surface;
use rayon::prelude::*;
use std::collections::BTreeMap;

type P = [f64; 3];
type Cell = (usize, V);
pub type Region = dyn Fn(usize, P) -> bool + Sync;

/// Levels of Hermite data, and which octants of each are refined, by an octant's centre.
pub struct Data<'a> { pub held: Vec<(Topology, Field<u8>, Crossings)>, refined: &'a Region }

impl Data<'_> {
    /// Whether voxel `c` of level `l` is refined.
    fn marked(&self, l: usize, c: V) -> bool {
        let h = 0.5f64.powi(l as i32);
        l + 1 < self.held.len() && (self.refined)(l, c.map(|x| (f64::from(x.div_euclid(4)) + 0.5) * 4.0 * h))
    }
    /// Whether the levels above refine as far as voxel `c` of level `l`.
    fn covered(&self, l: usize, c: V) -> bool {
        (0..l).all(|k| self.marked(k, c.map(|x| x.div_euclid(1 << (l - k)))))
    }
    /// The cell in use over voxel `c` of level `l`; none where finer ones are.
    fn cell(&self, l: usize, c: V) -> Option<Cell> {
        if self.covered(l, c) { return (!self.marked(l, c)).then_some((l, c)); }
        (0..l).rev().map(|k| (k, c.map(|x| x.div_euclid(1 << (l - k))))).find(|&(k, c)| self.covered(k, c))
    }
}
/// The data of `full`, one set a level, cut to the region; `upper` keeps the leaves past its
/// upper sides.
pub fn data<'a>(full: &[Hermite], refined: &'a Region, upper: bool) -> Data<'a> {
    let mut d = Data { held: full.iter().map(|s| (s.topology().clone(), s.signs().clone(), s.crossings().clone())).collect(), refined };
    let cuts: Vec<_> = (1..full.len()).map(|l| {
        let t = full[l].topology();
        let keep: Set = t.leaf_numbers().map(|n| t.leaf_origin(n).unwrap())
            .filter(|o| (0..if upper { 8 } else { 1 }).any(|k| d.covered(l, std::array::from_fn(|i| o[i] - 8 * ((k >> i) & 1))))).collect();
        cut(&full[l], &keep)
    }).collect();
    for (h, c) in d.held[1..].iter_mut().zip(cuts) { *h = c; }
    d
}

/// Which crossings place a coarse cell's vertex beside finer cells: all those of the edges in
/// use on its faces, or those of its own twelve edges where it has any.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place { InUse, Own }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Defect { None, CoarseKept, NoVertex }

struct Edge { l: usize, v: V, a: usize, inside: bool, x: Crossing }
pub struct Made { mesh: Mesh, fixed: Mesh, cells: Vec<Cell>, polygons: Vec<[u32; 4]>, seam: Vec<bool>, lone: Vec<bool>, kinds: [usize; 5], bare: usize, step: usize }

/// The four cells round an edge, as pentola orders them.
fn around(v: V, a: usize, inside: bool) -> [V; 4] {
    let (b, c) = ((a + 1) % 3, (a + 2) % 3);
    let less = |s: &[usize]| { let mut q = v; for &k in s { q[k] -= 1; } q };
    let mut q = [less(&[b, c]), less(&[c]), v, less(&[b])];
    if !inside { q.reverse(); }
    q
}

pub fn contour(d: &Data, how: Place, defect: Defect) -> Made {
    let mut edges = vec![];
    let mut kinds = [0; 5];
    let mut step = 0;
    for (l, (t, signs, x)) in d.held.iter().enumerate() {
        for n in t.leaf_numbers() {
            let s = signs.leaf(t, n).unwrap();
            for (a, axis) in Axis::ALL.into_iter().enumerate() {
                for (i, v) in t.leaf_voxels(n).unwrap().enumerate() {
                    let Some(x) = x.get(n, axis, i) else { continue };
                    let e = Edge { l, v, a, inside: s[i] == 1, x };
                    let round = around(v, a, true).map(|c| d.cell(l, c));
                    // In use: a cell of this level holds it, and none finer lies round it.
                    if !round.iter().flatten().any(|c| c.0 == l) { continue; }
                    if round.iter().any(Option::is_none) && defect != Defect::CoarseKept { continue; }
                    let mut coarse: Vec<Cell> = round.iter().flatten().filter(|c| c.0 < l).copied().collect();
                    step = step.max(coarse.iter().map(|c| l - c.0).max().unwrap_or(0));
                    let places = coarse.len();
                    coarse.dedup();
                    // In a coarse cell's face; or beside one, two or three quarters of coarse cells.
                    kinds[if places == 0 { 0 } else if places == 2 && (coarse.len() == 1 || coarse[0] == coarse[coarse.len() - 1]) { 1 } else { places + 1 }] += 1;
                    edges.push(e);
                }
            }
        }
    }
    // The same, with the cell of a finer place taken to be the coarse one over it, for the defect.
    let cell = |l: usize, c: V| d.cell(l, c).unwrap_or((l, c));
    let mut of: Vec<(Cell, u32)> = vec![];
    for (n, e) in edges.iter().enumerate() {
        let mut c = around(e.v, e.a, e.inside).map(|c| cell(e.l, c)).to_vec();
        c.sort_unstable();
        c.dedup();
        of.extend(c.into_iter().map(|c| (c, n as u32)));
    }
    of.sort_unstable();
    let (mut cells, mut vertices, mut mass, mut seam, mut lone, mut bare) = (vec![], vec![], vec![], vec![], vec![], 0);
    let mut index = BTreeMap::new();
    for mine in of.chunk_by(|a, b| a.0 == b.0) {
        let (l, c) = mine[0].0;
        let sample = |k: usize, v: V, a: usize, x: &Crossing| -> Sample {
            let s = f64::from(1 << (k - l));
            let mut p = [0, 1, 2].map(|i| f64::from(v[i]) - f64::from(c[i]) * s);
            p[a] += f64::from(x.fraction);
            (if k == l { p } else { p.map(|x| x / s) }, x.normal.map(f64::from))
        };
        let beside = mine.iter().any(|(_, n)| edges[*n as usize].l != l);
        let mut samples: Vec<Sample> = mine.iter().map(|(_, n)| { let e = &edges[*n as usize]; sample(e.l, e.v, e.a, &e.x) }).collect();
        let mut alone = false;
        if beside {
            let (t, _, x) = &d.held[l];
            let own: Vec<Sample> = (0..3).flat_map(|a| (0..4).map(move |k| (a, k))).filter_map(|(a, k)| {
                let mut v = c;
                v[(a + 1) % 3] += k & 1;
                v[(a + 2) % 3] += k >> 1;
                let Location::Leaf(n) = t.locate(v) else { return None };
                x.get(n, Axis::ALL[a], place(v)).map(|x| sample(l, v, a, &x))
            }).collect();
            if own.is_empty() { bare += 1; alone = true; if defect == Defect::NoVertex { continue; } } else if how == Place::Own { samples = own; }
        }
        let (m, u) = solve(&samples);
        let h = 0.5f64.powi(l as i32);
        let at = |p: P| { let q = [0, 1, 2].map(|k| f64::from(c[k]) + p[k]); if l == 0 { q } else { q.map(|x| x * h) } };
        index.insert((l, c), vertices.len() as u32);
        cells.push((l, c));
        seam.push(beside);
        lone.push(alone);
        vertices.push(at(u));
        mass.push(at(m));
    }
    let polygons: Vec<[u32; 4]> = edges.iter().filter_map(|e| {
        let mut q: Vec<u32> = vec![];
        for c in around(e.v, e.a, e.inside) { let i = *index.get(&cell(e.l, c))?; if q.last() != Some(&i) { q.push(i); } }
        if q.len() > 1 && q[0] == q[q.len() - 1] { q.pop(); }
        assert!(q.len() >= 3, "an edge of three cells or more");
        Some([q[0], q[1], q[2], *q.get(3).unwrap_or(&q[2])])
    }).collect();
    Made { mesh: repair::unrepaired(vertices.clone(), &polygons), fixed: repair::repaired(vertices, &mass, &polygons), cells, polygons, seam, lone, kinds, bare, step }
}

/// Edges run more often one way than the other.
fn unbalanced(m: &Mesh) -> usize {
    let mut e: BTreeMap<(u32, u32), i64> = BTreeMap::new();
    for t in &m.triangles { for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] { *e.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 }; } }
    e.values().filter(|x| **x != 0).count()
}
fn volume(m: &Mesh) -> f64 {
    m.triangles.iter().map(|t| { let [a, b, c] = t.map(|i| m.vertices[i as usize]); (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0 }).sum()
}
/// Points of a triangle, `n` steps along its sides.
fn points(t: [P; 3], n: u32) -> impl Iterator<Item = P> {
    (0..=n).flat_map(move |i| (0..=n - i).map(move |j| { let (u, v) = (f64::from(i) / f64::from(n), f64::from(j) / f64::from(n)); std::array::from_fn(|k| t[0][k] + u * (t[1][k] - t[0][k]) + v * (t[2][k] - t[0][k])) }))
}
/// How far each triangle of `m` lies off `to`.
fn off(m: &Mesh, to: &Nearest) -> Vec<f64> {
    m.triangles.par_iter().map(|t| points(t.map(|i| m.vertices[i as usize]), 3).map(|p| to.nearest(p).unwrap().distance).fold(0.0, f64::max)).collect()
}
/// Points all over the input's surface, no more than a quarter of a voxel apart but on slivers.
fn over(m: &Mesh) -> Vec<P> {
    let skip = (m.triangles.len() / 20000).max(1);
    m.triangles.iter().step_by(skip).flat_map(|t| {
        let t = t.map(|i| m.vertices[i as usize]);
        let long = (0..3).map(|i| (0..3).map(|k| (t[i][k] - t[(i + 1) % 3][k]).powi(2)).sum::<f64>().sqrt()).fold(0.0, f64::max);
        let n = (long * 4.0).ceil().max(1.0) as u32;
        points(t, if m.triangles.len() > 1000 { n.min(16) } else { n }).collect::<Vec<_>>()
    }).collect()
}
fn worst(p: &[P], to: &Nearest, keep: impl Fn(P) -> bool + Sync) -> f64 { p.par_iter().filter(|p| keep(**p)).map(|p| to.nearest(*p).unwrap().distance).reduce(|| 0.0, f64::max) }

struct Shape { name: &'static str, mesh: Mesh, sets: Vec<Hermite>, meta: Vec<GridMeta>, whole: Vec<Mesh>, off: Vec<f64>, back: Vec<f64>, nearest: Nearest, over: Vec<P>, closed: bool }

fn shape(name: &'static str, mesh: Mesh, whole_input: &Mesh, closed: bool) -> Shape {
    let start = std::time::Instant::now();
    let made: Vec<_> = (0..3).map(|l| colino::hermite::hermite(&mesh, &conv(&mesh, 0.5f64.powi(l))).unwrap()).collect();
    let (sets, meta): (Vec<_>, Vec<_>) = made.into_iter().map(|p| (p.set, p.meta)).unzip();
    let whole: Vec<Mesh> = sets.iter().zip(&meta).map(|(s, m)| dual_contour_with(s, m, &Options::new().with_repair(false)).unwrap()).collect();
    let nearest = Nearest::new(whole_input).unwrap();
    let over = over(whole_input);
    let off = whole.iter().map(|m| off(m, &nearest).into_iter().fold(0.0, f64::max)).collect();
    let back = whole.iter().map(|m| worst(&over, &Nearest::new(m).unwrap(), |_| true)).collect();
    eprintln!("{name}: {:.1} s", start.elapsed().as_secs_f64());
    Shape { name, mesh, sets, meta, whole, off, back, nearest, over, closed }
}

fn region(name: &str, p: P) -> bool {
    match name {
        "slab" => p[0] >= 0.0 && p[1].abs() < 8.0,
        "quarter" => p[0] < 8.0 && p[1] >= 0.0,
        // About three quarters of the octants, in no pattern.
        _ => { let mut x = p.iter().fold(7u64, |x, c| (x ^ (c / 4.0).floor() as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29)); x ^= x >> 32; x & 3 != 0 }
    }
}
/// The levels used, and which octants of each are refined.
fn way(name: &'static str, r: &'static str) -> (usize, Box<Region>) {
    match name {
        "h, h/2" => (2, Box::new(move |_, p| region(r, p))),
        "h beside h/4" => (3, Box::new(move |l, p| l == 1 || region(r, p))),
        // An octant of h/2 is refined where it and its 26 neighbours lie in the region.
        _ => (3, Box::new(move |l, p| if l == 0 { region(r, p) } else { (0..27).all(|k| region(r, [p[0] + 2.0 * f64::from(k % 3 - 1), p[1] + 2.0 * f64::from(k / 3 % 3 - 1), p[2] + 2.0 * f64::from(k / 9 - 1)])) })),
    }
}
const HOW: [Place; 2] = [Place::InUse, Place::Own];

fn row(s: &Shape, r: &'static str, w: &'static str) -> (String, [usize; 5], bool) {
    let (levels, refined) = way(w, r);
    let d = data(&s.sets[..levels], &*refined, true);
    let mut text = String::new();
    let mut fine_all = true;
    let mut kinds = [0; 5];
    for how in HOW {
        let m = contour(&d, how, Defect::None);
        kinds = m.kinds;
        let q = Surface::of(&m.mesh).unwrap();
        let odd = unbalanced(&m.mesh);
        // Each triangle's levels: the finest alone; or a coarser one among them.
        let mut kind = vec![];
        for p in &m.polygons { for _ in 0..if p[2] == p[3] { 1 } else { 2 } {
            let ls = p.map(|i| m.cells[i as usize].0);
            kind.push((*ls.iter().max().unwrap(), *ls.iter().min().unwrap(), p.iter().any(|i| m.seam[*i as usize]), p.iter().any(|i| m.lone[*i as usize])));
        }}
        let off = off(&m.mesh, &s.nearest);
        let most = |f: &dyn Fn(usize, usize, bool, bool) -> bool| off.iter().zip(&kind).filter(|(_, k)| f(k.0, k.1, k.2, k.3)).map(|(x, _)| *x).fold(0.0, f64::max);
        let last = levels - 1;
        let fine = most(&|a, b, _, _| a == last && b == last);
        let rest = most(&|a, b, _, _| !(a == last && b == last));
        let seam = most(&|_, _, s, _| s);
        let clear = most(&|a, b, _, n| !n && !(a == last && b == last));
        assert!(kind.iter().any(|k| k.0 == last && k.1 == last) && kind.iter().any(|k| k.0 == 0), "cells of the finest level and of the coarsest");
        assert_eq!(m.step, if w == "h beside h/4" { 2 } else { 1 }, "the step between cells side by side");
        assert_eq!(unbalanced(&m.fixed), 0, "the repair keeps the surface closed");
        let near = Nearest::new(&m.mesh).unwrap();
        let at = |p: P| (0..levels).rev().find(|l| d.covered(*l, p.map(|x| (x * f64::from(1 << l)).floor() as i32))).unwrap();
        // The finest side is what lies a voxel of h or more from anything coarser.
        let deep = |p: P| (0..27).all(|k| at([p[0] + f64::from(k % 3 - 1), p[1] + f64::from(k / 3 % 3 - 1), p[2] + f64::from(k / 9 - 1)]) == last);
        let back_fine = worst(&s.over, &near, deep);
        let back_rest = worst(&s.over, &near, |p| !deep(p));
        let ok = (q.open_edges == 0 && odd == 0, fine <= s.off[last] + 1e-6 && rest <= s.off[0] + 1e-6, back_fine <= s.back[last] + 1e-6 && back_rest <= s.back[0] + 1e-6);
        if s.closed { fine_all &= ok.0; }
        let tri = m.kinds;
        text += &format!("{}\t{r}\t{w}\t{how:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{fine:.4}\t{rest:.4}\t{seam:.4}\t{clear:.4}\t{:.4}\t{:.4}\t{back_fine:.4}\t{back_rest:.4}\t{:.4}\t{:.4}\t{:.2}\t{}\t{}\t{}\n",
            s.name, m.mesh.triangles.len(), tri[1..].iter().sum::<usize>(), m.bare, q.open_edges, odd, q.crowded_edges, q.fanless_vertices,
            repair::defects(&m.mesh), repair::defects(&m.fixed), s.off[last], s.off[0], s.back[last], s.back[0], volume(&m.mesh),
            if ok.0 { "closed" } else { "NOT CLOSED" }, if ok.1 { "near" } else { "FARTHER" }, if ok.2 { "near" } else { "FARTHER" });
    }
    (text, kinds, fine_all)
}

pub fn run() {
    let slit = |g: f64| meshes::boxes(&[([-9.7; 3], [0.3, 9.7, 9.7]), ([0.3 + g, -9.7, -9.7], [9.7; 3])]);
    let torus = meshes::torus(20.0, 7.0, 256);
    let list: Vec<(&'static str, Mesh, bool)> = vec![
        ("torus", torus.clone(), true), ("slit 0.6h", slit(0.6), true), ("slit 0.7h", slit(0.7), true), ("slit 1.7h", slit(1.7), true),
        ("turned box", meshes::turned(&meshes::boxes(&[([-12.3, -7.1, -9.4], [11.8, 8.6, 10.2])])), true),
        ("box on lattice planes", meshes::boxes(&[([-8.0; 3], [8.0; 3])]), true),
        ("sliver rod", meshes::rod(10.0, 30.0, 1024), true),
        ("holed torus", meshes::holed(&torus, [26.0, -0.6, -0.6], [28.0, 0.6, 0.6]), false),
    ];
    let shapes: Vec<Shape> = list.into_par_iter().map(|(n, m, c)| { let whole = if c { m.clone() } else { torus.clone() }; shape(n, m, &whole, c) }).collect();
    let start = std::time::Instant::now();
    println!("# whole grids, as pentola makes them, unrepaired: off, how far the mesh lies off the input; back, the input off the mesh");
    println!("shape\ttriangles in\tlevel\ttriangles\topen\tcrowded\tfanless\tbad vertices\tbad once repaired\toff\tback\tvolume\tone level here, bit by bit, unrepaired and repaired");
    for s in &shapes { for l in 0..3 {
        let none: Box<Region> = Box::new(|_, _| false);
        let here = contour(&data(&s.sets[l..=l], &*none, true), Place::InUse, Defect::None);
        let h = 0.5f64.powi(l as i32);
        let fixed = dual_contour_with(&s.sets[l], &s.meta[l], &Options::new()).unwrap();
        let same = |a: &Mesh, b: &Mesh| a.triangles == b.triangles && a.vertices.len() == b.vertices.len() && a.vertices.iter().zip(&b.vertices).all(|(p, q)| (0..3).all(|k| (p[k] * h).to_bits() == q[k].to_bits()));
        let q = Surface::of(&s.whole[l]).unwrap();
        println!("{}\t{}\th/{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.4}\t{:.4}\t{:.2}\t{} {}", s.name, s.mesh.triangles.len(), 1 << l, s.whole[l].triangles.len(), q.open_edges, q.crowded_edges, q.fanless_vertices, repair::defects(&s.whole[l]), repair::defects(&fixed), s.off[l], s.back[l], volume(&s.whole[l]), same(&here.mesh, &s.whole[l]), same(&here.fixed, &fixed));
    }}
    println!("# across levels");
    println!("shape\tregion\tlevels\tplaced by\ttriangles\tedges beside coarser cells\tcoarse cells with no crossing of their own\topen\tunbalanced\tcrowded\tfanless\tbad vertices\tbad once repaired\toff, finest\toff, rest\toff, seam\toff, rest but by coarse cells with no crossing of their own\tall finest\tall coarse\tback, finest\tback, rest\tall finest\tall coarse\tvolume\tclosed\toff the input\tinput off it");
    let mut cases = vec![];
    for s in &shapes { for r in ["slab", "quarter", "scattered"] { for w in ["h, h/2", "h beside h/4", "h, h/2, h/4"] { cases.push((s, r, w)); } } }
    let rows: Vec<_> = cases.par_iter().map(|(s, r, w)| row(s, r, w)).collect();
    eprintln!("rows {:.1} s", start.elapsed().as_secs_f64());
    for r in &rows { print!("{}", r.0); }
    let sum = rows.iter().fold([0; 5], |a, r| std::array::from_fn(|k| a[k] + r.1[k]));
    println!("# crossed edges in use, all cases: within one level {}, in a coarse cell's face {}, by one quarter of a coarse cell {}, by two {}, by three {}", sum[0], sum[1], sum[2], sum[3], sum[4]);
    assert!(sum.iter().all(|x| *x > 0), "the surface crosses the region's faces and its edges, inward and outward");
    println!("every closed input's surface closed\t{}", if rows.iter().all(|r| r.2) { "yes" } else { "NO" });
    println!("# defects put in: open edges, unbalanced edges");
    let known = |s: &Shape, r: &'static str, w, upper, defect| { let (n, f) = way(w, r); let m = contour(&data(&s.sets[..n], &*f, upper), Place::InUse, defect).mesh; (Surface::of(&m).unwrap().open_edges, unbalanced(&m)) };
    for s in shapes.iter().filter(|s| ["torus", "slit 0.7h"].contains(&s.name)) { for r in ["slab", "scattered"] {
        println!("{}, {r}\tthe upper leaves left out {:?}\ta coarse edge kept beside finer {:?}\ta coarse cell with no crossing of its own left without a vertex {:?}", s.name,
            known(s, r, "h, h/2", false, Defect::None), known(s, r, "h, h/2", true, Defect::CoarseKept), known(s, r, "h, h/2", true, Defect::NoVertex));
    }}
}
