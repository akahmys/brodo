//! Spike for B-029 (ROADMAP.md §3, issue 28): does 16 bits over a grid's range, or codes by
//! difference along a leaf's rows, store an archive smaller than binary16 or 8 bits within
//! its error, and how fast does it read?
//!
//! Each grid is spikes/quantise/'s, frozen (docs/formats.md §2) and cut as the archive cuts
//! it (§8.3): the part before the leaf values, chunks of 512 leaves, the part after; the
//! parts other than leaf chunks are compressed as they are. A leaf chunk's scalars become
//! codes: binary16 (§8.5's code 1), 8 bits over the grid's range (code 2), or 16 bits over
//! the grid's range, q = (x − lo) / (hi − lo) × 65535 rounded half away from zero. With
//! differences, each code but the first of its leaf's row of 8 values (the voxels along x,
//! §1.2) is replaced by its difference from the code before it in the row, same component,
//! wrapping, zigzagged so that a small difference of either sign is a small code. 16-bit
//! codes are stored shuffled, low bytes then high; 8-bit codes as they are; then
//! compressed by `lz4_flex`'s block format. 8- and 16-bit ranges, two `f64` a component,
//! are counted in the size.
//!
//! Reading decompresses the chunks on rayon, unshuffles, undoes the differences and
//! restores the values through a table (65 536 entries for binary16, built once a process;
//! 256 or 65 536 a component for 8 or 16 bits, built once a read), into one aligned buffer,
//! then checks it as a `GridView`, timed against copying the exact bytes and the same check.
//! brodo's own archive is written and read for exact, binary16 and 8 bits too, its sizes
//! and times beside the spike's.
//!
//! Every variant's error is measured on every leaf value against the bound its encoding
//! states; one beyond it ends the run. `--flush` rewrites 512 MB before each timed run,
//! outside the time. Timing (TESTING.md T5): `ROUNDS` rounds, the yardstick and the
//! variants in turn in each, the fastest and the median kept. Run the binary twice.

use std::time::Instant;

use brodo::archive::Encoding as Archived;
use brodo::cache::CacheEntry;
use brodo::field::Field;
use brodo::frozen::freeze;
use brodo::meta::GridMeta;
use brodo::topology::Topology;
use brodo::view::GridView;
use colino::convert::{Options, convert};
use colino::mesh::Mesh;
use rayon::prelude::*;
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout};

const BLOCK: usize = 32;
const CHUNK: usize = 512;
const ROUNDS: usize = 50;

#[derive(Clone, Copy, FromBytes, IntoBytes, Immutable, KnownLayout)]
#[repr(C, align(32))]
struct Block([u8; BLOCK]);

// ---- binary16, as spikes/quantise/ converts it ----------------------------------------

const F16_MAX: f64 = 65504.0;

/// `x`, finite and within ±65504, rounded to the nearest binary16, ties to even.
fn to_f16(x: f64) -> u16 {
    let sign = if x.is_sign_negative() { 0x8000 } else { 0 };
    let a = x.abs();
    assert!(a <= F16_MAX, "{x} is beyond binary16");
    let e = if a < 2f64.powi(-14) { -14 } else { ((a.to_bits() >> 52) & 0x7ff) as i32 - 1023 };
    let r = (a / 2f64.powi(e - 10)).round_ties_even() as u16;
    sign | (((e + 14) as u16) << 10).wrapping_add(r)
}

fn from_f16(h: u16) -> f64 {
    let (e, m) = (i32::from(h >> 10 & 31), f64::from(h & 1023));
    let a = match e {
        0 => m * 2f64.powi(-24),
        31 => {
            if m == 0.0 {
                f64::INFINITY
            } else {
                f64::NAN
            }
        }
        _ => (1024.0 + m) * 2f64.powi(e - 25),
    };
    if h & 0x8000 != 0 { -a } else { a }
}

// ---- grids -----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    F32,
    F64x3,
}

struct Grid {
    name: &'static str,
    kind: Kind,
    bytes: Vec<u8>,
    leaf_start: usize,
    leaf_end: usize,
    entry: CacheEntry,
}

fn word(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
}

impl Grid {
    fn new(name: &'static str, kind: Kind, bytes: Vec<u8>, entry: CacheEntry) -> Grid {
        let leaves = word(&bytes, 16 + 3 * 4);
        let leaf_start = word(&bytes, 36 + 3 * 4) * BLOCK;
        let leaf_end = leaf_start + leaves * 512 * word(&bytes, 12);
        Grid { name, kind, bytes, leaf_start, leaf_end, entry }
    }

    /// Bytes a scalar, and scalars a value.
    fn scalar(&self) -> (usize, usize) {
        match self.kind {
            Kind::F32 => (4, 1),
            Kind::F64x3 => (8, 3),
        }
    }

    fn parts(&self) -> Vec<(std::ops::Range<usize>, bool)> {
        let (s, c) = self.scalar();
        let mut out = vec![(0..self.leaf_start, false)];
        let step = CHUNK * 512 * s * c;
        let mut at = self.leaf_start;
        while at < self.leaf_end {
            let end = (at + step).min(self.leaf_end);
            out.push((at..end, true));
            at = end;
        }
        out.push((self.leaf_end..self.bytes.len(), false));
        out.retain(|(r, _)| !r.is_empty());
        out
    }

    fn scalars(&self, r: std::ops::Range<usize>) -> Vec<f64> {
        scalars(self.kind, &self.bytes[r])
    }

    fn storage_error(&self, x: f64) -> f64 {
        match self.kind {
            Kind::F32 => f64::from(f32::EPSILON) / 2.0 * x.abs(),
            Kind::F64x3 => 0.0,
        }
    }

    fn check(&self, bytes: &[u8]) {
        match self.kind {
            Kind::F32 => drop(GridView::<f32>::new(bytes).expect("a grid")),
            Kind::F64x3 => drop(GridView::<[f64; 3]>::new(bytes).expect("a grid")),
        }
    }
}

fn scalars(kind: Kind, b: &[u8]) -> Vec<f64> {
    match kind {
        Kind::F32 => b
            .chunks_exact(4)
            .map(|c| f64::from(f32::from_le_bytes(c.try_into().unwrap())))
            .collect(),
        Kind::F64x3 => {
            b.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect()
        }
    }
}

// ---- meshes, as spikes/archive/ builds them ------------------------------------------

/// The octahedron split `levels` times onto a sphere of radius `r`, off the lattice.
fn sphere(levels: u32, r: f64) -> Mesh {
    let mut vertices = vec![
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
        let mut mids = std::collections::BTreeMap::new();
        let mut next = Vec::with_capacity(triangles.len() * 4);
        for [a, b, c] in triangles {
            let mut mid = |u: u32, v: u32| {
                *mids.entry((u.min(v), u.max(v))).or_insert_with(|| {
                    let (p, q): ([f64; 3], [f64; 3]) = (vertices[u as usize], vertices[v as usize]);
                    let s = [0, 1, 2].map(|k| (p[k] + q[k]) / 2.0);
                    let n = s.iter().map(|x| x * x).sum::<f64>().sqrt();
                    vertices.push(s.map(|x| x / n));
                    (vertices.len() - 1) as u32
                })
            };
            let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
            next.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
        triangles = next;
    }
    let vertices = vertices.into_iter().map(|v| v.map(|x| x * r + 0.3)).collect();
    Mesh::new(vertices, triangles).with_unit(Some("millimeter".into()))
}

/// A box `size` voxels on a side, facing out, turned about x and then z, off the lattice.
fn slab(size: [f64; 3]) -> Mesh {
    let (a, b) = (0.5_f64, 0.3_f64);
    let turn = |corner: [f64; 3]| {
        let [x, y, z] = [0, 1, 2].map(|k| (corner[k] - 0.5) * size[k]);
        let (y, z) = (y * a.cos() - z * a.sin(), y * a.sin() + z * a.cos());
        let (x, y) = (x * b.cos() - y * b.sin(), x * b.sin() + y * b.cos());
        [x + 0.3, y + 0.1, z - 0.2]
    };
    let vertices = (0..8).map(|i| turn([0, 1, 2].map(|k| f64::from(i >> k & 1)))).collect();
    let triangles = vec![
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
    Mesh::new(vertices, triangles).with_unit(Some("millimeter".into()))
}

/// A field on `t` whose leaf voxels take `value` of their centre.
fn field<T: brodo::field::Value>(
    t: &Topology,
    background: T,
    value: impl Fn([f64; 3]) -> T,
) -> Field<T> {
    let mut f = Field::new(t, background);
    for n in t.leaf_numbers() {
        let voxels: Vec<_> = t.leaf_voxels(n).unwrap().collect();
        for (v, c) in f.leaf_mut(t, n).unwrap().iter_mut().zip(voxels) {
            *v = value(c.map(|x| f64::from(x) + 0.5));
        }
    }
    f
}

fn grids() -> Vec<Grid> {
    let ball = convert(&sphere(7, 200.0), &Options::new(1.0)).unwrap();
    let plate = convert(&slab([320.0, 320.0, 6.0]), &Options::new(1.0)).unwrap();
    let wide = convert(&slab([640.0, 640.0, 6.0]), &Options::new(1.0)).unwrap();
    let small = convert(&sphere(7, 100.0), &Options::new(1.0)).unwrap();
    let density = field(&ball.topology, 0.0_f32, |c| {
        let r2: f64 = c.iter().map(|x| x * x).sum();
        (-r2 / (2.0 * 100.0 * 100.0)).exp() as f32
    });
    let normals = field(&small.topology, [0.0_f64; 3], |c| {
        let n = c.iter().map(|x| x * x).sum::<f64>().sqrt();
        c.map(|x| x / n)
    });
    let meta = GridMeta::new("g", [1.0; 3], "millimeter").unwrap();
    let f32_grid = |name, t: &Topology, f: &Field<f32>| {
        Grid::new(
            name,
            Kind::F32,
            freeze(t, f).unwrap().as_bytes().to_vec(),
            CacheEntry::new(&meta, t, f).unwrap(),
        )
    };
    vec![
        f32_grid("sdf_sphere_r200", &ball.topology, &ball.field),
        f32_grid("sdf_slab_320", &plate.topology, &plate.field),
        f32_grid("sdf_slab_640", &wide.topology, &wide.field),
        f32_grid("density_sphere_r200", &ball.topology, &density),
        Grid::new(
            "normals_sphere_r100",
            Kind::F64x3,
            freeze(&small.topology, &normals).unwrap().as_bytes().to_vec(),
            CacheEntry::new(&meta, &small.topology, &normals).unwrap(),
        ),
    ]
}

// ---- encodings -------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Code {
    Exact,
    F16,
    U8,
    U16,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Encoding {
    code: Code,
    delta: bool,
}

impl Encoding {
    fn name(self) -> String {
        let base = match self.code {
            Code::Exact => "exact",
            Code::F16 => "f16-shuffled",
            Code::U8 => "u8-range",
            Code::U16 => "u16-range-shuffled",
        };
        format!("{base}{}", if self.delta { "+rowdiff" } else { "" })
    }

    /// Bits a code.
    fn bits(self) -> u32 {
        match self.code {
            Code::U8 => 8,
            _ => 16,
        }
    }

    fn ranged(self) -> bool {
        matches!(self.code, Code::U8 | Code::U16)
    }

    /// The largest code over a range.
    fn levels(self) -> f64 {
        f64::from((1_u32 << self.bits()) - 1)
    }
}

const ENCODINGS: [Encoding; 7] = [
    Encoding { code: Code::Exact, delta: false },
    Encoding { code: Code::F16, delta: false },
    Encoding { code: Code::F16, delta: true },
    Encoding { code: Code::U8, delta: false },
    Encoding { code: Code::U8, delta: true },
    Encoding { code: Code::U16, delta: false },
    Encoding { code: Code::U16, delta: true },
];

/// Each component's least and greatest scalar in `xs`.
fn ranges(xs: &[f64], components: usize) -> Vec<(f64, f64)> {
    let mut r = vec![(f64::INFINITY, f64::NEG_INFINITY); components];
    for (i, x) in xs.iter().enumerate() {
        let c = &mut r[i % components];
        *c = (c.0.min(*x), c.1.max(*x));
    }
    r
}

/// `x` over `(lo, hi)` as a code of `levels` steps, half away from zero (§8.5's rule).
fn to_level(x: f64, (lo, hi): (f64, f64), levels: f64) -> u16 {
    if hi == lo { 0 } else { ((x - lo) / (hi - lo) * levels).round().clamp(0.0, levels) as u16 }
}

fn from_level(q: u16, (lo, hi): (f64, f64), levels: f64) -> f64 {
    lo + f64::from(q) * ((hi - lo) / levels)
}

/// Whether scalar `s`, `components` a value, is the first of its leaf's row of 8 values;
/// chunks start at a leaf, so a row's values are consecutive.
fn row_start(s: usize, components: usize) -> bool {
    (s / components) % 8 == 0
}

/// Codes of `bits` replaced, but the first of each row, by their zigzagged difference from
/// the code before them in the row, same component.
fn difference(codes: &mut [u16], components: usize, bits: u32) {
    let mask = ((1_u32 << bits) - 1) as u16;
    let shift = 16 - bits;
    for s in (0..codes.len()).rev() {
        if row_start(s, components) {
            continue;
        }
        let d = codes[s].wrapping_sub(codes[s - components]) & mask;
        // The difference as a signed number of `bits`, then zigzagged.
        let signed = ((d << shift) as i16) >> shift;
        codes[s] = (((signed << 1) ^ (signed >> 15)) as u16) & mask;
    }
}

/// Undoes `difference`, row by row from its start.
fn undifference(codes: &mut [u16], components: usize, bits: u32) {
    let mask = ((1_u32 << bits) - 1) as u16;
    for s in 0..codes.len() {
        if row_start(s, components) {
            continue;
        }
        let z = codes[s];
        let signed = (z >> 1) ^ (z & 1).wrapping_neg();
        codes[s] = codes[s - components].wrapping_add(signed) & mask;
    }
}

struct Stored {
    bytes: Vec<u8>,
    leaf: bool,
    raw: std::ops::Range<usize>,
}

struct Archive {
    encoding: Encoding,
    parts: Vec<Stored>,
    ranges: Vec<(f64, f64)>,
}

impl Archive {
    fn size(&self) -> usize {
        self.parts.iter().map(|p| p.bytes.len()).sum::<usize>() + 16 * self.ranges.len()
    }
}

fn encode(g: &Grid, e: Encoding) -> Archive {
    let (_, components) = g.scalar();
    let ranges = if e.ranged() {
        ranges(&g.scalars(g.leaf_start..g.leaf_end), components)
    } else {
        Vec::new()
    };
    let parts = g
        .parts()
        .into_par_iter()
        .map(|(r, leaf)| {
            if !leaf || e.code == Code::Exact {
                return Stored {
                    bytes: lz4_flex::block::compress(&g.bytes[r.clone()]),
                    leaf,
                    raw: r,
                };
            }
            let xs = g.scalars(r.clone());
            let mut codes: Vec<u16> = match e.code {
                Code::F16 => xs.iter().map(|x| to_f16(*x)).collect(),
                _ => xs
                    .iter()
                    .enumerate()
                    .map(|(i, x)| to_level(*x, ranges[i % components], e.levels()))
                    .collect(),
            };
            if e.delta {
                difference(&mut codes, components, e.bits());
            }
            let plain: Vec<u8> = if e.bits() == 8 {
                codes.iter().map(|c| *c as u8).collect()
            } else {
                codes.iter().map(|c| *c as u8).chain(codes.iter().map(|c| (c >> 8) as u8)).collect()
            };
            Stored { bytes: lz4_flex::block::compress(&plain), leaf, raw: r }
        })
        .collect();
    Archive { encoding: e, parts, ranges }
}

/// Every binary16's value as `f32` and as `f64`: built once a process.
fn f16_tables() -> &'static (Vec<f32>, Vec<f64>) {
    static T: std::sync::OnceLock<(Vec<f32>, Vec<f64>)> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let f64: Vec<f64> = (0..=u16::MAX).map(from_f16).collect();
        (f64.iter().map(|x| *x as f32).collect(), f64)
    })
}

/// A table per component, of every code's value: the binary16 table, or the range's levels.
fn tables<T: Copy + Send + Sync>(a: &Archive, narrow: impl Fn(f64) -> T, f16: &[T]) -> Vec<Vec<T>> {
    match a.encoding.code {
        Code::F16 => vec![f16.to_vec()],
        _ => {
            let n = 1_usize << a.encoding.bits();
            a.ranges
                .iter()
                .map(|r| {
                    (0..n).map(|q| narrow(from_level(q as u16, *r, a.encoding.levels()))).collect()
                })
                .collect()
        }
    }
}

fn restore<T: Copy>(
    out: &mut [T],
    s: &[u8],
    codes: &mut Vec<u16>,
    e: Encoding,
    components: usize,
    tables: &[Vec<T>],
) {
    let n = out.len();
    codes.clear();
    if e.bits() == 8 {
        codes.extend(s.iter().map(|b| u16::from(*b)));
    } else {
        let (lo, hi) = s.split_at(n);
        codes.extend(lo.iter().zip(hi).map(|(l, h)| u16::from(*l) | u16::from(*h) << 8));
    }
    if e.delta {
        undifference(codes, components, e.bits());
    }
    if tables.len() == 1 {
        let t = &tables[0];
        for (o, c) in out.iter_mut().zip(codes.iter()) {
            *o = t[usize::from(*c)];
        }
    } else {
        for (o, c) in out.chunks_exact_mut(components).zip(codes.chunks_exact(components)) {
            for k in 0..components {
                o[k] = tables[k][usize::from(c[k])];
            }
        }
    }
}

fn decode(g: &Grid, a: &Archive) -> Vec<Block> {
    let (scalar, components) = g.scalar();
    let e = a.encoding;
    let (f16_32, f16_64) = f16_tables();
    let (t32, t64) = match (e.code, g.kind) {
        (Code::Exact, _) => (Vec::new(), Vec::new()),
        (_, Kind::F32) => (tables(a, |x| x as f32, f16_32), Vec::new()),
        (_, Kind::F64x3) => (Vec::new(), tables(a, |x| x, f16_64)),
    };
    let mut blocks = vec![Block([0; BLOCK]); g.bytes.len() / BLOCK];
    let mut rest = blocks.as_mut_bytes();
    let mut rooms = Vec::new();
    for p in &a.parts {
        let (room, next) = rest.split_at_mut(p.raw.len());
        rooms.push((p, room));
        rest = next;
    }
    rooms.into_par_iter().for_each_init(
        || (Vec::new(), Vec::new()),
        |(scratch, codes): &mut (Vec<u8>, Vec<u16>), (p, room)| {
            if !p.leaf || e.code == Code::Exact {
                assert_eq!(lz4_flex::block::decompress_into(&p.bytes, room).unwrap(), room.len());
                return;
            }
            let n = room.len() / scalar;
            let width = (e.bits() / 8) as usize;
            scratch.resize(n * width, 0);
            assert_eq!(lz4_flex::block::decompress_into(&p.bytes, scratch).unwrap(), n * width);
            match g.kind {
                Kind::F32 => restore(
                    <[f32]>::mut_from_bytes(room).unwrap(),
                    scratch,
                    codes,
                    e,
                    components,
                    &t32,
                ),
                Kind::F64x3 => restore(
                    <[f64]>::mut_from_bytes(room).unwrap(),
                    scratch,
                    codes,
                    e,
                    components,
                    &t64,
                ),
            }
        },
    );
    blocks
}

/// The largest error over every leaf scalar, absolute and relative to the scalar, and the
/// largest over its bound; the parts outside the leaves must come back exact.
fn errors(g: &Grid, a: &Archive, back: &[u8]) -> (f64, f64, f64) {
    let (_, components) = g.scalar();
    let e = a.encoding;
    let (mut abs, mut rel, mut over) = (0.0_f64, 0.0_f64, 0.0_f64);
    for p in &a.parts {
        if !p.leaf {
            assert!(
                back[p.raw.clone()] == g.bytes[p.raw.clone()],
                "{}: a part outside the leaves changed",
                g.name
            );
            continue;
        }
        let xs = g.scalars(p.raw.clone());
        let ys = scalars(g.kind, &back[p.raw.clone()]);
        for (i, (x, y)) in xs.iter().zip(&ys).enumerate() {
            let err = (y - x).abs();
            let bound = match e.code {
                Code::Exact => 0.0,
                Code::F16 => x.abs() * 2f64.powi(-11) + 2f64.powi(-25),
                _ => {
                    let (lo, hi) = a.ranges[i % components];
                    (hi - lo) / (2.0 * e.levels()) * (1.0 + 1e-12)
                }
            } + g.storage_error(*y);
            abs = abs.max(err);
            if *x != 0.0 {
                rel = rel.max(err / x.abs());
            }
            assert!(
                err <= bound,
                "{} {}: error {err} at {x} beyond its bound {bound}",
                g.name,
                e.name()
            );
            if bound > 0.0 {
                over = over.max(err / bound);
            }
        }
    }
    (abs, rel, over)
}

/// Copying and checking the exact bytes as a cache file reads them: the yardstick.
fn reference(g: &Grid) -> u128 {
    let t = Instant::now();
    let mut blocks = vec![Block([0; BLOCK]); g.bytes.len() / BLOCK];
    blocks.as_mut_bytes().copy_from_slice(&g.bytes);
    g.check(blocks.as_bytes());
    t.elapsed().as_nanos()
}

fn flush(buffer: &mut [u64], round: u64) {
    if !buffer.is_empty() {
        buffer
            .par_chunks_mut(1 << 16)
            .for_each(|c| c.iter_mut().for_each(|x| *x = x.wrapping_add(round)));
        std::hint::black_box(&*buffer);
    }
}

fn summary(xs: &mut [u128]) -> (f64, f64) {
    xs.sort_unstable();
    (xs[0] as f64 / 1e6, xs[xs.len() / 2] as f64 / 1e6)
}

/// brodo's archive of `g` alone in `encoding`: its bytes.
fn brodo_archive(g: &Grid, encoding: Archived) -> Vec<u8> {
    brodo::archive::to_bytes_with(&[(&g.entry, encoding)]).unwrap()
}

fn main() {
    let threads = rayon::current_num_threads();
    let mut buffer =
        if std::env::args().any(|a| a == "--flush") { vec![1_u64; 1 << 26] } else { Vec::new() };
    println!(
        "grid\tencoding\tbytes\tstored\tratio\tmax_abs_error\tmax_rel_error\terror_over_bound\tencode_ms_{threads}t\tdecode_ms\tcopy_check_ms\tdecode_over_copy\tdecode_median_ms\tcopy_median_ms\tmedian_over_median"
    );
    f16_tables();
    for g in grids() {
        eprintln!("{}: {} bytes, leaves {}..{}", g.name, g.bytes.len(), g.leaf_start, g.leaf_end);
        let mut variants = Vec::new();
        for e in ENCODINGS {
            let t = Instant::now();
            let a = encode(&g, e);
            let enc = t.elapsed().as_nanos();
            let back = decode(&g, &a);
            g.check(back.as_bytes());
            let err = errors(&g, &a, back.as_bytes());
            if e.code == Code::Exact {
                assert!(back.as_bytes() == g.bytes.as_slice(), "{}: exact differs", g.name);
            }
            variants.push((a, enc, Vec::with_capacity(ROUNDS), err));
        }
        // brodo's archive, for the encodings it has: its size, and its read timed as the
        // spike's decodes are.
        let brodo: Vec<(&str, Vec<u8>)> = vec![
            ("brodo-exact", brodo_archive(&g, Archived::Exact)),
            ("brodo-binary16", brodo_archive(&g, Archived::Binary16)),
            ("brodo-8bit", brodo_archive(&g, Archived::EightBit)),
        ];
        let mut brodo_times: Vec<Vec<u128>> = vec![Vec::with_capacity(ROUNDS); brodo.len()];
        let mut copy = Vec::with_capacity(ROUNDS);
        for round in 0..ROUNDS as u64 {
            flush(&mut buffer, round);
            copy.push(reference(&g));
            for v in &mut variants {
                flush(&mut buffer, round);
                let t = Instant::now();
                let back = decode(&g, &v.0);
                g.check(back.as_bytes());
                v.2.push(t.elapsed().as_nanos());
            }
            for ((_, bytes), times) in brodo.iter().zip(&mut brodo_times) {
                flush(&mut buffer, round);
                let t = Instant::now();
                let file = brodo::archive::from_bytes(bytes, u64::MAX).unwrap();
                std::hint::black_box(&file);
                times.push(t.elapsed().as_nanos());
            }
        }
        let (copy, copy_median) = summary(&mut copy);
        let line = |name: &str, stored: usize, err: (f64, f64, f64), enc: f64, dec: &mut [u128]| {
            let (dec, dec_median) = summary(dec);
            let (abs, rel, over) = err;
            println!(
                "{}\t{name}\t{}\t{stored}\t{:.4}\t{abs:.3e}\t{rel:.3e}\t{over:.3}\t{enc:.2}\t{dec:.3}\t{copy:.3}\t{:.2}\t{dec_median:.3}\t{copy_median:.3}\t{:.2}",
                g.name,
                g.bytes.len(),
                stored as f64 / g.bytes.len() as f64,
                dec / copy,
                dec_median / copy_median,
            );
        };
        for (a, enc, mut dec, err) in variants {
            line(&a.encoding.name(), a.size(), err, enc as f64 / 1e6, &mut dec);
        }
        for ((name, bytes), mut times) in brodo.into_iter().zip(brodo_times) {
            line(name, bytes.len(), (f64::NAN, f64::NAN, f64::NAN), f64::NAN, &mut times);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Differences of 8- and 16-bit codes come back as they were, across wrapping and both
    /// signs, for one component and three.
    #[test]
    fn differences_undo() {
        let mut g = 12345_u32;
        for (bits, components) in [(8, 1), (8, 3), (16, 1), (16, 3)] {
            let mask = (1_u32 << bits) - 1;
            let codes: Vec<u16> = (0..512 * components)
                .map(|_| {
                    g = g.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    (g >> 8 & mask) as u16
                })
                .collect();
            let mut d = codes.clone();
            difference(&mut d, components, bits);
            assert!(d.iter().all(|c| u32::from(*c) <= mask));
            undifference(&mut d, components, bits);
            assert_eq!(d, codes, "{bits} {components}");
        }
        // A step of +1 and of −1 zigzag to 2 and 1.
        let mut d = vec![10, 11, 10, 10, 0, 0, 0, 0];
        difference(&mut d, 1, 16);
        assert_eq!(d, vec![10, 2, 1, 0, 19, 0, 0, 0]);
    }
}
