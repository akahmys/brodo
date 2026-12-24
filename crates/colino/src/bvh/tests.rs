use super::*;
use crate::distance::has_area;
use crate::mesh::Mesh;

/// A fixed linear congruential sequence of values in [−20, 20).
pub(super) fn sequence() -> impl FnMut() -> f64 {
    let mut g = 0x9e37_79b9_7f4a_7c15_u64;
    move || {
        g = g.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        f64::from(u32::try_from(g >> 40).unwrap_or(0)) / f64::from(1_u32 << 24) * 40.0 - 20.0
    }
}

/// Scattered triangles, every seventh repeated so that distances tie, every
/// seventeenth with no area.
pub(super) fn scattered(next: &mut impl FnMut() -> f64) -> Mesh {
    let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
    for i in 0..300_u32 {
        let c = [next(), next(), next()];
        let corner = |d: [f64; 3]| [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
        let far = if i % 17 == 0 { [2.0, 0.0, 0.0] } else { [0.0, 1.5, 0.5] };
        vertices.extend([c, corner([1.0, 0.0, 0.0]), corner(far)]);
        triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
        if i % 7 == 0 {
            triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
        }
    }
    Mesh { vertices, triangles, ..Mesh::default() }
}

/// A walk's stack gives back every node it was given, last first, past the 64 it holds
/// in place, so that a query visits what a scan of the tree would, however deep it is
/// (`Bvh::nearest`).
#[test]
fn a_stack_gives_back_what_it_held_past_its_places() {
    let mut stack = Stack::root();
    for id in 1..100 {
        stack.push(id);
    }
    let popped: Vec<usize> = std::iter::from_fn(|| stack.pop()).collect();
    assert_eq!(popped, (0..100).rev().collect::<Vec<_>>());
    stack.extend([7, 8]);
    assert_eq!((stack.pop(), stack.pop(), stack.pop()), (Some(8), Some(7), None));
}

/// The tree's nearest triangle to each of 400 segments is the scan's, on the scattered
/// triangles at `scale`; gives how many were decided between equal distances.
fn nearest_segments_are_the_scans(scale: f64) -> usize {
    let mut next = sequence();
    let mut mesh = scattered(&mut next);
    for v in &mut mesh.vertices {
        *v = v.map(|x| x * scale);
    }
    let bvh = Bvh::new(&mesh).unwrap();
    let bits = |(s, d, i): (f64, f64, u32)| (s.to_bits(), d.to_bits(), i);
    let mut ties = 0;
    for _ in 0..400 {
        let a = [next(), next(), next()].map(|x| x * 1.5 * scale);
        let b = [0, 1, 2].map(|k| a[k] + next() / 10.0 * scale);
        let mut scan: Option<(f64, f64, u32)> = None;
        for i in 0..bvh.len() {
            let Some(t) = bvh.corners(i).filter(|t| has_area(*t)) else { continue };
            let (s, d) = nearest(a, b, t);
            if scan.is_none_or(|(_, e, _)| d < e) {
                scan = Some((s, d, i));
            }
        }
        let found = bvh.nearest_segment(a, b, has_area);
        assert_eq!(found.map(bits), scan.map(bits), "{scale} {a:?} {b:?}");
        let (_, d, i) = found.unwrap();
        ties += usize::from((0..bvh.len()).any(|j| {
            let equal = |t: [Point; 3]| nearest(a, b, t).1.to_bits() == d.to_bits();
            j != i && bvh.corners(j).is_some_and(|t| has_area(t) && equal(t))
        }));
    }
    ties
}

/// At the triangles' own size, where boxes lie apart by more than a unit, and at a
/// twentieth of it, where they lie within one, so that a gap between boxes is measured
/// by its squares on each side of 1.
#[test]
fn the_nearest_to_a_segment_is_the_scans() {
    assert!(nearest_segments_are_the_scans(1.0) > 0, "no tie was decided");
    nearest_segments_are_the_scans(0.05);
}

/// The tree's nearest triangle to a point is the one a scan of every triangle in
/// ascending order finds, ties among them.
#[test]
fn the_nearest_to_a_point_is_the_scans() {
    let mut next = sequence();
    let bvh = Bvh::new(&scattered(&mut next)).unwrap();
    for _ in 0..400 {
        let p = [next(), next(), next()].map(|x| x * 1.5);
        let mut scan: Option<(f64, u32)> = None;
        for i in 0..bvh.len() {
            let Some(t) = bvh.corners(i) else { continue };
            let d = squared(p, on_triangle(p, t));
            if scan.is_none_or(|(e, _)| d < e) {
                scan = Some((d, i));
            }
        }
        let found = bvh.nearest(p).map(|(d, i)| (d.to_bits(), i));
        assert_eq!(found, scan.map(|(d, i)| (d.sqrt().to_bits(), i)), "{p:?}");
    }
}

/// Bounded, the search gives the unbounded one's triangle, and that triangle's point
/// nearest, where it lies no farther than the bound, the bound itself taken; and nothing
/// where it lies farther, or the bound is below zero or NaN, a bound of a tenth of the
/// distance testing under a quarter of the triangles none does.
#[test]
fn a_bounded_search_finds_what_lies_within_its_bound() {
    let mut next = sequence();
    let bvh = Bvh::new(&scattered(&mut next)).unwrap();
    let count = |most: f64, p: Point| {
        let before = TESTED.with(std::cell::Cell::get);
        let found = bvh.nearest_within(p, most);
        (found, TESTED.with(std::cell::Cell::get) - before)
    };
    let (mut bounded, mut whole) = (0, 0);
    for _ in 0..400 {
        let p = [next(), next(), next()].map(|x| x * 1.5);
        let (d, i) = bvh.nearest(p).unwrap();
        let want = Some((d, on_triangle(p, bvh.corners(i).unwrap()), i));
        for most in [f64::INFINITY, 2.0 * d, d] {
            assert_eq!(bvh.nearest_within(p, most), want, "{p:?} within {most}");
        }
        for most in [d.next_down(), 0.1 * d, -1.0, f64::NAN] {
            assert_eq!(bvh.nearest_within(p, most), None, "{p:?} within {most}");
        }
        whole += count(f64::INFINITY, p).1;
        bounded += count(0.1 * d, p).1;
    }
    assert!(4 * bounded < whole, "{bounded} triangles tested, of {whole}");
}

/// The tree's first crossing of a segment is the least a scan of every triangle finds:
/// for segments at random, most crossing nothing, and for segments through a
/// triangle's centroid and on beyond it.
#[test]
fn the_first_crossing_of_a_segment_is_the_scans() {
    let mut next = sequence();
    let bvh = Bvh::new(&scattered(&mut next)).unwrap();
    let mut crossed = 0;
    for i in 0..2000_u32 {
        let a = [next(), next(), next()];
        let b = if i % 2 == 0 {
            [0, 1, 2].map(|k| a[k] + next() / 5.0)
        } else {
            let t = bvh.corners(i % bvh.len()).unwrap();
            let c = [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
            [0, 1, 2].map(|k| a[k] + 1.5 * (c[k] - a[k]))
        };
        let scan = (0..bvh.len())
            .filter_map(|j| bvh.corners(j).and_then(|t| crossing(a, b, t)))
            .fold(None, |m: Option<f64>, s| Some(m.map_or(s, |m| m.min(s))));
        let found = bvh.first_crossing(a, b);
        assert_eq!(found.map(f64::to_bits), scan.map(f64::to_bits), "{a:?} {b:?}");
        crossed += usize::from(found.is_some());
    }
    assert!(crossed > 900 && crossed < 1900, "{crossed} of 2000 crossed");
}

/// The walks prune, among 300 scattered triangles, testing a few of them where a walk
/// that passed no box would test them all: over short segments, and short ones along
/// an axis, by the segment's box.
#[test]
fn the_walks_test_few_of_the_triangles() {
    let mut next = sequence();
    let bvh = Bvh::new(&scattered(&mut next)).unwrap();
    let (mut near, mut cross, mut along) = (0, 0, 0);
    for q in 0..200_usize {
        let a = [next(), next(), next()];
        let b = [0, 1, 2].map(|k| a[k] + next() / 10.0);
        near += tested_by(|| bvh.nearest_segment(a, b, has_area).is_some()).0;
        cross += tested_by(|| bvh.first_crossing(a, b).is_some()).0;
        let mut c = a;
        c[q % 3] += next() / 10.0;
        along += tested_by(|| bvh.first_crossing(a, c).is_some()).0;
    }
    // Of 200 × 343 tests a walk passing no box would make.
    let all = 200 * u64::from(bvh.len());
    assert!(near * 20 < all && cross * 100 < all && along * 100 < all, "{near} {cross} {along}");
}

/// The triangles the walk run by `walk` tests, and what it found.
fn tested_by(walk: impl FnOnce() -> bool) -> (u64, bool) {
    let count = || TESTED.with(std::cell::Cell::get);
    let before = count();
    let found = walk();
    (count() - before, found)
}

/// A segment through 100 parallel triangles, nearest first: once it finds the first
/// crossing, the walk passes every box it would enter later, testing a few.
#[test]
fn the_first_crossing_passes_the_boxes_beyond_it() {
    let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
    for i in 0..100_u32 {
        let x = f64::from(i);
        vertices.extend([[x, -10.0, -10.0], [x, 10.0, -10.0], [x, 0.0, 10.0]]);
        triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
    }
    let bvh = Bvh::new(&Mesh { vertices, triangles, ..Mesh::default() }).unwrap();
    for (a, b, first) in [
        ([-1.0, 0.0, 0.0], [101.0, 0.0, 0.0], 1.0 / 102.0),
        ([101.0, 0.0, 0.0], [-1.0, 0.0, 0.0], 2.0 / 102.0),
    ] {
        let mut found = None;
        let (n, _) = tested_by(|| {
            found = bvh.first_crossing(a, b);
            found.is_some()
        });
        // The fraction, the ratio of a few products of coordinates below 102, holds to 64
        // roundings of 1.
        assert!(found.is_some_and(|s| (s - first).abs() <= 64.0 * f64::EPSILON), "{found:?}");
        assert!(n <= 2 * LEAF as u64, "{n} tested");
    }
}

/// A box entered first may hold only a later crossing: a large slanted triangle whose box
/// holds the segment's start crosses it at 0.9 and is found first, its centre the
/// lower; a small one in another leaf crosses at 0.7, and the walk must still visit it.
#[test]
fn a_box_entered_first_does_not_hide_a_nearer_crossing() {
    let mut vertices = vec![
        // On the plane x + y + z = 9, holding (9, 0, 0).
        [0.0, 9.0, 0.0],
        [0.0, 0.0, 9.0],
        [18.0, -4.5, -4.5],
        // Across the x axis at x = 7.
        [7.0, -1.0, -1.0],
        [7.0, 1.0, -1.0],
        [7.0, 0.0, 1.0],
    ];
    let mut triangles = vec![[0, 1, 2], [3, 4, 5]];
    // Three far triangles each side, and three beside the small one off the segment, so
    // that the two lie in different leaves.
    let far = [-100.0, -101.0, -102.0, 100.0, 101.0, 102.0].map(|x| [x, 50.0, 50.0]);
    let beside = [3.0, 6.0, 9.0].map(|y| [7.0, y, 0.0]);
    for [x, y, z] in far.into_iter().chain(beside) {
        let base = u32::try_from(vertices.len()).unwrap();
        vertices.extend([[x, y, z], [x, y + 1.0, z], [x, y, z + 1.0]]);
        triangles.push([base, base + 1, base + 2]);
    }
    let bvh = Bvh::new(&Mesh { vertices, triangles, ..Mesh::default() }).unwrap();
    let leaf_of = |t: u32| {
        bvh.nodes.iter().position(|n| {
            n.children == 0
                && bvh.order.get(n.first..n.first + n.count).is_some_and(|o| o.contains(&t))
        })
    };
    assert_ne!(leaf_of(0), leaf_of(1));
    let found = bvh.first_crossing([0.0; 3], [10.0, 0.0, 0.0]);
    assert_eq!(found.map(f64::to_bits), Some(0.7_f64.to_bits()));
}

/// Searching a small tree ends: a mutant that makes the walk loop for ever fails here
/// within a minute, in the first test binary, before the tests that would only wait
/// for it (TESTING.md T11). The segment's box meets the faces at z = 0 and x + y + z = 1.
#[test]
fn searching_a_tetrahedron_ends_in_time() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let m = Mesh {
            vertices: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
            ..Mesh::default()
        };
        let found = Bvh::new(&m).map(|b| b.near_segment([0.2, 0.2, -1.0], [0.2, 0.2, 1.0]));
        tx.send(found).unwrap_or(());
    });
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(60)), Ok(Ok(vec![0, 3])));
}
