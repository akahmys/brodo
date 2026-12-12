use super::*;
use crate::mesh::Mesh;

/// An edge function of exactly 0 takes the sign the line moved by (ε, ε²) gives: the
/// first-order term −(b_y − a_y) ε where it is not 0, else the second (b_x − a_x) ε²;
/// an edge of no length, both 0, is 0.
#[test]
fn an_edge_through_the_line_takes_the_moved_lines_sign() {
    assert_eq!(side([0.0, -1.0], [0.0, 1.0]), -1);
    assert_eq!(side([0.0, 1.0], [0.0, -1.0]), 1);
    assert_eq!(side([-1.0, 0.0], [1.0, 0.0]), 1);
    assert_eq!(side([1.0, 0.0], [-1.0, 0.0]), -1);
    assert_eq!(side([2.0, 2.0], [2.0, 2.0]), 0);
    // Off the line, the function's own sign.
    assert_eq!(side([1.0, 0.0], [1.0, 1.0]), 1);
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(4096))]

    /// Whatever triangle an axis line through a point near it crosses has area, its
    /// edges' cross product not zero, the third corner on the line of the others but for
    /// rounding, as `crossing` holds a segment (`intersect_reference.rs`).
    #[test]
    fn whatever_an_axis_line_crosses_has_area(
        a in proptest::array::uniform3(-1.0..1.0_f64),
        b in proptest::array::uniform3(-1.0..1.0_f64),
        t in -1.0..2.0_f64,
        s in 0.0..1.0_f64,
        k in 0..3_usize,
    ) {
        let c = [0, 1, 2].map(|i| a[i] + t * (b[i] - a[i]));
        let p = [0, 1, 2].map(|i| a[i] + s * (b[i] - a[i]));
        if height(p, k, [a, b, c]).is_some() {
            proptest::prop_assert!(has_area([a, b, c]), "{:?} crossed along {}", [a, b, c], k);
        }
    }
}

/// Where the line through `p` along axis `k` crosses triangle `t`, as its height above
/// `p`, the triangle moved to `p` whole and its height weighed there, a point at a time.
fn moved_to(p: Point, k: usize, t: [Point; 3]) -> Option<f64> {
    let c = crossed(p, k, t)?;
    let q = t.map(|c| c[k] - p[k]);
    Some((c.w[0] * q[0] + c.w[1] * q[1] + c.w[2] * q[2]) / c.det)
}

/// The parity count by every triangle, one point at a time, as ARCHITECTURE.md §5.1
/// defines the sign.
fn scanned(m: &[[Point; 3]], p: Point) -> bool {
    let mut votes = 0;
    for k in 0..3 {
        let z: Vec<f64> = m.iter().filter_map(|t| moved_to(p, k, *t)).collect();
        if z.len().is_multiple_of(2) {
            votes += if z.iter().filter(|z| **z >= 0.0).count() % 2 == 1 { 1 } else { -1 };
        }
    }
    votes > 0
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(512))]

    /// A line's crossings found once serve every voxel on it, whichever voxel found
    /// them: the sign each voxel gets is the parity count by every triangle at its own
    /// point (ARCHITECTURE.md §5.1), lines through corners and along edges included, the
    /// corners and the points on a lattice of half steps, and points beyond the mesh's
    /// box along a line.
    #[test]
    fn a_lines_crossings_serve_every_voxel_on_it(
        corners in proptest::collection::vec(
            proptest::array::uniform3(proptest::array::uniform3(-3_i32..=3)),
            1..12,
        ),
        order in proptest::collection::vec(proptest::array::uniform3(-9_i32..=9), 1..200),
    ) {
        let m: Vec<[Point; 3]> =
            corners.iter().map(|t| t.map(|c| c.map(f64::from))).collect();
        let indexed = (0..m.len() * 3).map(|i| u32::try_from(i).unwrap()).collect::<Vec<_>>();
        let mesh = Mesh::new(
            m.iter().flatten().copied().collect(),
            indexed.chunks(3).map(|c| [c[0], c[1], c[2]]).collect(),
        );
        let bvh = Bvh::new(&mesh).unwrap();
        let mut lines = Lines::new(&bvh);
        for v in order {
            let p = v.map(|c| f64::from(c) * 0.5);
            let want = scanned(&m, p);
            proptest::prop_assert_eq!(lines.inside(v, p), want, "{:?}", v);
            proptest::prop_assert_eq!(inside(&bvh, p), want, "{:?}", v);
        }
    }
}

/// Two quads across one axis and none across another: the votes tie, and a tie is
/// outside; a line crossing an odd number of times, through the third axis's one quad,
/// does not vote (W1 of P5's review).
#[test]
fn tied_votes_are_outside_and_an_odd_line_does_not_vote() {
    // A unit square in the plane across axis `k` at `at`, as two triangles.
    let quad = |k: usize, at: f64, v: &mut Vec<Point>, t: &mut Vec<[u32; 3]>| {
        let base = u32::try_from(v.len()).unwrap();
        for (u, w) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
            let mut p = [0.0; 3];
            (p[k], p[(k + 1) % 3], p[(k + 2) % 3]) = (at, u, w);
            v.push(p);
        }
        t.extend([[base, base + 1, base + 2], [base, base + 2, base + 3]]);
    };
    let (mut v, mut t) = (Vec::new(), Vec::new());
    quad(0, -1.0, &mut v, &mut t);
    quad(0, 1.0, &mut v, &mut t);
    quad(1, 1.0, &mut v, &mut t);
    let bvh = Bvh::new(&Mesh::new(v, t)).unwrap();
    // x: two crossings, one above, inside; y: one, no vote; z: none, outside.
    assert!(!inside(&bvh, [0.0, 0.0, 0.0]));
}

/// Lines through a shared edge, a shared corner and a fold, counted by the triangles
/// that hold them, every way each triangle can be turned.
#[test]
fn a_line_on_an_edge_or_a_corner_counts_once_and_a_fold_none_or_twice() {
    // Two triangles in the plane z = 1 sharing the edge from (0, 0) to (1, 1).
    let (o, x, d, y) = ([0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]);
    let on_edge = [0.5, 0.5, 0.0];
    for (first, second) in [([o, x, d], [o, d, y]), ([o, d, x], [o, d, y]), ([x, o, d], [y, o, d])]
    {
        let hits = [first, second].iter().filter(|t| height(on_edge, 2, **t).is_some()).count();
        assert_eq!(hits, 1, "{first:?} {second:?}");
    }
    // A fan of four about (0, 0) at z = 1, the line through its centre.
    let ring = [[1.0, 0.0, 1.0], [0.0, 1.0, 1.0], [-1.0, 0.0, 1.0], [0.0, -1.0, 1.0]];
    let fan: Vec<[Point; 3]> =
        (0..4).map(|i| [[0.0, 0.0, 1.0], ring[i], ring[(i + 1) % 4]]).collect();
    let centre = [0.0, 0.0, 0.0];
    for turned in 0..16 {
        let hits = fan
            .iter()
            .enumerate()
            .filter(|(i, t)| {
                let t = if turned >> i & 1 == 1 { [t[0], t[2], t[1]] } else { **t };
                height(centre, 2, t).is_some()
            })
            .count();
        assert_eq!(hits, 1, "turned {turned:04b}");
    }
    // A roof folded along x = 0.5 seen from below: both faces lie on one side of the fold
    // in the plane, so the line along it crosses neither or both.
    let ridge = ([0.5, 0.0, 2.0], [0.5, 1.0, 2.0]);
    let left = [ridge.0, ridge.1, [0.0, 0.5, 1.0]];
    let right = [ridge.0, ridge.1, [0.1, 0.5, 3.0]];
    let hits = [left, right].iter().filter(|t| height([0.5, 0.5, 0.0], 2, **t).is_some()).count();
    assert!(hits == 0 || hits == 2, "{hits}");
}

/// A cube's axis lines through its faces' split edges, and through its corners' lines,
/// sign it as its centre is, whichever faces are turned.
#[test]
fn a_cube_is_inside_along_its_split_edges_whatever_its_faces() {
    let corner = |i: u32| [0, 1, 2].map(|k| if i >> k & 1 == 1 { 1.0 } else { -1.0 });
    let faces: [[u32; 3]; 12] = [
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
    for turned in [0_u32, 0b1100, 0xfff, 0b1010_0101_0011] {
        let triangles = faces
            .iter()
            .enumerate()
            .map(|(i, t)| if turned >> i & 1 == 1 { [t[0], t[2], t[1]] } else { *t })
            .collect();
        let m = Mesh::new((0..8).map(corner).collect(), triangles);
        let bvh = Bvh::new(&m).unwrap();
        for p in [[0.0, 0.0, 0.0], [0.25, 0.25, 0.25], [-0.5, -0.5, 0.3], [0.9, -0.9, 0.9]] {
            assert!(inside(&bvh, p), "{turned:b} {p:?}");
        }
        for p in [[1.5, 0.0, 0.0], [1.5, 1.5, 1.5], [0.5, 0.5, -1.25]] {
            assert!(!inside(&bvh, p), "{turned:b} {p:?}");
        }
    }
}
