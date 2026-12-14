//! Spike for issue 35: value dilation over 26 neighbours, as the 27-voxel maximum or as
//! the maximum along each axis in turn.
//!
//! Three ways are timed on one field: `now`, pentola's `dilate_values` as released;
//! `cube`, the 27-voxel maximum by a total order; `axes`, the maximum along x, then y,
//! then z, by the same order. The order makes the maximum one value whatever the order
//! of reading, so `axes` must give `cube`'s bits, which the run asserts before it times.
//! The order: a NaN above every number, NaNs by their bits, numbers by `total_cmp`, so
//! −0 below +0. The report is `REPORT.md`.
//!
//! Usage: `valuesep-spike <rounds>`.

use std::cmp::Ordering;
use std::time::Instant;

use brodo::error::FieldError;
use brodo::field::Field;
use brodo::gather::{GATHER_EDGE, GATHER_VOXELS, gather};
use brodo::parallel::par_update;
use brodo::topology::Topology;
use pentola::analysis::Connectivity;
use pentola::morphology::{Morphology, dilate_values};

/// The band's half-width in voxels.
const BAND: f64 = 3.0;

/// The order the maximum is taken by: every NaN above every number.
fn order(a: f32, b: f32) -> Ordering {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => a.to_bits().cmp(&b.to_bits()),
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => a.total_cmp(&b),
    }
}

fn max(a: f32, b: f32) -> f32 {
    if order(b, a) == Ordering::Greater { b } else { a }
}

/// A sphere's band of leaves, R voxels in radius.
fn sphere(r: f64) -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    let h = (r + BAND) as i32 + 1;
    for z in -h..h {
        for y in -h..h {
            for x in -h..h {
                let p = [x, y, z].map(|c| f64::from(c) + 0.5);
                let d = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - r;
                if d.abs() < BAND {
                    e.activate([x, y, z]).unwrap();
                }
            }
        }
    }
    e.commit().unwrap().0
}

/// Values: uniform in [−1, 1), with 1 in 100 a NaN of a random sign and payload and 1 in
/// 20 a zero of a random sign.
fn values(t: &Topology) -> Field<f32> {
    let mut f = Field::new(t, 0.0_f32);
    par_update(t, &mut f, |n, out| {
        let mut s = u64::from(n.get()).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        for v in out.iter_mut() {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let u = (s >> 40) as u32;
            *v = match u % 100 {
                0 => f32::from_bits(0x7FC0_0000 | (u & 0x3F_FFFF) | ((u & 1) << 31)),
                1..=5 => if u & 2 == 0 { 0.0 } else { -0.0 },
                _ => (u & 0xFF_FFFF) as f32 / 8_388_608.0 - 1.0,
            };
        }
        Ok::<(), FieldError>(())
    })
    .unwrap();
    f
}

fn at(x: usize, y: usize, z: usize) -> usize {
    x + GATHER_EDGE * (y + GATHER_EDGE * z)
}

/// One pass of the 27-voxel maximum.
fn cube(t: &Topology, f: &Field<f32>) -> Field<f32> {
    let mut next = f.clone();
    par_update(t, &mut next, |n, out| {
        let mut g = [f.background(); GATHER_VOXELS];
        gather(t, f, n, &mut g)?;
        for (i, o) in out.iter_mut().enumerate() {
            let (x, y, z) = (i % 8, i / 8 % 8, i / 64);
            let mut m = g[at(x + 1, y + 1, z + 1)];
            for dz in 0..3 {
                for dy in 0..3 {
                    for dx in 0..3 {
                        m = max(m, g[at(x + dx, y + dy, z + dz)]);
                    }
                }
            }
            *o = m;
        }
        Ok::<(), FieldError>(())
    })
    .unwrap();
    next
}

/// One pass of the maximum along x, then y, then z.
fn axes(t: &Topology, f: &Field<f32>) -> Field<f32> {
    let mut next = f.clone();
    par_update(t, &mut next, |n, out| {
        let mut g = [f.background(); GATHER_VOXELS];
        gather(t, f, n, &mut g)?;
        // Along x: 10 × 10 rows of 8; along y: 10 planes of 8 × 8; along z: the leaf.
        let mut a = [0.0_f32; 10 * 10 * 8];
        for z in 0..10 {
            for y in 0..10 {
                for x in 0..8 {
                    let r = at(x, y, z);
                    a[x + 8 * (y + 10 * z)] = max(max(g[r], g[r + 1]), g[r + 2]);
                }
            }
        }
        let mut b = [0.0_f32; 10 * 8 * 8];
        for z in 0..10 {
            for y in 0..8 {
                for x in 0..8 {
                    let r = |dy: usize| a[x + 8 * (y + dy + 10 * z)];
                    b[x + 8 * (y + 8 * z)] = max(max(r(0), r(1)), r(2));
                }
            }
        }
        for (i, o) in out.iter_mut().enumerate() {
            let r = |dz: usize| b[i % 64 + 64 * (i / 64 + dz)];
            *o = max(max(r(0), r(1)), r(2));
        }
        Ok::<(), FieldError>(())
    })
    .unwrap();
    next
}

fn same(t: &Topology, a: &Field<f32>, b: &Field<f32>) -> bool {
    t.leaf_numbers().all(|n| {
        a.leaf(t, n).unwrap().iter().zip(b.leaf(t, n).unwrap()).all(|(x, y)| x.to_bits() == y.to_bits())
    })
}

/// The least time of `rounds` runs of `k` passes, in milliseconds.
fn time(rounds: u32, k: u32, mut pass: impl FnMut() -> Field<f32>) -> f64 {
    let mut best = f64::INFINITY;
    for _ in 0..rounds {
        let start = Instant::now();
        for _ in 0..k {
            std::hint::black_box(pass());
        }
        best = best.min(start.elapsed().as_secs_f64() * 1e3);
    }
    best
}

fn main() {
    let rounds: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(5);
    println!("threads\t{}", rayon_threads());
    println!("shape\tleaves\tnan_voxels\tzero_voxels\tnow_ms\tcube_ms\taxes_ms\tnow_over_axes\tcube_over_axes\tchanged_voxels");
    for r in [80.0, 250.0] {
        let t = sphere(r);
        let f = values(&t);
        let (mut nans, mut zeros) = (0_u64, 0_u64);
        for n in t.leaf_numbers() {
            for v in f.leaf(&t, n).unwrap() {
                nans += u64::from(v.is_nan());
                zeros += u64::from(*v == 0.0);
            }
        }
        // What is timed holds what the report says: NaNs and zeros among the values, and
        // the two ways agreeing bit for bit after one pass and after two.
        assert!(nans > 0 && zeros > 0);
        let (c1, a1) = (cube(&t, &f), axes(&t, &f));
        assert!(same(&t, &c1, &a1), "one pass differs");
        assert!(same(&t, &cube(&t, &c1), &axes(&t, &a1)), "two passes differ");
        let m = Morphology::new(Connectivity::TwentySix, 1);
        // The voxels whose bits the order changes from what pentola gives now: a NaN or a
        // zero of another sign or payload.
        let released = dilate_values(&t, &f, &m).unwrap();
        let mut changed = 0_u64;
        for n in t.leaf_numbers() {
            for (x, y) in released.leaf(&t, n).unwrap().iter().zip(c1.leaf(&t, n).unwrap()) {
                if x.to_bits() != y.to_bits() {
                    assert!((x.is_nan() && y.is_nan()) || (*x == 0.0 && *y == 0.0), "{x} {y}");
                    changed += 1;
                }
            }
        }
        let now = time(rounds, 1, || dilate_values(&t, &f, &m).unwrap());
        let c = time(rounds, 1, || cube(&t, &f));
        let a = time(rounds, 1, || axes(&t, &f));
        println!(
            "sphere R={r}\t{}\t{nans}\t{zeros}\t{now:.2}\t{c:.2}\t{a:.2}\t{:.2}\t{:.2}\t{changed}",
            t.leaf_count(),
            now / a,
            c / a
        );
    }
}

fn rayon_threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}
