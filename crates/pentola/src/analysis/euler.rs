//! The Euler characteristic (ARCHITECTURE.md §8.1, ADR-0024) of the voxels whose value
//! meets a condition: χ = n₀ − n₁ + n₂ − n₃ over the cells of their closed unit cubes
//! (26-connectivity), or of the dual complex of their open cubes (6-connectivity).
//!
//! Each lattice vertex owns itself and the three edges, three faces and one cube on its
//! positive side, all among the 8 voxels around it, so χ is a sum over vertices of a value
//! of their 2×2×2 pattern. A vertex among 8 voxels of one kind adds nothing. A vertex
//! touching a leaf is summed by the leaf holding the first of its voxels, x fastest, in
//! parallel; elsewhere the voxels meeting the condition are the tiles that meet it, and
//! only the vertices on their edges can add anything.

use rayon::prelude::*;

use super::Connectivity;
use brodo::field::{Field, Value};
use brodo::gather::{GATHER_EDGE, GATHER_VOXELS, gather};
use brodo::topology::Offset;
use brodo::topology::{LeafNumber, Location, Path, TileNumber, Topology};

use crate::coords::coord;
use crate::error::AnalysisError;

/// The cells a vertex owns: their dimension, and the voxels around each among its 8, as
/// bits numbered x fastest with 1 on the positive side (bit `i + 2j + 4k`).
const CELLS: [(u32, u8); 8] = [
    (0, 0xff), // the vertex
    (1, 0xaa), // the edge along +x: the voxels with i = 1
    (1, 0xcc), // +y
    (1, 0xf0), // +z
    (2, 0x88), // the face in +x +y
    (2, 0xa0), // +x +z
    (2, 0xc0), // +y +z
    (3, 0x80), // the cube in +x +y +z
];

/// What a vertex adds to χ by pattern: of closed cubes, and of the dual of open ones. Above
/// `table`, which the audit's call graph would otherwise read as calling itself.
const TWENTY_SIX: [i8; 256] = table(false);
const SIX: [i8; 256] = table(true);

/// What a vertex adds to χ for each pattern of the 8 voxels around it.
const fn table(six: bool) -> [i8; 256] {
    let mut out = [0_i8; 256];
    let mut pattern = 0;
    while pattern < 256 {
        let mut sum = 0_i8;
        let mut c = 0;
        while c < CELLS.len() {
            let (dim, around) = CELLS[c];
            #[expect(clippy::cast_possible_truncation, reason = "pattern is below 256")]
            let met = pattern as u8 & around;
            // Closed cubes: a cell is in when any voxel around it is. Open cubes joined by
            // faces: the dual complex, whose cell stands for one of dimension 3 − d, is in
            // when every voxel around it is.
            let (counted, odd) =
                if six { (met == around, (3 - dim) % 2 == 1) } else { (met != 0, dim % 2 == 1) };
            if counted {
                sum += if odd { -1 } else { 1 };
            }
            c += 1;
        }
        out[pattern] = sum;
        pattern += 1;
    }
    out
}

/// The Euler characteristic of the voxels of `f` whose value meets `meets`, with the
/// given connectivity. The set must be bounded: a background that meets the condition is
/// refused.
pub fn euler<T: Value>(
    t: &Topology,
    f: &Field<T>,
    meets: impl Fn(T) -> bool + Sync,
    conn: Connectivity,
) -> Result<i64, AnalysisError> {
    f.belongs_to(t)?;
    if meets(f.background()) {
        return Err(AnalysisError::Unbounded);
    }
    let table = match conn {
        Connectivity::Six => &SIX,
        Connectivity::TwentySix => &TWENTY_SIX,
    };
    let numbers: Vec<LeafNumber> = t.leaf_numbers().collect();
    // Gathered in leaf order, then folded, so that the error is the lowest-numbered leaf's
    // whatever the thread count, as `par_update` gives.
    let leaves: Vec<Result<i64, AnalysisError>> =
        numbers.par_iter().map(|n| leaf_vertices(t, f, *n, &meets, table)).collect();
    let leaves = leaves.into_iter().collect::<Result<Vec<i64>, _>>()?;
    Ok(leaves.iter().sum::<i64>() + tile_edges(t, f, &meets, table)?)
}

/// Which of the 27 blocks around a leaf a gathered coordinate, -1 to 8, falls in.
fn block_of(c: [i32; 3]) -> usize {
    let step = |x: i32| usize::from(x >= 0) + usize::from(x > 7);
    step(c[0]) + 3 * step(c[1]) + 9 * step(c[2])
}

/// The places of a vertex's 8 voxels in a gathered array, from that of its first, by bit
/// `i + 2j + 4k` as `CELLS` numbers them.
const AROUND: [usize; 8] = {
    let mut out = [0; 8];
    let mut bit = 0;
    while bit < 8 {
        out[bit] =
            (bit & 1) + GATHER_EDGE * (bit >> 1 & 1) + GATHER_EDGE * GATHER_EDGE * (bit >> 2);
        bit += 1;
    }
    out
};

/// Which of the 27 blocks around leaf `n`, itself among them, are leaves.
fn leaf_blocks(t: &Topology, n: LeafNumber) -> Result<[bool; 27], AnalysisError> {
    let mut is_leaf = [false; 27];
    is_leaf[block_of([0; 3])] = true;
    for (d, loc) in Offset::all().zip(t.neighbours(n)?) {
        is_leaf[block_of(d.delta().map(|x| x * 8))] = matches!(loc, Location::Leaf(_));
    }
    Ok(is_leaf)
}

/// The block holding the first of a vertex's 8 voxels in a leaf, x fastest, the vertex at
/// gathered coordinates `v`.
fn first_block(is_leaf: &[bool; 27], [a, b, c]: [i32; 3]) -> Option<usize> {
    (0..8)
        .map(|bit| block_of([a - 1 + (bit & 1), b - 1 + (bit >> 1 & 1), c - 1 + (bit >> 2)]))
        .find(|k| is_leaf[*k])
}

/// The pattern of the 8 voxels around the vertex at gathered coordinates `v`, those of its
/// first.
fn pattern_at(met: &[bool; GATHER_VOXELS], v: [i32; 3]) -> usize {
    let [x, y, z] = v.map(|q| usize::try_from(q).unwrap_or(0));
    let at = x + GATHER_EDGE * (y + GATHER_EDGE * z);
    AROUND.iter().enumerate().fold(0, |p, (bit, d)| p | usize::from(met[at + d]) << bit)
}

/// The sum over the vertices leaf `n` counts: those at gathered coordinates 0 to 8 whose
/// first voxel in a leaf, x fastest, is in this one. A vertex at 1 to 8 along every axis has
/// its first voxel, its 8th's least along each axis, in this leaf, and is counted without
/// looking.
fn leaf_vertices<T: Value>(
    t: &Topology,
    f: &Field<T>,
    n: LeafNumber,
    meets: &impl Fn(T) -> bool,
    table: &[i8; 256],
) -> Result<i64, AnalysisError> {
    let mut g = [f.background(); GATHER_VOXELS];
    gather(t, f, n, &mut g)?;
    let met = g.map(meets);
    let is_leaf = leaf_blocks(t, n)?;
    let own = Some(block_of([0; 3]));
    let mut sum = 0_i64;
    for c in 0..=8_i32 {
        for b in 0..=8_i32 {
            for a in 0..=8_i32 {
                let v = [a, b, c];
                if v.contains(&0) && first_block(&is_leaf, v) != own {
                    continue;
                }
                sum += i64::from(table[pattern_at(&met, v)]);
            }
        }
    }
    Ok(sum)
}

/// The sum over the vertices on the edges of the tiles that meet the condition, each once,
/// leaving out those touching a leaf, which the leaves count. The tiles are summed in
/// parallel; a vertex on several tiles' edges is summed by the first of them among its 8
/// voxels, x fastest, so that no set of vertices is kept.
fn tile_edges<T: Value>(
    t: &Topology,
    f: &Field<T>,
    meets: &(impl Fn(T) -> bool + Sync),
    table: &[i8; 256],
) -> Result<i64, AnalysisError> {
    let numbers: Vec<TileNumber> = t.tile_numbers().collect();
    let sums: Vec<Result<i64, AnalysisError>> =
        numbers.par_iter().map(|n| tile_vertices(t, f, *n, meets, table)).collect();
    sums.into_iter().sum()
}

/// Whether `p`, a corner of one of the voxels of the region of edge `edge` at `o`, lies on
/// an edge of it: on its boundary along two axes or three.
fn on_edge(o: [i64; 3], edge: i64, p: [i64; 3]) -> bool {
    (0..3).filter(|k| p[*k] == o[*k] || p[*k] == o[*k] + edge).count() >= 2
}

/// The vertices on the edges of the region of edge `edge` at `o`, each once: each edge
/// without its ends, then the eight corners.
fn edge_vertices(o: [i64; 3], edge: i64) -> Vec<[i64; 3]> {
    let mut out = Vec::new();
    for axis in 0..3 {
        let (u, w) = ((axis + 1) % 3, (axis + 2) % 3);
        for du in [0, edge] {
            for dw in [0, edge] {
                for along in 1..edge {
                    let mut p = o;
                    p[axis] += along;
                    p[u] += du;
                    p[w] += dw;
                    out.push(p);
                }
            }
        }
    }
    for corner in 0..8_usize {
        let at = |k: usize| if corner >> k & 1 == 1 { edge } else { 0 };
        out.push([o[0] + at(0), o[1] + at(1), o[2] + at(2)]);
    }
    out
}

/// The sum over the vertices on tile `n`'s edges that it is the first to hold, if it meets
/// the condition. The vertices are taken along each edge, so each voxel is found from the
/// regions of the last (ARCHITECTURE.md §4.4).
fn tile_vertices<T: Value>(
    t: &Topology,
    f: &Field<T>,
    n: TileNumber,
    meets: &impl Fn(T) -> bool,
    table: &[i8; 256],
) -> Result<i64, AnalysisError> {
    if !meets(f.tile(t, n)?) {
        return Ok(0);
    }
    let (level, origin) = t.tile(n)?;
    let edge = i64::from(level.edge());
    let o = origin.map(i64::from);
    let mut sum = 0_i64;
    let mut path = Path::default();
    'vertex: for p in edge_vertices(o, edge) {
        let mut pattern = 0_usize;
        let mut first = None;
        for bit in 0..8_usize {
            let step = |k: usize| i64::from(bit >> k & 1 == 1);
            let v = [p[0] - 1 + step(0), p[1] - 1 + step(1), p[2] - 1 + step(2)];
            let value = match coord(v).map(|c| t.locate_on(&mut path, c)) {
                Some(Location::Leaf(_)) => continue 'vertex,
                Some(Location::Tile(m, _)) => {
                    let value = f.tile(t, m)?;
                    if first.is_none() && meets(value) {
                        let (l, at) = t.tile(m)?;
                        if on_edge(at.map(i64::from), i64::from(l.edge()), p) {
                            first = Some(m);
                        }
                    }
                    value
                }
                Some(Location::Background) | None => f.background(),
            };
            pattern |= usize::from(meets(value)) << bit;
        }
        if first == Some(n) {
            sum += i64::from(table[pattern]);
        }
    }
    Ok(sum)
}
