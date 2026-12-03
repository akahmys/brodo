//! Spike for B-030 (ROADMAP.md §3, issue 29): does colino's tree of boxes split by the
//! surface area heuristic query faster on meshes of thin triangles, and which bytes near an
//! open mesh's surface does it change?
//!
//! `colino_original` is colino's source at a936908; `colino_sah` is the same with
//! `sah.patch` applied, both made by `run.sh` under `target/`. The patch changes only where
//! `Bvh::new` cuts a node: by binned surface area heuristic, the median where it finds no cut.
//! Leaves hold at most four triangles either way, and every walk is unchanged.
//!
//! Modes:
//! - `stats`: each case's triangles, extent, voxel size and triangles' aspect ratios;
//! - `check`: both crates' winding numbers, β = 2, at the voxel centres of the band each
//!   conversion keeps, their greatest difference and the points whose side of 1/2 differs;
//! - `bytes`: each case converted by both, by winding number and by parity, every leaf,
//!   tile and voxel compared by bits, and the Hermite data of the winding conversion
//!   compared as the cache file's bytes;
//! - `same`: the patched crate's conversions on one thread and on all, by bits;
//! - `time ROUNDS`: per case, A, B, B, A each round of: building the tree and expansions,
//!   2²⁰ nearest-triangle queries, a conversion by winding number, one by parity, and
//!   Hermite data, in one process.

use std::collections::BTreeMap;
use std::path::Path;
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
    fn b(&self) -> colino_sah::mesh::Mesh {
        colino_sah::mesh::Mesh::new(self.vertices.clone(), self.triangles.clone())
            .with_unit(Some("millimeter".into()))
    }
}

/// A Thingi10K mesh read by colino's STL reader, welded.
fn thingi(id: &str) -> Soup {
    let path = format!("out/spike/sah/meshes/{id}.stl");
    let m = colino::stl::read(Path::new(&path), colino::mesh::Limits::default())
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .welded()
        .unwrap();
    Soup { vertices: m.vertices, triangles: m.triangles }
}

/// A cylinder of radius `r` and height `h` about z, `n` segments, its side one band of
/// slivers; capped by fans of slivers from the axis when `caps` (spikes/farfield/).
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

/// colino's benchmark sphere: the octahedron split `levels` times onto radius `r`, moved
/// by 0.3 off the lattice; well-shaped triangles, the control.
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

/// Voxels along a case's longest side.
const ACROSS: f64 = 192.0;

/// The cases: name, mesh, whether it is closed (Thingi10K's `Closed`, or by construction).
fn cases() -> Vec<(&'static str, Soup, bool)> {
    vec![
        ("gears_70564", thingi("70564"), true),
        ("whistle_123787", thingi("123787"), true),
        ("bust_1716274", thingi("1716274"), true),
        ("shell_41909", thingi("41909"), false),
        ("cover_41940", thingi("41940"), false),
        ("cylinder_slivers", cylinder(40.0, 80.0, 4096, true), true),
        ("tube_slivers", cylinder(40.0, 80.0, 4096, false), false),
        ("sphere_r100_131k", sphere(7, 100.0), true),
    ]
}

fn bounds(s: &Soup) -> (Point, Point) {
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for t in &s.triangles {
        for i in t {
            let v = s.vertices[*i as usize];
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
    }
    (lo, hi)
}

/// The voxel size putting `ACROSS` voxels along the case's longest side.
fn voxel(s: &Soup) -> f64 {
    let (lo, hi) = bounds(s);
    (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max) / ACROSS
}

/// A triangle's aspect ratio as Thingi10K's metadata takes it: its longest edge over its
/// shortest altitude, infinite for one with no area.
fn aspect(s: &Soup, t: [u32; 3]) -> f64 {
    let [a, b, c] = t.map(|i| s.vertices[i as usize]);
    let d = |p: Point, q: Point| {
        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
    };
    let e = [d(a, b), d(b, c), d(c, a)];
    let (u, v) = ([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k]));
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let twice_area = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let longest = e.iter().copied().fold(0.0, f64::max);
    if twice_area == 0.0 { f64::INFINITY } else { longest * longest / twice_area }
}

fn stats() {
    println!(
        "case\tclosed\ttriangles\tvertices\textent\tvoxel\tdegenerate\taspect_median\taspect_p90\taspect_max_finite"
    );
    for (name, s, closed) in cases() {
        let (lo, hi) = bounds(&s);
        let mut r: Vec<f64> = s.triangles.iter().map(|t| aspect(&s, *t)).collect();
        let degenerate = r.iter().filter(|x| x.is_infinite()).count();
        r.retain(|x| x.is_finite());
        r.sort_by(f64::total_cmp);
        let q = |f: f64| r[((r.len() - 1) as f64 * f) as usize];
        println!(
            "{name}\t{closed}\t{}\t{}\t{:.3}x{:.3}x{:.3}\t{:.5}\t{degenerate}\t{:.2}\t{:.1}\t{:.3e}",
            s.triangles.len(),
            s.vertices.len(),
            hi[0] - lo[0],
            hi[1] - lo[1],
            hi[2] - lo[2],
            voxel(&s),
            q(0.5),
            q(0.9),
            r.last().unwrap()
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

/// Leaves in one only, voxels differing, of them signs differing, tiles differing.
fn compare(fa: &Flat, fb: &Flat) -> (usize, usize, usize, usize) {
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
    let tiles = fa.tiles.len().abs_diff(fb.tiles.len())
        + fa.tiles.iter().filter(|(k, v)| fb.tiles.get(*k) != Some(*v)).count();
    (only, differ, signs, tiles + usize::from(fa.background != fb.background))
}

fn options_a(s: &Soup, parity: bool) -> colino_original::convert::Options {
    let o = colino_original::convert::Options::new(voxel(s));
    if parity { o.with_sign(colino_original::convert::Sign::Parity) } else { o }
}

fn options_b(s: &Soup, parity: bool) -> colino_sah::convert::Options {
    let o = colino_sah::convert::Options::new(voxel(s));
    if parity { o.with_sign(colino_sah::convert::Sign::Parity) } else { o }
}

/// The Hermite data's cache file bytes.
fn hermite_bytes(set: &brodo::hermite::Hermite, meta: &brodo::meta::GridMeta) -> Vec<u8> {
    brodo::cache::to_bytes(&set.entries("hermite", meta).unwrap()).unwrap()
}

fn bytes() {
    println!(
        "case\tclosed\tsign\tleaves\tleaves_only_one\tvoxels_differ\tsigns_differ\ttiles_differ\thermite_bytes\thermite_bytes_differ\tunhit_a\tunhit_b"
    );
    for (name, s, closed) in cases() {
        let (ma, mb) = (s.a(), s.b());
        for parity in [false, true] {
            let a = colino_original::convert::convert(&ma, &options_a(&s, parity)).unwrap();
            let b = colino_sah::convert::convert(&mb, &options_b(&s, parity)).unwrap();
            let (fa, fb) = (flat(&a.topology, &a.field), flat(&b.topology, &b.field));
            let (only, differ, signs, tiles) = compare(&fa, &fb);
            // Hermite data, or both refusals' messages where either refuses.
            let (hn, hd, ua, ub) = if parity {
                ("-".to_string(), "-".to_string(), "-".to_string(), "-".to_string())
            } else {
                match (
                    colino_original::hermite::hermite(&ma, &a),
                    colino_sah::hermite::hermite(&mb, &b),
                ) {
                    (Ok(ha), Ok(hb)) => {
                        let (x, y) =
                            (hermite_bytes(&ha.set, &ha.meta), hermite_bytes(&hb.set, &hb.meta));
                        let d = x.iter().zip(&y).filter(|(p, q)| p != q).count()
                            + x.len().abs_diff(y.len());
                        (
                            x.len().to_string(),
                            d.to_string(),
                            ha.unhit.to_string(),
                            hb.unhit.to_string(),
                        )
                    }
                    (ra, rb) => (
                        "refused".into(),
                        "-".into(),
                        ra.err().map_or("ok".into(), |e| format!("{e:?}")),
                        rb.err().map_or("ok".into(), |e| format!("{e:?}")),
                    ),
                }
            };
            println!(
                "{name}\t{closed}\t{}\t{}\t{only}\t{differ}\t{signs}\t{tiles}\t{hn}\t{hd}\t{ua}\t{ub}",
                if parity { "parity" } else { "winding" },
                fa.leaves.len()
            );
        }
    }
}

/// Both winding numbers at the centres of the voxels of every leaf the original conversion
/// keeps: the greatest difference, how many lie on different sides of 1/2, and the least
/// |w − 1/2| among those points.
fn check() {
    use colino_original::winding::{Accuracy as Aa, Winding as Wa};
    use colino_sah::winding::{Accuracy as Ab, Winding as Wb};
    println!("case\tclosed\tpoints\tmax_abs_diff\tside_differs\tnear_half_1e-3\tmin_dist_half");
    for (name, s, closed) in cases() {
        let (ma, mb) = (s.a(), s.b());
        let (wa, wb) = (Wa::new(&ma).unwrap(), Wb::new(&mb).unwrap());
        let c = colino_original::convert::convert(&ma, &options_a(&s, false)).unwrap();
        let h = voxel(&s);
        let points: Vec<Point> = c
            .topology
            .leaf_numbers()
            .flat_map(|n| c.topology.leaf_voxels(n).unwrap().collect::<Vec<_>>())
            .map(|v| v.map(|x| f64::from(x) * h))
            .collect();
        let r: Vec<(f64, bool, f64)> = points
            .par_iter()
            .map(|p| {
                let a = wa.number(*p, Aa::Approximate { beta: 2.0 });
                let b = wb.number(*p, Ab::Approximate { beta: 2.0 });
                ((a - b).abs(), (a >= 0.5) != (b >= 0.5), (a - 0.5).abs())
            })
            .collect();
        let max = r.iter().map(|x| x.0).fold(0.0, f64::max);
        let flips = r.iter().filter(|x| x.1).count();
        let near = r.iter().filter(|x| x.2 < 1e-3).count();
        let min_half = r.iter().map(|x| x.2).fold(f64::MAX, f64::min);
        println!("{name}\t{closed}\t{}\t{max:.3e}\t{flips}\t{near}\t{min_half:.3e}", points.len());
    }
}

fn same() {
    println!("case\tsign\tleaves_only_one\tvoxels_differ\ttiles_differ");
    let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
    for (name, s, _) in cases() {
        let m = s.b();
        for parity in [false, true] {
            let o = options_b(&s, parity);
            let a = one.install(|| colino_sah::convert::convert(&m, &o).unwrap());
            let b = colino_sah::convert::convert(&m, &o).unwrap();
            let (only, differ, _, tiles) =
                compare(&flat(&a.topology, &a.field), &flat(&b.topology, &b.field));
            println!(
                "{name}\t{}\t{only}\t{differ}\t{tiles}",
                if parity { "parity" } else { "winding" }
            );
        }
    }
}

/// 2²⁰ points about the mesh: triangles' centroids in turn, each moved by up to two voxels
/// along a fixed sequence, so that the queries are those a conversion's band makes.
fn probes(s: &Soup) -> Vec<Point> {
    let h = voxel(s);
    let mut g = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = || {
        g = g.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (g >> 11) as f64 / (1u64 << 53) as f64 * 4.0 - 2.0
    };
    (0..1usize << 20)
        .map(|i| {
            let t = s.triangles[i % s.triangles.len()];
            let c =
                [0, 1, 2].map(|k| t.iter().map(|v| s.vertices[*v as usize][k]).sum::<f64>() / 3.0);
            c.map(|x| x + next() * h)
        })
        .collect()
}

fn time(rounds: usize) {
    println!("case\twork\tvariant\tround\tseconds\tcheck");
    for (name, s, _) in cases() {
        let (ma, mb) = (s.a(), s.b());
        let points = probes(&s);
        let (ta, tb) =
            (colino_original::bvh::Bvh::new(&ma).unwrap(), colino_sah::bvh::Bvh::new(&mb).unwrap());
        let (ca, cb) = (
            colino_original::convert::convert(&ma, &options_a(&s, false)).unwrap(),
            colino_sah::convert::convert(&mb, &options_b(&s, false)).unwrap(),
        );
        let refused = colino_original::hermite::hermite(&ma, &ca).is_err();
        let mut works: Vec<(&str, Box<dyn Fn() -> u64>, Box<dyn Fn() -> u64>)> = Vec::new();
        works.push((
            "build",
            Box::new(|| colino_original::winding::Winding::new(&ma).map(|_| 1).unwrap()),
            Box::new(|| colino_sah::winding::Winding::new(&mb).map(|_| 1).unwrap()),
        ));
        // The nearest triangle's number does not depend on the tree: the two must agree.
        let sum_a: u64 = points.par_iter().map(|p| u64::from(ta.nearest(*p).unwrap().1)).sum();
        let sum_b: u64 = points.par_iter().map(|p| u64::from(tb.nearest(*p).unwrap().1)).sum();
        assert_eq!(sum_a, sum_b, "{name}: the nearest triangles differ");
        works.push((
            "nearest",
            Box::new(|| points.par_iter().map(|p| u64::from(ta.nearest(*p).unwrap().1)).sum()),
            Box::new(|| points.par_iter().map(|p| u64::from(tb.nearest(*p).unwrap().1)).sum()),
        ));
        for parity in [false, true] {
            let (oa, ob) = (options_a(&s, parity), options_b(&s, parity));
            let (ma, mb) = (&ma, &mb);
            works.push((
                if parity { "convert_parity" } else { "convert_winding" },
                Box::new(move || {
                    colino_original::convert::convert(ma, &oa).unwrap().topology.leaf_count() as u64
                }),
                Box::new(move || {
                    colino_sah::convert::convert(mb, &ob).unwrap().topology.leaf_count() as u64
                }),
            ));
        }
        if !refused {
            works.push((
                "hermite",
                Box::new(|| {
                    colino_original::hermite::hermite(&ma, &ca).unwrap().set.crossings().len()
                        as u64
                }),
                Box::new(|| {
                    colino_sah::hermite::hermite(&mb, &cb).unwrap().set.crossings().len() as u64
                }),
            ));
        }
        for (work, a, b) in &works {
            // One of each first, untimed, so that both start warm.
            a();
            b();
            for round in 0..rounds {
                for v in ["A", "B", "B", "A"] {
                    let t = Instant::now();
                    let n = if v == "A" { a() } else { b() };
                    println!("{name}\t{work}\t{v}\t{round}\t{:.6}\t{n}", t.elapsed().as_secs_f64());
                }
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("stats") => stats(),
        Some("check") => check(),
        Some("bytes") => bytes(),
        Some("same") => same(),
        Some("time") => time(args.get(2).and_then(|r| r.parse().ok()).unwrap_or(5)),
        _ => eprintln!("usage: sah-spike stats | check | bytes | same | time ROUNDS"),
    }
}
