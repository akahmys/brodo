//! Spike for B-028 (ROADMAP.md §3, issue 27): does contracting the winding number's
//! far-field term once per node pay, and how many voxels' bytes does it change?
//!
//! `colino_original` is colino's source at 6605e68; `colino_contracted` is the same with
//! `contracted.patch` applied, both made by `run.sh` under `target/`. The patch contracts
//! each node's first and second moments, once, into a trace, a quadratic form, a vector and
//! a cubic form, taken along the unit direction to the node, so that `Expansion::at` sums
//! a few products where it summed 27 terms of a rebuilt tensor. Nothing else differs but
//! the tests the patch adds.
//!
//! Modes:
//! - `check`: both crates' winding numbers at the points of a lattice over each case,
//!   their greatest difference, and the points whose side of 1/2 differs;
//! - `bytes`: each case converted by both, every leaf, tile and voxel compared by bits;
//! - `tie`: where a sign flips, about the point where the open hemisphere's number crosses
//!   1/2 on its axis;
//! - `range`: both numbers inside and outside a sphere of radius 10^p, p from −110 to 110;
//! - `same`: the contracted crate's conversions on one thread and on all, by bits;
//! - `time ROUNDS`: each timed case converted A, B, B, A per round, in one process.

use std::collections::BTreeMap;
use std::time::Instant;

use rayon::prelude::*;

type Point = [f64; 3];

/// A mesh as vertices and triangles, made into either crate's `Mesh`.
#[derive(Clone)]
struct Soup {
    vertices: Vec<Point>,
    triangles: Vec<[u32; 3]>,
}

impl Soup {
    fn a(&self) -> colino_original::mesh::Mesh {
        colino_original::mesh::Mesh::new(self.vertices.clone(), self.triangles.clone())
            .with_unit(Some("millimeter".into()))
    }
    fn b(&self) -> colino_contracted::mesh::Mesh {
        colino_contracted::mesh::Mesh::new(self.vertices.clone(), self.triangles.clone())
            .with_unit(Some("millimeter".into()))
    }
}

/// colino's benchmark sphere: the octahedron split `levels` times onto radius `r`, moved
/// by 0.3 off the lattice.
fn sphere(levels: u32, r: f64) -> Soup {
    let mut vertices: Vec<Point> = vec![
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let mut triangles: Vec<[u32; 3]> = vec![
        [0, 2, 4],
        [2, 1, 4],
        [1, 3, 4],
        [3, 0, 4],
        [2, 0, 5],
        [1, 2, 5],
        [3, 1, 5],
        [0, 3, 5],
    ];
    for _ in 0..levels {
        let mut midpoints = BTreeMap::new();
        let mut next = Vec::with_capacity(triangles.len() * 4);
        for [a, b, c] in triangles.clone() {
            let mut mid = |u: u32, v: u32| {
                *midpoints.entry((u.min(v), u.max(v))).or_insert_with(|| {
                    let (p, q) = (vertices[u as usize], vertices[v as usize]);
                    let s = [0, 1, 2].map(|k| (p[k] + q[k]) / 2.0);
                    let n = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
                    vertices.push(s.map(|x| x / n));
                    (vertices.len() - 1) as u32
                })
            };
            let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
            next.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
        triangles = next;
    }
    for v in &mut vertices {
        *v = v.map(|x| x * r + 0.3);
    }
    Soup { vertices, triangles }
}

/// `m` without the triangles whose centre lies above `z`.
fn capless(m: &Soup, z: f64) -> Soup {
    let mut holed = m.clone();
    let centre_z = |t: &[u32; 3]| t.iter().map(|i| m.vertices[*i as usize][2]).sum::<f64>() / 3.0;
    holed.triangles.retain(|t| centre_z(t) <= z);
    holed
}

/// A box `size` on a side, facing out, turned about x and z, off the lattice (colino's
/// benchmark slab); `flip` turns the face at the high end of the box's own z in.
fn slab(size: Point, flip: bool) -> Soup {
    let (a, b) = (0.5_f64, 0.3_f64);
    let turn = |corner: Point| {
        let [x, y, z] = [0, 1, 2].map(|k| (corner[k] - 0.5) * size[k]);
        let (y, z) = (y * a.cos() - z * a.sin(), y * a.sin() + z * a.cos());
        let (x, y) = (x * b.cos() - y * b.sin(), x * b.sin() + y * b.cos());
        [x + 0.3, y + 0.1, z - 0.2]
    };
    let vertices = (0..8).map(|i| turn([0, 1, 2].map(|k| f64::from(i >> k & 1)))).collect();
    let mut triangles = vec![
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ];
    if flip {
        for t in &mut triangles[2..4] {
            t.swap(1, 2);
        }
    }
    Soup { vertices, triangles }
}

/// A cylinder of radius `r` and height `h` about z, `n` segments, its side one band of
/// slivers; capped by fans of slivers from the axis when `caps`.
fn cylinder(r: f64, h: f64, n: u32, caps: bool) -> Soup {
    let mut vertices = Vec::new();
    for i in 0..n {
        let t = 2.0 * std::f64::consts::PI * f64::from(i) / f64::from(n);
        let (x, y) = (r * t.cos() + 0.3, r * t.sin() + 0.1);
        vertices.push([x, y, -h / 2.0 - 0.2]);
        vertices.push([x, y, h / 2.0 - 0.2]);
    }
    let mut triangles = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        let (a0, a1, b0, b1) = (2 * i, 2 * i + 1, 2 * j, 2 * j + 1);
        triangles.push([a0, b0, b1]);
        triangles.push([a0, b1, a1]);
    }
    if caps {
        let (lo, hi) = (2 * n, 2 * n + 1);
        vertices.push([0.3, 0.1, -h / 2.0 - 0.2]);
        vertices.push([0.3, 0.1, h / 2.0 - 0.2]);
        for i in 0..n {
            let j = (i + 1) % n;
            triangles.push([lo, 2 * j, 2 * i]);
            triangles.push([hi, 2 * i + 1, 2 * j + 1]);
        }
    }
    Soup { vertices, triangles }
}

/// The cases: name, mesh, whether it is closed and facing out, whether it is timed.
fn cases() -> Vec<(&'static str, Soup, bool, bool)> {
    let s50 = sphere(5, 50.0);
    vec![
        ("sphere_r50", s50.clone(), true, true),
        ("sphere_r100_131k", sphere(7, 100.0), true, true),
        ("slab_320", slab([320.0, 320.0, 6.0], false), true, true),
        ("cylinder_slivers", cylinder(40.0, 80.0, 4096, true), true, true),
        ("holed_r50", capless(&s50, 49.0), false, true),
        ("hemisphere_r50", capless(&s50, 0.3), false, false),
        ("tube_slivers", cylinder(40.0, 80.0, 4096, false), false, false),
        ("box_face_in", slab([60.0, 60.0, 60.0], true), false, false),
    ]
}

fn bounds(s: &Soup) -> (Point, Point) {
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for v in &s.vertices {
        for k in 0..3 {
            lo[k] = lo[k].min(v[k]);
            hi[k] = hi[k].max(v[k]);
        }
    }
    (lo, hi)
}

fn check() {
    use colino_original::winding::{Accuracy as Aa, Winding as Wa};
    use colino_contracted::winding::{Accuracy as Ab, Winding as Wb};
    println!(
        "case\tpoints\tmax_abs_diff\tmax_rel_diff\tside_differs\tnear_half_1e-9\tmin_dist_half"
    );
    for (name, soup, _, _) in cases() {
        let (wa, wb) = (Wa::new(&soup.a()).unwrap(), Wb::new(&soup.b()).unwrap());
        let (lo, hi) = bounds(&soup);
        let step = 1.0;
        let n = [0, 1, 2].map(|k| ((hi[k] - lo[k]) / step).ceil() as i64 + 10);
        let points: Vec<Point> = (0..n[0] * n[1] * n[2])
            .map(|i| {
                let c = [i % n[0], i / n[0] % n[1], i / n[0] / n[1]];
                [0, 1, 2].map(|k| lo[k] - 5.0 * step + (c[k] as f64 + 0.5) * step)
            })
            .collect();
        let r: Vec<(f64, f64, bool, f64)> = points
            .par_iter()
            .map(|p| {
                let a = wa.number(*p, Aa::Approximate { beta: 2.0 });
                let b = wb.number(*p, Ab::Approximate { beta: 2.0 });
                let d = (a - b).abs();
                (d, d / a.abs().max(1e-300), (a >= 0.5) != (b >= 0.5), (a - 0.5).abs())
            })
            .collect();
        let max_abs = r.iter().map(|x| x.0).fold(0.0, f64::max);
        let max_rel = r.iter().map(|x| x.1).fold(0.0, f64::max);
        let flips = r.iter().filter(|x| x.2).count();
        let near = r.iter().filter(|x| x.3 < 1e-9).count();
        let min_half = r.iter().map(|x| x.3).fold(f64::MAX, f64::min);
        // A contraction that changed the expansion, not only its rounding, stops the run.
        assert!(max_abs < 1e-9, "{name}: the contraction differs by {max_abs}");
        println!(
            "{name}\t{}\t{max_abs:.3e}\t{max_rel:.3e}\t{flips}\t{near}\t{min_half:.3e}",
            points.len()
        );
    }
}

/// A conversion's leaves by origin and tiles by place, with their values' bits.
struct Flat {
    leaves: BTreeMap<[i32; 3], Vec<u32>>,
    tiles: BTreeMap<(String, [i32; 3]), u32>,
    background: u32,
}

fn flat(t: &brodo::topology::Topology, f: &brodo::field::Field<f32>) -> Flat {
    let mut leaves = BTreeMap::new();
    for n in t.leaf_numbers() {
        let o = t.leaf_origin(n).unwrap();
        leaves.insert(o, f.leaf(t, n).unwrap().iter().map(|v| v.to_bits()).collect());
    }
    let mut tiles = BTreeMap::new();
    for n in t.tile_numbers() {
        let (level, c) = t.tile(n).unwrap();
        tiles.insert((format!("{level:?}"), c), f.tile(t, n).unwrap().to_bits());
    }
    Flat { leaves, tiles, background: f.background().to_bits() }
}

fn bytes() {
    println!(
        "case\tclosed\tleaves\tleaves_only_one\tvoxels_differ\tsigns_differ\ttiles\ttiles_differ\tbackground_same"
    );
    for (name, soup, closed, _) in cases() {
        let a = colino_original::convert::convert(&soup.a(), &colino_original::convert::Options::new(1.0)).unwrap();
        let b = colino_contracted::convert::convert(
            &soup.b(),
            &colino_contracted::convert::Options::new(1.0),
        )
        .unwrap();
        let (fa, fb) = (flat(&a.topology, &a.field), flat(&b.topology, &b.field));
        let only = fa.leaves.keys().filter(|k| !fb.leaves.contains_key(*k)).count()
            + fb.leaves.keys().filter(|k| !fa.leaves.contains_key(*k)).count();
        let (mut differ, mut signs) = (0, 0);
        for (k, va) in &fa.leaves {
            if let Some(vb) = fb.leaves.get(k) {
                for (x, y) in va.iter().zip(vb) {
                    differ += usize::from(x != y);
                    signs += usize::from((x >> 31) != (y >> 31));
                }
            }
        }
        let tiles_differ = fa.tiles.len().abs_diff(fb.tiles.len())
            + fa.tiles.iter().filter(|(k, v)| fb.tiles.get(*k) != Some(*v)).count();
        println!(
            "{name}\t{closed}\t{}\t{only}\t{differ}\t{signs}\t{}\t{tiles_differ}\t{}",
            fa.leaves.len(),
            fa.tiles.len(),
            fa.background == fb.background
        );
    }
}

fn time(rounds: usize) {
    println!("case\tvariant\tround\tseconds\tleaves");
    for (name, soup, _, timed) in cases() {
        if !timed {
            continue;
        }
        let (ma, mb) = (soup.a(), soup.b());
        let run_a = || {
            let t = Instant::now();
            let c = colino_original::convert::convert(&ma, &colino_original::convert::Options::new(1.0)).unwrap();
            (t.elapsed().as_secs_f64(), c.topology.leaf_count())
        };
        let run_b = || {
            let t = Instant::now();
            let c = colino_contracted::convert::convert(
                &mb,
                &colino_contracted::convert::Options::new(1.0),
            )
            .unwrap();
            (t.elapsed().as_secs_f64(), c.topology.leaf_count())
        };
        // One of each first, untimed, so that both start warm.
        run_a();
        run_b();
        for round in 0..rounds {
            for v in ["A", "B", "B", "A"] {
                let (s, n) = if v == "A" { run_a() } else { run_b() };
                println!("{name}\t{v}\t{round}\t{s:.6}\t{n}");
            }
        }
    }
}

/// The open hemisphere's centre, where its winding number is 1/2 but for rounding, and
/// points along the axes near it: which side of 1/2 each sum falls on.
fn tie() {
    use colino_original::winding::{Accuracy as Aa, Winding as Wa};
    use colino_contracted::winding::{Accuracy as Ab, Winding as Wb};
    let soup = capless(&sphere(5, 50.0), 0.3);
    let (wa, wb) = (Wa::new(&soup.a()).unwrap(), Wb::new(&soup.b()).unwrap());
    println!("point\ta_minus_half\tb_minus_half\tside_differs");
    let (mut n, mut flips) = (0, 0);
    for i in -20..=20 {
        for k in 0..3 {
            let mut p = [0.3; 3];
            p[k] += f64::from(i) * 1e-3;
            let a = wa.number(p, Aa::Approximate { beta: 2.0 }) - 0.5;
            let b = wb.number(p, Ab::Approximate { beta: 2.0 }) - 0.5;
            n += 1;
            flips += usize::from((a >= 0.0) != (b >= 0.0));
            if i == 0 || (a >= 0.0) != (b >= 0.0) {
                println!("{p:?}\t{a:.3e}\t{b:.3e}\t{}", (a >= 0.0) != (b >= 0.0));
            }
        }
    }
    println!("points {n}, sides differing {flips}");
    // Where colino's number crosses 1/2 along z through the centre, found by bisection, and
    // the 4001 `f64` either side of it, one step of the last place apart.
    let f = |z: f64| wa.number([0.3, 0.3, z], Aa::Approximate { beta: 2.0 }) - 0.5;
    let (mut lo, mut hi) = (0.3, 40.0);
    assert!(f(lo) > 0.0 && f(hi) < 0.0, "{} {}", f(lo), f(hi));
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        if f(mid) >= 0.0 { lo = mid } else { hi = mid }
    }
    let (mut flips, mut first, mut last) = (0, None, None);
    for i in -2000_i64..=2000 {
        let z = f64::from_bits((lo.to_bits() as i64 + i) as u64);
        let a = wa.number([0.3, 0.3, z], Aa::Approximate { beta: 2.0 });
        let b = wb.number([0.3, 0.3, z], Ab::Approximate { beta: 2.0 });
        if (a >= 0.5) != (b >= 0.5) {
            flips += 1;
            first.get_or_insert(i);
            last = Some(i);
        }
    }
    println!("crossing at z = {lo:.17}, ulp {:.3e}: of 4001 neighbours {flips} differ, from {first:?} to {last:?} ulps", f64::from_bits(lo.to_bits() + 1) - lo);
}

/// Each case converted by the contracted crate on one thread and on every thread given,
/// compared by bits: whether the new way gives the same bytes whatever the thread count.
fn same() {
    println!("case\tleaves_only_one\tvoxels_differ\ttiles_differ");
    let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
    for (name, soup, _, _) in cases() {
        let m = soup.b();
        let o = colino_contracted::convert::Options::new(1.0);
        let a = one.install(|| colino_contracted::convert::convert(&m, &o).unwrap());
        let b = colino_contracted::convert::convert(&m, &o).unwrap();
        let (fa, fb) = (flat(&a.topology, &a.field), flat(&b.topology, &b.field));
        let only = fa.leaves.keys().filter(|k| !fb.leaves.contains_key(*k)).count()
            + fb.leaves.keys().filter(|k| !fa.leaves.contains_key(*k)).count();
        let differ: usize = fa
            .leaves
            .iter()
            .filter_map(|(k, v)| fb.leaves.get(k).map(|w| v.iter().zip(w).filter(|(x, y)| x != y).count()))
            .sum();
        let tiles = fa.tiles.len().abs_diff(fb.tiles.len())
            + fa.tiles.iter().filter(|(k, v)| fb.tiles.get(*k) != Some(*v)).count();
        println!("{name}\t{only}\t{differ}\t{tiles}");
    }
}

/// The range of sizes over which the approximation holds (winding.rs's module documentation,
/// measured on a sphere at the powers of ten in steps of five): the number at the centre of a
/// sphere of radius 10^p, and at three radii from it, by both crates.
fn range() {
    use colino_original::winding::{Accuracy as Aa, Winding as Wa};
    use colino_contracted::winding::{Accuracy as Ab, Winding as Wb};
    println!("power\ta_in\ta_out\tb_in\tb_out");
    for p in (-110..=110).step_by(5) {
        let r = 10f64.powi(p);
        let mut soup = sphere(3, 1.0);
        for v in &mut soup.vertices {
            *v = v.map(|x| (x - 0.3) * r);
        }
        let (wa, wb) = (Wa::new(&soup.a()).unwrap(), Wb::new(&soup.b()).unwrap());
        let (i, o) = ([0.1 * r, 0.0, 0.0], [3.0 * r, 0.5 * r, 0.0]);
        let (a, b) = (Aa::Approximate { beta: 2.0 }, Ab::Approximate { beta: 2.0 });
        println!("{p}\t{}\t{}\t{}\t{}", wa.number(i, a), wa.number(o, a), wb.number(i, b), wb.number(o, b));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("check") => check(),
        Some("bytes") => bytes(),
        Some("same") => same(),
        Some("range") => range(),
        Some("tie") => tie(),
        Some("time") => time(args.get(2).and_then(|r| r.parse().ok()).unwrap_or(5)),
        _ => eprintln!("usage: farfield-spike check | bytes | time ROUNDS"),
    }
}
