//! The repair of a Dual Contouring mesh (ARCHITECTURE.md §8.5, ADR-0064), in lattice
//! indices.
//!
//! Each quad is split on the diagonal whose two triangles' unit normals agree better, a
//! split with a triangle of no area scoring least. Up to `MAX_PASSES` passes then find the
//! triangles with no area and the pairs that cross, by binning the triangles' boxes in cubes
//! of two voxels and testing each pair once, in the lowest cube both boxes share; each
//! vertex of one is moved halfway to its cell's mass point, and onto it in the last pass.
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

/// A triangle's edges, as its corners' indices.
const EDGES: [(usize, usize); 3] = [(0, 1), (1, 2), (2, 0)];

/// The mesh of the cells' `vertices` and `quads`, each quad split on its better diagonal and
/// each vertex of a triangle with no area or of two that cross moved towards its cell's
/// `mass` point.
pub(crate) fn repaired(mut vertices: Vec<[f64; 3]>, mass: &[[f64; 3]], quads: &[[u32; 4]]) -> Mesh {
    let mut bad = vec![false; vertices.len()];
    for pass in 0..MAX_PASSES {
        let triangles = quads_to_tris(&vertices, quads);
        let mesh = Mesh::new(vertices, triangles);
        bad.fill(false);
        if !mark_defects(&mesh, &mut bad) {
            return mesh;
        }
        vertices = mesh.vertices;
        relax_marked(&mut vertices, mass, &bad, pass + 1 == MAX_PASSES);
    }
    let triangles = quads_to_tris(&vertices, quads);
    Mesh::new(vertices, triangles)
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

/// Triangle AABB and its integer spatial-grid bounds.
struct BoxEntry {
    lo: [f64; 3],
    hi: [f64; 3],
    c_lo: [i32; 3],
}

/// Marks every vertex belonging to a degenerate or self-intersecting triangle in `bad`.
/// Returns `true` if at least one defect was found.
fn mark_defects(mesh: &Mesh, bad: &mut [bool]) -> bool {
    let mut boxes = Vec::with_capacity(mesh.triangles.len());
    let mut entries: Vec<([i32; 3], usize)> = Vec::with_capacity(mesh.triangles.len() * 2);
    let mut found = false;
    for (ti, &tri) in mesh.triangles.iter().enumerate() {
        if 0.5 * length(tri_normal(&mesh.vertices, tri)) < DEGEN_AREA {
            mark_tri(bad, tri);
            found = true;
        }
        let (b, c_hi) = tri_box(&mesh.vertices, tri);
        push_cells(&mut entries, b.c_lo, c_hi, ti);
        boxes.push(b);
    }
    entries.sort_unstable();
    scan_sorted_cells(mesh, &boxes, &entries, bad) || found
}

/// Computes `tri`'s padded AABB and spatial-grid min/max cells.
fn tri_box(verts: &[[f64; 3]], tri: [u32; 3]) -> (BoxEntry, [i32; 3]) {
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
    let c_lo = lo.map(|x| cell_coord(x * CUBES_PER_VOXEL));
    let c_hi = hi.map(|x| cell_coord(x * CUBES_PER_VOXEL));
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
    // mass point: its box spans at most two voxels and its padding, three cubes.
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

/// Scans contiguous cell buckets in `entries`, testing each overlapping pair at its canonical cell.
fn scan_sorted_cells(
    mesh: &Mesh,
    boxes: &[BoxEntry],
    entries: &[([i32; 3], usize)],
    bad: &mut [bool],
) -> bool {
    let mut found = false;
    for bucket in entries.chunk_by(|a, b| a.0 == b.0) {
        if let Some(&(cell, _)) = bucket.first()
            && scan_bucket(mesh, boxes, cell, bucket, bad)
        {
            found = true;
        }
    }
    found
}

/// Tests all triangle pairs in `bucket` whose canonical overlap cell equals `cell`.
fn scan_bucket(
    mesh: &Mesh,
    boxes: &[BoxEntry],
    cell: [i32; 3],
    bucket: &[([i32; 3], usize)],
    bad: &mut [bool],
) -> bool {
    let mut found = false;
    for (a, &(_, ti)) in bucket.iter().enumerate() {
        let bi = &boxes[ti];
        for &(_, tj) in &bucket[a + 1..] {
            let bj = &boxes[tj];
            if !is_canonical_overlap(cell, bi, bj) {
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
mod tests {
    #![expect(
        clippy::float_cmp,
        reason = "the predicates are held at their tolerances' exact values"
    )]

    use super::*;

    const E: f64 = INTERSECT_EPS;
    const C: f64 = COPLANAR_EPS;

    /// A triangle in z = 0 and one across it, whose edge alone pierces the first.
    fn pierced() -> ([[f64; 3]; 3], [[f64; 3]; 3]) {
        let a = [[-1.0, -1.0, 0.0], [3.0, -1.0, 0.0], [-1.0, 3.0, 0.0]];
        let b = [[0.5, 0.0, -1.0], [0.5, 1.0, -1.0], [0.5, 0.5, 1.0]];
        (a, b)
    }

    /// A mesh of `triangles`' corners, each its own vertices.
    fn mesh_of(triangles: &[[[f64; 3]; 3]]) -> Mesh {
        let vertices = triangles.iter().flatten().copied().collect();
        let n = u32::try_from(triangles.len()).unwrap();
        Mesh::new(vertices, (0..n).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]).collect())
    }

    #[test]
    fn three_distances_lie_on_one_side_beyond_the_tolerance() {
        let values = [-1.0, -E, 0.0, E, 1.0];
        for a in values {
            for b in values {
                for c in values {
                    let d = [a, b, c];
                    let want = d.iter().all(|x| *x == 1.0) || d.iter().all(|x| *x == -1.0);
                    assert_eq!(same_side(d), want, "{d:?}");
                }
            }
        }
    }

    #[test]
    fn orient2d_is_twice_the_signed_area() {
        assert_eq!(orient2d([1.0, 2.0], [4.0, 3.0], [2.0, 7.0]), 14.0);
        assert_eq!(orient2d([1.0, 2.0], [2.0, 7.0], [4.0, 3.0]), -14.0);
    }

    /// The unit segment along x and a segment at x = 0.5 from `yc` to `yd`: they cross
    /// properly only where its ends lie beyond the tolerance on either side, each way round.
    #[test]
    fn segments_cross_properly_beyond_the_tolerance() {
        let ys = [-1.0, -C, 0.0, C, 1.0];
        for yc in ys {
            for yd in ys {
                let (a, b, c, d) = ([0.0, 0.0], [1.0, 0.0], [0.5, yc], [0.5, yd]);
                let want = (yc == 1.0 && yd == -1.0) || (yc == -1.0 && yd == 1.0);
                assert_eq!(seg2d_proper_intersect(a, b, c, d), want, "{yc} {yd}");
                assert_eq!(seg2d_proper_intersect(c, d, a, b), want, "{yc} {yd} swapped");
            }
        }
    }

    /// A point lies strictly inside the unit right triangle only beyond the tolerance from
    /// each side, whichever corner comes first and whichever way it winds.
    #[test]
    fn a_point_lies_inside_beyond_the_tolerance() {
        let (a, b, c) = ([0.0, 0.0], [1.0, 0.0], [0.0, 1.0]);
        let places = [-1.0, -C, 0.0, C, 0.25];
        for x in places {
            for y in places {
                let p = [x, y];
                let want = x == 0.25 && y == 0.25;
                for (u, v, w) in [(a, b, c), (b, c, a), (c, a, b)] {
                    assert_eq!(point_in_tri2d(p, u, v, w), want, "{p:?}");
                    assert_eq!(point_in_tri2d(p, u, w, v), want, "{p:?} reversed");
                }
            }
        }
    }

    /// `p` turned so that its third coordinate lies along axis `k`.
    fn along(k: usize, p: [f64; 3]) -> [f64; 3] {
        match k {
            0 => [p[2], p[0], p[1]],
            1 => [p[1], p[2], p[0]],
            _ => p,
        }
    }

    /// Two coplanar triangles overlap where their edges cross, no corner of either inside
    /// the other, or where one lies inside the other, in a plane across each axis.
    #[test]
    fn coplanar_triangles_overlap_in_their_plane() {
        let star = [[0.0, 0.0, 0.0], [6.0, 0.0, 0.0], [3.0, 5.0, 0.0]];
        let crossed = [[0.0, 3.5, 0.0], [6.0, 3.5, 0.0], [3.0, -1.5, 0.0]];
        let inner = [[2.0, 1.0, 0.0], [4.0, 1.0, 0.0], [3.0, 2.0, 0.0]];
        let apart = star.map(|p| [p[0] + 10.0, p[1], p[2]]);
        for k in 0..3 {
            let t = |tri: [[f64; 3]; 3]| tri.map(|p| along(k, p));
            let mut n = [0.0; 3];
            n[k] = 1.0;
            assert!(coplanar_tris_overlap(t(star), t(crossed), n), "{k}");
            assert!(coplanar_tris_overlap(t(star), t(inner), n), "{k}");
            assert!(coplanar_tris_overlap(t(inner), t(star), n), "{k}");
            assert!(!coplanar_tris_overlap(t(star), t(apart), n), "{k}");
        }
    }

    /// A segment from (x, y, −0.5) up by 1 meets the unit right triangle in z = 0 at
    /// barycentric (x, y) and halfway along: within [lo, hi] each, and their sum at most
    /// hi, lo and hi the tolerance inside the edges when strict and outside otherwise.
    #[test]
    fn a_segment_meets_a_triangle_within_its_barycentric_tolerance() {
        let tri = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let places = [-1.0, -E, 0.0, E, 0.3, 1.0 - E, 1.0, 1.0 + E, 2.0];
        for x in places {
            for y in places {
                for strict in [false, true] {
                    let (lo, hi) = if strict { (E, 1.0 - E) } else { (-E, 1.0 + E) };
                    let want = lo <= x && x <= hi && lo <= y && x + y <= hi;
                    let met = seg_tri_intersect([x, y, -0.5], [x, y, 0.5], tri, strict);
                    assert_eq!(met, want, "{x} {y} {strict}");
                }
            }
        }
    }

    /// A segment up by 1 from z = −t meets the triangle at t along it: strictly inside the
    /// tolerance from its ends when strict, within it outside them otherwise.
    #[test]
    fn a_segment_meets_a_triangle_within_its_length_tolerance() {
        let tri = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        for t in [-0.5, -E, 0.0, E, 0.5, 1.0 - E, 1.0, 1.0 + E, 1.5] {
            let (p0, p1) = ([0.3, 0.3, -t], [0.3, 0.3, 1.0 - t]);
            assert_eq!(p1[2] - p0[2], 1.0, "{t}");
            for strict in [false, true] {
                let want = if strict { E < t && t < 1.0 - E } else { (-E..=1.0 + E).contains(&t) };
                assert_eq!(seg_tri_intersect(p0, p1, tri, strict), want, "{t} {strict}");
            }
        }
    }

    /// A segment nearly parallel to the triangle is refused below the determinant's cutoff
    /// and kept at it, its crossing inside the triangle either way.
    #[test]
    fn a_nearly_parallel_segment_is_refused_below_the_cutoff() {
        let tri = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        for (rise, want) in [(DET_EPS, true), (0.1 * DET_EPS, false)] {
            let z = 0.5 * rise;
            assert!(seg_tri_intersect([0.2, 0.2, -z], [1.2, 0.2, z], tri, false) == want, "{rise}");
        }
    }

    #[test]
    fn vertex_disjoint_triangles_cross_where_an_edge_pierces() {
        let (a, b) = pierced();
        assert!(tris_disjoint_intersect(a, b));
        assert!(tris_disjoint_intersect(b, a));
        let lifted = b.map(|p| [p[0], p[1], p[2] + 5.0]);
        assert!(!tris_disjoint_intersect(a, lifted));
        // Coplanar and overlapping.
        let shifted = a.map(|p| [p[0] + 0.5, p[1] + 0.5, p[2]]);
        assert!(tris_disjoint_intersect(a, shifted));
    }

    /// A small triangle and a long one whose lowest corner lies 10⁻¹⁰ above its plane, its
    /// edge from there reaching the plane within the segment's tolerance: apart, each way
    /// round, as their planes' distances, divided by the normals' lengths, say.
    #[test]
    fn triangles_apart_by_their_planes_distance_do_not_cross() {
        let small = [[0.0, 0.0, 0.0], [0.1, 0.0, 0.0], [0.0, 0.1, 0.0]];
        let long = [[0.02, 0.02, 1e-10], [0.02, 0.02, 20.0], [-5.0, -5.0, 20.0]];
        assert!(!tris_disjoint_intersect(small, long));
        assert!(!tris_disjoint_intersect(long, small));
    }

    /// A triangle of no area crosses nothing, though its segment pierces; one whose normal
    /// is as long as the least kept does.
    #[test]
    fn a_triangle_of_no_area_crosses_nothing() {
        let (_, b) = pierced();
        let flat = [[-1.0, -1.0, 0.0], [3.0, -1.0, 0.0], [-1.0, 3.0, 0.0]];
        let segment = [[0.5, 0.5, -1.0], [0.5, 0.5, 1.0], [0.5, 0.5, 0.0]];
        assert!(!tris_disjoint_intersect(segment, flat));
        assert!(!tris_disjoint_intersect(flat, segment));
        let thin = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, MIN_NORMAL, 0.0]];
        let across = [[0.5, -1.0, -1.0], [0.5, 1.0, -1.0], [0.5, 0.0, 1.0]];
        assert_eq!(length(cross(sub(thin[1], thin[0]), sub(thin[2], thin[0]))), MIN_NORMAL);
        assert!(tris_disjoint_intersect(thin, across));
        assert!(tris_disjoint_intersect(across, thin));
        assert!(!tris_disjoint_intersect(segment, b.map(|p| [p[0] + 9.0, p[1], p[2]])));
    }

    /// Two triangles sharing an edge fold where their normals turn back within the
    /// tolerance: flat on each other, not at a right angle, nor where either has a normal
    /// no longer than the least kept, nor at the tolerance itself.
    #[test]
    fn an_edge_folds_where_its_triangles_turn_back() {
        let (p, q) = ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        let a = [p, q, [0.0, 0.5, 0.0]];
        let folded = [q, p, [0.5, 0.5, 0.0]];
        assert!(folded_edge(a, folded));
        assert!(folded_edge(folded, a));
        assert!(!folded_edge(a, [q, p, [0.5, 0.0, 0.5]]));
        let thin = [p, q, [0.0, MIN_NORMAL, 0.0]];
        assert!(!folded_edge(thin, folded));
        assert!(!folded_edge(folded, thin));
        // Corners moved until the cosine is the tolerance's exactly.
        let cosine = |a: [[f64; 3]; 3], b: [[f64; 3]; 3]| {
            let na = cross(sub(a[1], a[0]), sub(a[2], a[0]));
            let nb = cross(sub(b[1], b[0]), sub(b[2], b[0]));
            dot(na, nb) / (length(na) * length(nb))
        };
        let edge = (1..40_u32)
            .flat_map(|j| (0..40_000_u32).map(move |i| (j, i)))
            .map(|(j, i)| {
                let a = [p, q, [0.0, f64::from(j) * 0.05, 0.0]];
                let b = [q, p, [0.5, 0.5, 6.0e-7 + f64::from(i) * 5e-12]];
                (a, b)
            })
            .find(|(a, b)| cosine(*a, *b) == -1.0 + C);
        let (a, b) = edge.expect("corners whose cosine is the tolerance");
        assert!(!folded_edge(a, b));
    }

    #[test]
    fn the_two_other_corners_are_given_in_order() {
        let m = mesh_of(&[[[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [3.0, 0.0, 0.0]]]);
        let [x, y, z] = [[1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [3.0, 0.0, 0.0]];
        assert_eq!(other_two(&m, [0, 1, 2], 0), (y, z));
        assert_eq!(other_two(&m, [0, 1, 2], 1), (x, z));
        assert_eq!(other_two(&m, [0, 1, 2], 2), (x, y));
    }

    /// Two triangles sharing a corner cross where the edge opposite it in either pierces the
    /// other, whichever comes first.
    #[test]
    fn triangles_sharing_a_corner_cross_where_an_opposite_edge_pierces() {
        let o = [0.0, 0.0, 0.0];
        let vertices =
            vec![o, [2.0, 0.0, -1.0], [2.0, 0.0, 1.0], [4.0, -2.0, 0.0], [4.0, 2.0, 0.0]];
        let m = Mesh::new(vertices, vec![[0, 1, 2], [0, 3, 4]]);
        assert!(pair_intersects(&m, [0, 1, 2], [0, 3, 4]));
        assert!(pair_intersects(&m, [0, 3, 4], [0, 1, 2]));
        let m = Mesh::new(
            vec![o, [2.0, 0.0, 1.0], [2.0, 0.0, 3.0], [4.0, -2.0, 0.0], [4.0, 2.0, 0.0]],
            vec![],
        );
        assert!(!pair_intersects(&m, [0, 1, 2], [0, 3, 4]));
    }

    #[test]
    fn a_cell_is_the_floor_held_to_an_i32() {
        assert_eq!(cell_coord(-0.5), -1);
        assert_eq!(cell_coord(2.7), 2);
        assert_eq!(cell_coord(1e300), i32::MAX);
        assert_eq!(cell_coord(-1e300), i32::MIN);
    }

    /// A triangle's box is its corners' padded by the tolerance, and its cubes those of two
    /// voxels its corners lie in.
    #[test]
    fn a_triangles_box_is_padded_and_binned() {
        let v = [[0.5, -1.0, 3.0], [2.0, 0.25, -4.0], [1.0, 7.0, 0.0]];
        let (b, c_hi) = tri_box(&v, [0, 1, 2]);
        assert_eq!(b.lo, [0.5 - E, -1.0 - E, -4.0 - E]);
        assert_eq!(b.hi, [2.0 + E, 7.0 + E, 3.0 + E]);
        assert_eq!(b.c_lo, [0, -1, -3]);
        assert_eq!(c_hi, [1, 3, 1]);
    }

    /// Two boxes are tested in the cube of their lowest corners' greatest, where they overlap
    /// or touch along every axis.
    #[test]
    fn a_pair_is_tested_once_where_its_boxes_overlap() {
        let entry = |lo: f64, hi: f64, c_lo: [i32; 3]| BoxEntry { lo: [lo; 3], hi: [hi; 3], c_lo };
        let (bi, bj) = (entry(0.0, 1.0, [0; 3]), entry(0.5, 2.0, [0; 3]));
        assert!(is_canonical_overlap([0; 3], &bi, &bj));
        for k in 0..3 {
            let mut cell = [0; 3];
            cell[k] = 1;
            assert!(!is_canonical_overlap(cell, &bi, &bj), "{cell:?}");
            for (lo, want) in [(1.5, false), (1.0, true)] {
                let mut far = entry(0.5, 2.0, [0; 3]);
                far.lo[k] = lo;
                assert_eq!(is_canonical_overlap([0; 3], &bi, &far), want, "{k} {lo}");
                assert_eq!(is_canonical_overlap([0; 3], &far, &bi), want, "{k} {lo}");
            }
            let mut c_lo = [0; 3];
            c_lo[k] = 1;
            let higher = entry(0.5, 2.0, c_lo);
            assert!(is_canonical_overlap(c_lo, &bi, &higher), "{k}");
            assert!(!is_canonical_overlap([0; 3], &higher, &bi), "{k}");
        }
    }

    /// The defects found: a triangle of no area, one of exactly the least area kept not, and
    /// a crossing pair, within one cube or across several, not a pair whose boxes alone
    /// overlap; each marks its corners.
    #[test]
    fn defects_mark_their_corners() {
        let flat = mesh_of(&[[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]]);
        let mut bad = vec![false; 3];
        assert!(mark_defects(&flat, &mut bad));
        assert_eq!(bad, [true; 3]);
        let least = mesh_of(&[[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0 * DEGEN_AREA, 0.0]]]);
        let mut bad = vec![false; 3];
        assert!(!mark_defects(&least, &mut bad));
        assert_eq!(bad, [false; 3]);
        let (a, b) = pierced();
        let mut bad = vec![false; 6];
        assert!(mark_defects(&mesh_of(&[a, b]), &mut bad));
        assert_eq!(bad, [true; 6]);
        // Within one cube, tested there.
        let small = |t: [[f64; 3]; 3]| t.map(|p| p.map(|x| 0.1 * x + 0.5));
        let mut bad = vec![false; 6];
        assert!(mark_defects(&mesh_of(&[small(a), small(b)]), &mut bad));
        assert_eq!(bad, [true; 6]);
        // Boxes overlapping, triangles apart.
        let beside = [[2.5, 2.0, -1.0], [2.5, 3.0, -1.0], [2.5, 2.5, 1.0]];
        let mut bad = vec![false; 6];
        assert!(!mark_defects(&mesh_of(&[a, beside]), &mut bad));
        assert_eq!(bad, [false; 6]);
    }

    /// A split's score is the cosine between its triangles' normals, of any length, or −2
    /// where either has a normal shorter than the least kept.
    #[test]
    fn a_splits_score_is_its_normals_cosine() {
        let v =
            [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 3.0, 0.0], [0.0, 1.0, 0.0], [4.0, 0.0, 0.0]];
        assert_eq!(split_score(&v, [0, 1, 2], [0, 2, 3]), 1.0);
        assert_eq!(split_score(&v, [0, 1, 2], [0, 3, 2]), -1.0);
        assert_eq!(split_score(&v, [0, 1, 4], [0, 2, 3]), -2.0);
        assert_eq!(split_score(&v, [0, 2, 3], [0, 1, 4]), -2.0);
        let thin = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, MIN_NORMAL, 0.0], [1.0, 1.0, 0.0]];
        assert_eq!(split_score(&thin, [0, 1, 2], [0, 1, 3]), 1.0);
        assert_eq!(split_score(&thin, [0, 1, 3], [0, 1, 2]), 1.0);
    }

    /// A quad is split on its first diagonal unless the second's triangles agree better: a
    /// flat square on the first, and one whose first split has a triangle of no area on the
    /// second.
    #[test]
    fn a_quad_is_split_on_its_better_diagonal() {
        let square = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
        assert_eq!(quads_to_tris(&square, &[[0, 1, 2, 3]]), [[0, 1, 2], [0, 2, 3]]);
        let bent = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
        assert_eq!(quads_to_tris(&bent, &[[0, 1, 2, 3]]), [[0, 1, 3], [1, 2, 3]]);
    }

    /// A defect's corners move halfway to their mass points each pass, and onto them in the
    /// last: a flat quad over a square is mended in one, and one over a line never is.
    #[test]
    fn a_defects_corners_move_to_their_mass_points() {
        let flat = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [-1.0, 0.0, 0.0]];
        let square = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
        let mended = repaired(flat, &square, &[[0, 1, 2, 3]]);
        let halfway = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.5, 0.5, 0.0], [-0.5, 0.5, 0.0]];
        assert_eq!(mended.vertices, halfway);
        let line = [[0.0, 0.0, 0.0], [0.5, 0.0, 0.0], [1.0, 0.0, 0.0], [1.5, 0.0, 0.0]];
        let flat = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.5, 0.0, 0.0], [2.0, 0.0, 0.0]];
        assert_eq!(repaired(flat, &line, &[[0, 1, 2, 3]]).vertices, line);
    }
}
