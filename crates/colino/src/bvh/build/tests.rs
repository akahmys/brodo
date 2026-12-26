use super::*;
use crate::bvh::tests::{scattered, sequence};

/// The cost of every cut of `ids` between bins, by axis, from each side's triangles.
fn every_cut(ids: &[u32], faces: &Faces<'_>) -> Vec<(usize, usize, f64)> {
    let mut out = Vec::new();
    for axis in 0..3 {
        let at = |i: &u32| faces.corners(*i).unwrap();
        let c = |i: &u32| centre(&at(i))[axis];
        let lo = ids.iter().map(c).fold(f64::INFINITY, f64::min);
        let hi = ids.iter().map(c).fold(f64::NEG_INFINITY, f64::max);
        if hi <= lo {
            continue;
        }
        let edges = bin_edges(lo, hi);
        for cut in 1..BINS {
            let (left, right): (Vec<u32>, Vec<u32>) =
                ids.iter().partition(|i| edges.partition_point(|e| *e <= c(i)) < cut);
            if left.is_empty() || right.is_empty() {
                continue;
            }
            let side = |s: &[u32]| {
                let b = s.iter().flat_map(&at).fold(Aabb::EMPTY, Aabb::grow);
                b.half_area() * f64::from(u32::try_from(s.len()).unwrap())
            };
            out.push((axis, left.len(), side(&left) + side(&right)));
        }
    }
    out
}

/// The surface area heuristic takes the cut of least cost, the first of equal ones,
/// on scattered triangles and on each half of them, as a cost found from every cut's
/// own triangles says.
#[test]
fn surface_split_takes_the_least_cost() {
    let mut next = sequence();
    let mesh = scattered(&mut next);
    let faces = Faces::of(&mesh).unwrap();
    let all: Vec<u32> = (0..u32::try_from(mesh.triangles.len()).unwrap()).collect();
    for ids in [&all[..], &all[..150], &all[150..], &all[..9]] {
        let (axis, n, cost) = surface_split(ids, &faces).unwrap();
        let cuts = every_cut(ids, &faces);
        let least = cuts.iter().map(|c| c.2).fold(f64::INFINITY, f64::min);
        assert!((cost - least).abs() <= 1e-9 * least, "{cost} {least}");
        let first = cuts.iter().find(|c| (c.2 - least).abs() <= 1e-9 * least).unwrap();
        assert_eq!((axis, n), (first.0, first.1));
    }
}

/// The pieces the surface area heuristic is priced by, each against a figure worked
/// out by hand: a box's half area, the bins' bounds and the longest side, the first of
/// equal ones, on which the cut ADR-0027 records rests.
#[test]
fn a_cuts_pieces_hold_their_hand_worked_values() {
    let b = Aabb::EMPTY.grow([1.0, 1.0, 1.0]).grow([3.0, 4.0, 6.0]);
    assert_eq!(b.half_area().to_bits(), 31.0_f64.to_bits());
    assert_eq!(Aabb::EMPTY.half_area().to_bits(), 0.0_f64.to_bits());
    let edges: Vec<f64> = (3..18).map(f64::from).collect();
    assert_eq!(bin_edges(2.0, 18.0).to_vec(), edges);
    for (side, axis) in [
        ([1.0, 1.0, 1.0], 0),
        ([3.0, 2.0, 1.0], 0),
        ([3.0, 2.0, 3.0], 0),
        ([1.0, 3.0, 2.0], 1),
        ([1.0, 2.0, 2.0], 1),
        ([1.0, 2.0, 3.0], 2),
    ] {
        assert_eq!(longest(&Aabb::EMPTY.grow([0.0; 3]).grow(side)), axis, "{side:?}");
    }
}

/// Four triangles at a square's corners, alike under a swap of x and y, cost the same
/// cut along x and along y, and along each at every bin between them: the first is taken,
/// along x, before the second bin.
#[test]
fn surface_split_takes_the_first_of_equal_costs() {
    let mut vertices = Vec::new();
    for [x, y] in [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0], [10.0, 10.0]] {
        vertices.extend([[x, y, 0.0], [x + 1.0, y, 0.0], [x, y + 1.0, 0.0]]);
    }
    let triangles = vec![[0, 1, 2], [3, 4, 5], [6, 7, 8], [9, 10, 11]];
    let mesh = Mesh { vertices, triangles, ..Mesh::default() };
    let faces = Faces::of(&mesh).unwrap();
    let (axis, n, _) = surface_split(&[0, 1, 2, 3], &faces).unwrap();
    assert_eq!((axis, n), (0, 2));
    let cuts = every_cut(&[0, 1, 2, 3], &faces);
    assert!(cuts.iter().all(|c| c.2.to_bits() == cuts[0].2.to_bits()) && cuts.len() == 30);
}

/// Two rows of triangles, long along y and apart along x, are cut between the rows,
/// where a median of the longest side would cut both across.
#[test]
fn surface_split_parts_two_rows() {
    let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
    for i in 0..40_u32 {
        let x = if i % 2 == 0 { 0.0 } else { 30.0 };
        let y = f64::from(i) * 4.0;
        vertices.extend([[x, y, 0.0], [x + 1.0, y, 0.0], [x, y + 1.0, 0.0]]);
        triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
    }
    let mesh = Mesh { vertices, triangles, ..Mesh::default() };
    let bvh = Bvh::new(&mesh).unwrap();
    let root = &bvh.nodes[0];
    assert_eq!(longest(&root.bounds), 1);
    for child in root.children().unwrap() {
        let node = &bvh.nodes[child];
        let held: Vec<u32> = bvh.held(node).iter().map(|h| h.triangle).collect();
        assert_eq!(held.len(), 20);
        assert!(held.windows(2).all(|w| w[0] % 2 == w[1] % 2));
    }
}

/// Triangles sharing one centre leave no cut by bins, and are split at the median.
#[test]
fn shared_centres_split_at_the_median() {
    let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
    for i in 0..10_u32 {
        let s = f64::from(i + 1);
        vertices.extend([[-s, -s, 0.0], [2.0 * s, -s, 0.0], [-s, 2.0 * s, 0.0]]);
        triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
    }
    let mesh = Mesh { vertices, triangles, ..Mesh::default() };
    let faces = Faces::of(&mesh).unwrap();
    let ids: Vec<u32> = (0..10).collect();
    assert!(surface_split(&ids, &faces).is_none());
    let bvh = Bvh::new(&mesh).unwrap();
    let root = &bvh.nodes[0];
    assert_eq!(bvh.nodes[root.children().unwrap()[0]].count, 5);
    assert_eq!(bvh.nearest([0.0, 0.0, 3.0]).unwrap().1, 0);
}

/// The tree of a mesh of many parts is the one a single thread makes in one go, node by node
/// and triangle by triangle, on any number of threads (AGENTS.md, principle 2): on triangles
/// scattered, and on ones sharing a centre, which are split at the median.
#[test]
fn a_tree_made_in_parts_is_the_one_made_whole() {
    let mut next = sequence();
    let n = 5 * u32::try_from(PART).unwrap();
    for shared in [false, true] {
        let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
        for i in 0..n {
            let [x, y, z] = if shared { [0.0; 3] } else { [next(), next(), next()] };
            let s = if shared { f64::from(i + 1) } else { 0.1 };
            vertices.extend([[x - s, y - s, z], [x + 2.0 * s, y - s, z], [x - s, y + 2.0 * s, z]]);
            triangles.push([3 * i, 3 * i + 1, 3 * i + 2]);
        }
        let mesh = Mesh { vertices, triangles, ..Mesh::default() };
        let mut order: Vec<u32> = (0..n).collect();
        let whole = part(&Faces::of(&mesh).unwrap(), &mut order, 0).unwrap();
        let bits = |b: Aabb| [b.lo, b.hi].map(|p| p.map(f64::to_bits));
        for threads in [1, 2, 7] {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
            let bvh = pool.install(|| Bvh::new(&mesh)).unwrap();
            assert!(bvh.held.iter().map(|h| h.triangle).eq(order.iter().copied()));
            assert_eq!(bvh.nodes.len(), whole.len());
            for (a, b) in bvh.nodes.iter().zip(&whole) {
                assert_eq!((a.first, a.count, a.children), (b.first, b.count, b.children));
                assert_eq!(bits(a.bounds), bits(b.bounds));
            }
        }
    }
}
