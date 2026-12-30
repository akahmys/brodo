#![expect(clippy::float_cmp, reason = "the predicates are held at their tolerances' exact values")]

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
    let vertices = vec![o, [2.0, 0.0, -1.0], [2.0, 0.0, 1.0], [4.0, -2.0, 0.0], [4.0, 2.0, 0.0]];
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
    let (b, c_hi) = tri_box(&v, [0, 1, 2], CUBES_PER_VOXEL);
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
    assert!(mark_defects(&flat, &[], &mut bad));
    assert_eq!(bad, [true; 3]);
    let least = mesh_of(&[[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0 * DEGEN_AREA, 0.0]]]);
    let mut bad = vec![false; 3];
    assert!(!mark_defects(&least, &[], &mut bad));
    assert_eq!(bad, [false; 3]);
    let (a, b) = pierced();
    let mut bad = vec![false; 6];
    assert!(mark_defects(&mesh_of(&[a, b]), &[], &mut bad));
    assert_eq!(bad, [true; 6]);
    // Within one cube, tested there.
    let small = |t: [[f64; 3]; 3]| t.map(|p| p.map(|x| 0.1 * x + 0.5));
    let mut bad = vec![false; 6];
    assert!(mark_defects(&mesh_of(&[small(a), small(b)]), &[], &mut bad));
    assert_eq!(bad, [true; 6]);
    // Boxes overlapping, triangles apart.
    let beside = [[2.5, 2.0, -1.0], [2.5, 3.0, -1.0], [2.5, 2.5, 1.0]];
    let mut bad = vec![false; 6];
    assert!(!mark_defects(&mesh_of(&[a, beside]), &[], &mut bad));
    assert_eq!(bad, [false; 6]);
}

/// A split's score is the cosine between its triangles' normals, of any length, or −2
/// where either has a normal shorter than the least kept.
#[test]
fn a_splits_score_is_its_normals_cosine() {
    let v = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 3.0, 0.0], [0.0, 1.0, 0.0], [4.0, 0.0, 0.0]];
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
    let mended = repaired(flat, &square, &[[0, 1, 2, 3]], &[]);
    let halfway = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.5, 0.5, 0.0], [-0.5, 0.5, 0.0]];
    assert_eq!(mended.vertices, halfway);
    let line = [[0.0, 0.0, 0.0], [0.5, 0.0, 0.0], [1.0, 0.0, 0.0], [1.5, 0.0, 0.0]];
    let flat = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.5, 0.0, 0.0], [2.0, 0.0, 0.0]];
    assert_eq!(repaired(flat, &line, &[[0, 1, 2, 3]], &[]).vertices, line);
}

/// On levels, the cubes a pair is looked for in change with its triangles' sizes, but not
/// which pairs are found: the vertices marked are those of testing every pair, of triangles
/// up to two voxels of their own level across.
#[test]
fn triangles_of_several_levels_are_marked_as_by_testing_every_pair() {
    let mut x = 1_u64;
    let mut next = || {
        x = x.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        f64::from(u32::try_from(x >> 32).unwrap()) / 4_294_967_296.0
    };
    let (mut across, mut clean) = ([[0; 4]; 4], 0);
    for _ in 0..200 {
        let (mut triangles, mut sizes) = (vec![], vec![]);
        for size in [0, 1, 1, 3, 3, 3, 3, 4] {
            let h = 0.5_f64.powi(size);
            let at = [0; 3].map(|_| 2.0 * next() - 1.0);
            triangles.push([0; 3].map(|_| at.map(|c| c + 1.9 * h * next())));
            sizes.push(u32::try_from(size).unwrap());
        }
        let mesh = mesh_of(&triangles);
        let mut expected = vec![false; mesh.vertices.len()];
        for (i, &a) in mesh.triangles.iter().enumerate() {
            for (j, &b) in mesh.triangles.iter().enumerate().skip(i + 1) {
                if pair_intersects(&mesh, a, b) {
                    mark_tri(&mut expected, a);
                    mark_tri(&mut expected, b);
                    let of = |k: usize| usize::try_from(sizes[k].min(3)).unwrap();
                    across[of(i)][of(j)] += 1;
                }
            }
        }
        let mut bad = vec![false; mesh.vertices.len()];
        let found = mark_defects(&mesh, &sizes, &mut bad);
        assert_eq!(bad, expected);
        assert_eq!(found, expected.contains(&true));
        clean += usize::from(!found);
    }
    // Pairs of one level, of two side by side and of two apart, and none.
    assert!(across[1][1] + across[3][3] > 0 && across[0][1] > 0 && across[0][3] > 0, "{across:?}");
    assert!(clean > 0);
}
