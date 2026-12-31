//! The repair of a Dual Contouring mesh (ARCHITECTURE.md §8.5, ADR-0064), in lattice
//! indices.
//!
//! Each quad is split on the diagonal whose two triangles' unit normals agree better, a
//! split with a triangle of no area scoring least. Up to `MAX_PASSES` passes then find the
//! triangles with no area and the pairs that cross, by binning the triangles' boxes in cubes
//! of two voxels and testing each pair once, in the lowest cube both boxes share. On levels
//! the cubes are two voxels of a triangle's own level wide, a pair of two levels tested in
//! the coarser's, so that a fine region does not crowd a coarse cube; which pairs are found
//! does not depend on the cubes. Each vertex of one is moved halfway to its cell's mass
//! point, and onto it in the last pass.
//! The passes are bounded and leave the mesh as it stands, crossings left or not, as §8.5
//! promises (CODING.md Rule 16's exception).

use colino::distance::{cross, dot, length, sub};
use colino::mesh::Mesh;

/// Maximum relaxation passes before snapping any remaining bad vertex to its mass point.
const MAX_PASSES: usize = 8;
/// Triangle area below which a triangle is treated as degenerate.
const DEGEN_AREA: f64 = 1e-18;
/// Tolerance for segment-triangle and plane-side intersection tests.
const INTERSECT_EPS: f64 = 1e-11;
/// Tolerance for 2D coplanar overlap predicates.
const COPLANAR_EPS: f64 = 1e-12;
/// Minimum normal length considered non-degenerate.
const MIN_NORMAL: f64 = 1e-18;
/// Determinant cutoff for parallel ray-plane tests.
const DET_EPS: f64 = 1e-15;

/// The cubes the triangles' boxes are binned in, per voxel: cubes of two voxels.
const CUBES_PER_VOXEL: f64 = 0.5;
/// The most levels down the cubes are halved with the voxels: beyond them `INTERSECT_EPS`,
/// not the triangles, would come to fill the cubes.
const MAX_HALVINGS: u32 = 20;

/// A triangle's edges, as its corners' indices.
const EDGES: [(usize, usize); 3] = [(0, 1), (1, 2), (2, 0)];

/// The mesh of the cells' `vertices` and `quads`, each quad split on its better diagonal and
/// each vertex of a triangle with no area or of two that cross moved towards its cell's
/// `mass` point; each quad's two triangles together, in the quads' order. A quad whose last
/// two corners are one is a triangle, and gives one. `sizes` are the quads' cells' levels, the
/// coarsest of each, its voxels halved so many times; empty, all are on level 0.
pub(crate) fn repaired(
    mut vertices: Vec<[f64; 3]>,
    mass: &[[f64; 3]],
    quads: &[[u32; 4]],
    sizes: &[u32],
) -> Mesh {
    let sizes: Vec<u32> = quads
        .iter()
        .zip(sizes)
        .flat_map(|(q, &s)| std::iter::repeat_n(s.min(MAX_HALVINGS), triangles_of(q)))
        .collect();
    let mut bad = vec![false; vertices.len()];
    for pass in 0..MAX_PASSES {
        let triangles = quads_to_tris(&vertices, quads);
        let mesh = Mesh::new(vertices, triangles);
        bad.fill(false);
        if !mark_defects(&mesh, &sizes, &mut bad) {
            return mesh;
        }
        vertices = mesh.vertices;
        relax_marked(&mut vertices, mass, &bad, pass + 1 == MAX_PASSES);
    }
    let triangles = quads_to_tris(&vertices, quads);
    Mesh::new(vertices, triangles)
}

/// The mesh of the cells' `vertices`, none moved, and `quads`, each split on the diagonal
/// from its first corner; each quad's two triangles together, in the quads' order, or its one
/// where its last two corners are one.
pub(crate) fn unrepaired(vertices: Vec<[f64; 3]>, quads: &[[u32; 4]]) -> Mesh {
    let split =
        |&[a, b, c, d]: &[u32; 4]| std::iter::once([a, b, c]).chain((c != d).then_some([a, c, d]));
    Mesh::new(vertices, quads.iter().flat_map(split).collect())
}

/// How many triangles a quad gives: one where its last two corners are one.
pub(crate) fn triangles_of(quad: &[u32; 4]) -> usize {
    let [_, _, c, d] = quad;
    if c == d { 1 } else { 2 }
}

/// Moves every vertex marked in `bad` halfway toward `mass`, or straight to `mass` if `snap`.
fn relax_marked(vertices: &mut [[f64; 3]], mass: &[[f64; 3]], bad: &[bool], snap: bool) {
    for ((v, &m), &is_bad) in vertices.iter_mut().zip(mass).zip(bad) {
        if is_bad {
            *v = if snap { m } else { [0, 1, 2].map(|k| 0.5 * v[k] + 0.5 * m[k]) };
        }
    }
}

/// Splits each quad along the diagonal whose two triangles have better normal alignment.
fn quads_to_tris(verts: &[[f64; 3]], quads: &[[u32; 4]]) -> Vec<[u32; 3]> {
    let mut tris = Vec::with_capacity(quads.len().saturating_mul(2));
    for &[q0, q1, q2, q3] in quads {
        if q2 == q3 {
            tris.push([q0, q1, q2]);
            continue;
        }
        let sa = split_score(verts, [q0, q1, q2], [q0, q2, q3]);
        let sb = split_score(verts, [q0, q1, q3], [q1, q2, q3]);
        if sb > sa {
            tris.push([q0, q1, q3]);
            tris.push([q1, q2, q3]);
        } else {
            tris.push([q0, q1, q2]);
            tris.push([q0, q2, q3]);
        }
    }
    tris
}

/// Unit-normal dot product of two triangles sharing a quad diagonal, or `-2.0` if degenerate.
fn split_score(v: &[[f64; 3]], t1: [u32; 3], t2: [u32; 3]) -> f64 {
    let n1 = tri_normal(v, t1);
    let n2 = tri_normal(v, t2);
    let (l1, l2) = (length(n1), length(n2));
    if l1 < MIN_NORMAL || l2 < MIN_NORMAL {
        return -2.0;
    }
    dot(n1, n2) / (l1 * l2)
}

/// Unnormalized cross-product normal of `t`.
fn tri_normal(v: &[[f64; 3]], t: [u32; 3]) -> [f64; 3] {
    let (a, b, c) = (v[t[0] as usize], v[t[1] as usize], v[t[2] as usize]);
    cross(sub(b, a), sub(c, a))
}

/// A triangle's padded box, and the least of the cubes it meets.
struct BoxEntry {
    lo: [f64; 3],
    hi: [f64; 3],
    c_lo: [i32; 3],
}

/// Marks every vertex belonging to a degenerate or self-intersecting triangle in `bad`.
/// Returns `true` if at least one defect was found. `sizes` are the triangles' levels, all 0
/// when empty.
fn mark_defects(mesh: &Mesh, sizes: &[u32], bad: &mut [bool]) -> bool {
    let mut found = false;
    for &tri in &mesh.triangles {
        if 0.5 * length(tri_normal(&mesh.vertices, tri)) < DEGEN_AREA {
            mark_tri(bad, tri);
            found = true;
        }
    }
    let mut levels = sizes.to_vec();
    levels.sort_unstable();
    levels.dedup();
    if levels.is_empty() {
        levels.push(0);
    }
    for size in levels {
        found |= mark_crossing(mesh, sizes, size, bad);
    }
    found
}

/// Marks the vertices of each two triangles that cross, one of level `size` and the other of
/// it or finer, by cubes of two of that level's voxels.
fn mark_crossing(mesh: &Mesh, sizes: &[u32], size: u32, bad: &mut [bool]) -> bool {
    let cubes = (0..size).fold(CUBES_PER_VOXEL, |c, _| 2.0 * c);
    let of = |ti: usize| sizes.get(ti).copied().unwrap_or(0);
    let mut boxes = Vec::with_capacity(mesh.triangles.len());
    let mut entries: Vec<([i32; 3], usize)> = Vec::with_capacity(mesh.triangles.len() * 2);
    let mut finer = Vec::new();
    for (ti, &tri) in mesh.triangles.iter().enumerate() {
        let (b, c_hi) = tri_box(&mesh.vertices, tri, cubes);
        if of(ti) == size {
            push_cells(&mut entries, b.c_lo, c_hi, ti);
        } else if of(ti) > size {
            push_cells(&mut finer, b.c_lo, c_hi, ti);
        }
        boxes.push(b);
    }
    entries.sort_unstable();
    if !finer.is_empty() {
        // Only where a triangle of this level lies too.
        let held = |cell: [i32; 3]| entries.binary_search_by(|e| e.0.cmp(&cell)).is_ok();
        finer.retain(|&(cell, _)| held(cell));
        entries.append(&mut finer);
        entries.sort_unstable();
    }
    let mut found = false;
    for bucket in entries.chunk_by(|a, b| a.0 == b.0) {
        let mine = |ti| of(ti) == size;
        found |= scan_bucket(mesh, &boxes, bucket, &mine, bad);
    }
    found
}

/// Computes `tri`'s padded AABB and spatial-grid min/max cells, `cubes` of them a voxel.
fn tri_box(verts: &[[f64; 3]], tri: [u32; 3], cubes: f64) -> (BoxEntry, [i32; 3]) {
    let (a, b, c) = (verts[tri[0] as usize], verts[tri[1] as usize], verts[tri[2] as usize]);
    let lo = [
        a[0].min(b[0]).min(c[0]) - INTERSECT_EPS,
        a[1].min(b[1]).min(c[1]) - INTERSECT_EPS,
        a[2].min(b[2]).min(c[2]) - INTERSECT_EPS,
    ];
    let hi = [
        a[0].max(b[0]).max(c[0]) + INTERSECT_EPS,
        a[1].max(b[1]).max(c[1]) + INTERSECT_EPS,
        a[2].max(b[2]).max(c[2]) + INTERSECT_EPS,
    ];
    let c_lo = lo.map(|x| cell_coord(x * cubes));
    let c_hi = hi.map(|x| cell_coord(x * cubes));
    (BoxEntry { lo, hi, c_lo }, c_hi)
}

/// Converts a scaled coordinate to a grid cell index, saturating on overflow.
#[expect(clippy::cast_possible_truncation, reason = "clamped to i32 range before cast")]
fn cell_coord(x: f64) -> i32 {
    x.floor().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// Appends `(cell, ti)` for every cell in `[c_lo, c_hi]`.
fn push_cells(entries: &mut Vec<([i32; 3], usize)>, c_lo: [i32; 3], c_hi: [i32; 3], ti: usize) {
    // A triangle joins vertices of cells about one edge, each within its cell or at its
    // mass point: its box spans at most two voxels of its coarsest cell's level and its
    // padding, three cubes.
    debug_assert!(
        (0..3).all(|a| i64::from(c_hi[a]) - i64::from(c_lo[a]) <= 2),
        "a triangle spans at most three cubes"
    );
    for cz in c_lo[2]..=c_hi[2] {
        for cy in c_lo[1]..=c_hi[1] {
            for cx in c_lo[0]..=c_hi[0] {
                entries.push(([cx, cy, cz], ti));
            }
        }
    }
}

/// Tests all triangle pairs in `bucket`, one of them `mine`, whose canonical overlap cell is
/// the bucket's.
fn scan_bucket(
    mesh: &Mesh,
    boxes: &[BoxEntry],
    bucket: &[([i32; 3], usize)],
    mine: &impl Fn(usize) -> bool,
    bad: &mut [bool],
) -> bool {
    let mut found = false;
    for (a, &(cell, ti)) in bucket.iter().enumerate() {
        let (bi, own) = (&boxes[ti], mine(ti));
        for &(_, tj) in &bucket[a + 1..] {
            let bj = &boxes[tj];
            if !is_canonical_overlap(cell, bi, bj) || !(own || mine(tj)) {
                continue;
            }
            if pair_intersects(mesh, mesh.triangles[ti], mesh.triangles[tj]) {
                mark_tri(bad, mesh.triangles[ti]);
                mark_tri(bad, mesh.triangles[tj]);
                found = true;
            }
        }
    }
    found
}

/// Whether `bi` and `bj` overlap and `cell` is their unique canonical cell `max(c_lo_i, c_lo_j)`.
fn is_canonical_overlap(cell: [i32; 3], bi: &BoxEntry, bj: &BoxEntry) -> bool {
    cell[0] == bi.c_lo[0].max(bj.c_lo[0])
        && cell[1] == bi.c_lo[1].max(bj.c_lo[1])
        && cell[2] == bi.c_lo[2].max(bj.c_lo[2])
        && bi.hi[0] >= bj.lo[0]
        && bj.hi[0] >= bi.lo[0]
        && bi.hi[1] >= bj.lo[1]
        && bj.hi[1] >= bi.lo[1]
        && bi.hi[2] >= bj.lo[2]
        && bj.hi[2] >= bi.lo[2]
}

/// Marks all three vertices of `tri` in `bad`.
fn mark_tri(bad: &mut [bool], tri: [u32; 3]) {
    for u in tri {
        bad[u as usize] = true;
    }
}

/// Whether triangles `ta` and `tb` intersect improperly (0, 1, 2 or 3 shared vertices).
fn pair_intersects(mesh: &Mesh, ta: [u32; 3], tb: [u32; 3]) -> bool {
    let mut shared = [0_u32; 3];
    let mut count = 0_usize;
    for u in ta {
        if tb.contains(&u) {
            shared[count] = u;
            count += 1;
        }
    }
    let pa = ta.map(|i| mesh.vertices[i as usize]);
    let pb = tb.map(|i| mesh.vertices[i as usize]);
    match count {
        0 => tris_disjoint_intersect(pa, pb),
        1 => shared_vertex_pierces(mesh, ta, tb, shared[0], pa, pb),
        2 => folded_edge(pa, pb),
        _ => true,
    }
}

/// Whether either opposite edge of two 1-shared-vertex triangles pierces the other triangle.
fn shared_vertex_pierces(
    mesh: &Mesh,
    ta: [u32; 3],
    tb: [u32; 3],
    s: u32,
    pa: [[f64; 3]; 3],
    pb: [[f64; 3]; 3],
) -> bool {
    let (a0, a1) = other_two(mesh, ta, s);
    let (b0, b1) = other_two(mesh, tb, s);
    seg_tri_intersect(a0, a1, pb, true) || seg_tri_intersect(b0, b1, pa, true)
}

/// The two vertices of `t` other than `s`.
fn other_two(mesh: &Mesh, t: [u32; 3], s: u32) -> ([f64; 3], [f64; 3]) {
    let mut others = t.into_iter().filter(|u| *u != s).map(|u| mesh.vertices[u as usize]);
    (others.next().unwrap_or_default(), others.next().unwrap_or_default())
}

/// Whether two edge-sharing triangles fold coplanarly back on top of each other.
fn folded_edge(pa: [[f64; 3]; 3], pb: [[f64; 3]; 3]) -> bool {
    let na = cross(sub(pa[1], pa[0]), sub(pa[2], pa[0]));
    let nb = cross(sub(pb[1], pb[0]), sub(pb[2], pb[0]));
    let (la, lb) = (length(na), length(nb));
    la > MIN_NORMAL && lb > MIN_NORMAL && dot(na, nb) / (la * lb) < -1.0 + COPLANAR_EPS
}

/// Whether two vertex-disjoint triangles `a` and `b` intersect (including coplanar overlap).
fn tris_disjoint_intersect(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> bool {
    let na = cross(sub(a[1], a[0]), sub(a[2], a[0]));
    let nb = cross(sub(b[1], b[0]), sub(b[2], b[0]));
    let (lna, lnb) = (length(na), length(nb));
    if lna < MIN_NORMAL || lnb < MIN_NORMAL {
        return false;
    }
    let da = [0, 1, 2].map(|i| dot(na, sub(b[i], a[0])) / lna);
    if same_side(da) {
        return false;
    }
    let db = [0, 1, 2].map(|i| dot(nb, sub(a[i], b[0])) / lnb);
    if same_side(db) {
        return false;
    }
    if da.iter().all(|&d| d.abs() <= INTERSECT_EPS) {
        return coplanar_tris_overlap(a, b, na);
    }
    EDGES.iter().any(|&(i, j)| {
        seg_tri_intersect(a[i], a[j], b, false) || seg_tri_intersect(b[i], b[j], a, false)
    })
}

/// Whether all three signed plane distances lie strictly on the same side of zero.
fn same_side(d: [f64; 3]) -> bool {
    (d[0] > INTERSECT_EPS && d[1] > INTERSECT_EPS && d[2] > INTERSECT_EPS)
        || (d[0] < -INTERSECT_EPS && d[1] < -INTERSECT_EPS && d[2] < -INTERSECT_EPS)
}

/// Möller-Trumbore segment-triangle intersection test.
fn seg_tri_intersect(p0: [f64; 3], p1: [f64; 3], tri: [[f64; 3]; 3], strict: bool) -> bool {
    let d = sub(p1, p0);
    let e1 = sub(tri[1], tri[0]);
    let e2 = sub(tri[2], tri[0]);
    let h = cross(d, e2);
    let det = dot(e1, h);
    if det.abs() < DET_EPS {
        return false;
    }
    let inv_det = 1.0 / det;
    let s = sub(p0, tri[0]);
    let u = inv_det * dot(s, h);
    let (lo, hi) = if strict {
        (INTERSECT_EPS, 1.0 - INTERSECT_EPS)
    } else {
        (-INTERSECT_EPS, 1.0 + INTERSECT_EPS)
    };
    if u < lo || u > hi {
        return false;
    }
    let q = cross(s, e1);
    let v = inv_det * dot(d, q);
    if v < lo || u + v > hi {
        return false;
    }
    let t = inv_det * dot(e2, q);
    if strict {
        t > INTERSECT_EPS && t < 1.0 - INTERSECT_EPS
    } else {
        (-INTERSECT_EPS..=1.0 + INTERSECT_EPS).contains(&t)
    }
}

/// 2D signed area predicate for coplanar overlap tests.
fn orient2d(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Whether two 2D segments cross properly in their interiors.
fn seg2d_proper_intersect(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let (o1, o2) = (orient2d(a, b, c), orient2d(a, b, d));
    let (o3, o4) = (orient2d(c, d, a), orient2d(c, d, b));
    ((o1 > COPLANAR_EPS && o2 < -COPLANAR_EPS) || (o1 < -COPLANAR_EPS && o2 > COPLANAR_EPS))
        && ((o3 > COPLANAR_EPS && o4 < -COPLANAR_EPS) || (o3 < -COPLANAR_EPS && o4 > COPLANAR_EPS))
}

/// Whether `p` lies strictly inside 2D triangle `(a, b, c)`.
fn point_in_tri2d(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let (o1, o2, o3) = (orient2d(a, b, p), orient2d(b, c, p), orient2d(c, a, p));
    (o1 > COPLANAR_EPS && o2 > COPLANAR_EPS && o3 > COPLANAR_EPS)
        || (o1 < -COPLANAR_EPS && o2 < -COPLANAR_EPS && o3 < -COPLANAR_EPS)
}

/// Whether two coplanar triangles overlap when projected onto the dominant plane of `n`.
fn coplanar_tris_overlap(a: [[f64; 3]; 3], b: [[f64; 3]; 3], n: [f64; 3]) -> bool {
    let (ax, ay, az) = (n[0].abs(), n[1].abs(), n[2].abs());
    let proj = |p: [f64; 3]| -> [f64; 2] {
        if ax >= ay && ax >= az {
            [p[1], p[2]]
        } else if ay >= az {
            [p[0], p[2]]
        } else {
            [p[0], p[1]]
        }
    };
    let a2 = a.map(proj);
    let b2 = b.map(proj);
    let crossed = EDGES.iter().any(|&(i, j)| {
        EDGES.iter().any(|&(k, l)| seg2d_proper_intersect(a2[i], a2[j], b2[k], b2[l]))
    });
    crossed
        || b2.iter().any(|&p| point_in_tri2d(p, a2[0], a2[1], a2[2]))
        || a2.iter().any(|&p| point_in_tri2d(p, b2[0], b2[1], b2[2]))
}

#[cfg(test)]
mod tests;
