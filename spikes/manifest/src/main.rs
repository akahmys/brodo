//! Spike for issue 34: how much of a topology's memory is its table of each leaf's 26
//! neighbours, and how large a `Location` is.
//!
//! A counting allocator measures the heap a committed topology holds: what is allocated
//! while it is made and kept, less what the editor and the empty topology held. The
//! table's share is its leaves × 26 × `size_of::<Location>()`. The report is `REPORT.md`.
//!
//! Usage: `manifest-spike`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

use brodo::topology::{Location, Topology};

struct Counting;

static LIVE: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        LIVE.fetch_add(l.size() as isize, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size() as isize, Ordering::Relaxed);
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        LIVE.fetch_add(n as isize - l.size() as isize, Ordering::Relaxed);
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static A: Counting = Counting;

/// The voxels of a shape, each activated.
fn shape(voxels: impl Fn(&mut dyn FnMut([i32; 3]))) -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    voxels(&mut |v| {
        e.activate(v).unwrap();
    });
    e.commit().unwrap().0
}

/// A sphere's band, |φ| < 3 voxels.
fn sphere(r: f64) -> Topology {
    let h = (r + 3.0) as i32 + 1;
    shape(|on| {
        for z in -h..h {
            for y in -h..h {
                for x in -h..h {
                    let p = [x, y, z].map(|c| f64::from(c) + 0.5);
                    let d = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - r;
                    if d.abs() < 3.0 {
                        on([x, y, z]);
                    }
                }
            }
        }
    })
}

/// A plate one leaf thick, `n` leaves a side.
fn plate(n: i32) -> Topology {
    shape(|on| {
        for y in 0..n {
            for x in 0..n {
                on([x * 8, y * 8, 0]);
            }
        }
    })
}

/// A solid block of `n`³ leaves.
fn block(n: i32) -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                e.activate([x * 8, y * 8, z * 8]).unwrap();
            }
        }
    }
    e.commit().unwrap().0
}

/// Bytes of a number in the smaller row, and of the `u64` of 26 kinds, 2 bits each.
const NUMBER: usize = 4;
const KINDS: usize = 8;
/// Bytes of a leaf's `f32` values.
const F32_LEAF: usize = 512 * 4;

fn main() {
    let loc = std::mem::size_of::<Location>();
    let (table, smaller) = (26 * loc, 26 * NUMBER + KINDS);
    println!("location_bytes\t{loc}\ttable_bytes_per_leaf\t{table}");
    println!("number_bytes\t{NUMBER}\tkinds_bytes\t{KINDS}\tsmaller_row_bytes\t{smaller}");
    println!("f32_leaf_bytes\t{F32_LEAF}");
    println!(
        "shape\tleaves\ttiles\theap_bytes\tbytes_per_leaf\ttable_share_pct\trest_bytes_per_leaf\tsmaller_bytes_per_leaf\tsaved_pct\ttable_share_with_f32_field_pct"
    );
    let shapes: [(&str, Box<dyn Fn() -> Topology>); 5] = [
        ("sphere R=80", Box::new(|| sphere(80.0))),
        ("sphere R=250", Box::new(|| sphere(250.0))),
        ("plate 256x256", Box::new(|| plate(256))),
        ("block 32^3", Box::new(|| block(32))),
        ("block 64^3", Box::new(|| block(64))),
    ];
    for (name, make) in shapes {
        let before = LIVE.load(Ordering::Relaxed);
        let t = make();
        let held = LIVE.load(Ordering::Relaxed) - before;
        let leaves = t.leaf_count() as f64;
        let per = held as f64 / leaves;
        let rest = per - table as f64;
        let small = rest + smaller as f64;
        println!(
            "{name}\t{}\t{}\t{held}\t{per:.1}\t{:.0}\t{rest:.0}\t{small:.0}\t{:.0}\t{:.1}",
            t.leaf_count(),
            t.tile_count(),
            100.0 * table as f64 / per,
            100.0 * (1.0 - small / per),
            100.0 * table as f64 / (per + F32_LEAF as f64),
        );
        drop(t);
    }
}
