use super::*;

/// The points of a triangle whose longest edge runs along x from the origin, sampled 2
/// apart (W2 of P5's review): sections at x = 1, 3, 5, 7, their heights 2, 10/3, 2 and
/// 2/3, split into 1, 2, 1 and 1 parts.
#[test]
fn a_triangle_is_sampled_by_sections_of_its_longest_edge() {
    let t = [[0.0, 0.0, 0.0], [8.0, 0.0, 0.0], [2.0, 4.0, 0.0]];
    let want = [[1.0, 1.0], [3.0, 5.0 / 6.0], [3.0, 2.5], [5.0, 1.0], [7.0, 1.0 / 3.0]];
    let got = samples(t, 2.0);
    assert_eq!(got.len(), want.len(), "{got:?}");
    // Each coordinate, below 8, is a few products and sums of the corners': 64
    // roundings of 8 at most.
    let rounding = 64.0 * 8.0 * f64::EPSILON;
    for (g, w) in got.iter().zip(want) {
        assert!((g[0] - w[0]).abs() <= rounding && (g[1] - w[1]).abs() <= rounding, "{g:?} {w:?}");
        assert_eq!(g[2].to_bits(), 0.0_f64.to_bits());
    }
    // A triangle of no area has its centroid alone.
    let flat = [[0.0, 0.0, 0.0], [3.0, 3.0, 3.0], [6.0, 6.0, 6.0]];
    let line = [[1.0, 2.0, 3.0], [4.0, 2.0, 3.0], [7.0, 2.0, 3.0]];
    assert_eq!(samples(line, 2.0), [[4.0, 2.0, 3.0]]);
    assert_eq!(samples(flat, 2.0), [[3.0, 3.0, 3.0]]);
}

/// Only the voxels from `lo` to `hi`, excluded, are solid, though the leaves covering
/// them hold more.
#[test]
fn a_box_holds_its_voxels_alone() {
    let (t, f) = boxed([1, 1, 1], [3, 3, 4], |_| Ok(true)).unwrap();
    let solid: usize =
        t.leaf_numbers().map(|n| f.leaf(&t, n).unwrap().iter().filter(|v| **v == 1).count()).sum();
    assert_eq!(solid, 2 * 2 * 3);
}

/// A place's box along one axis grows by 2 voxels on each side, and lies within
/// ±`i32::MAX` / 4; a box is checked up to `MOST_CHECKED` voxels at h/2.
#[test]
fn a_places_box_is_bounded_and_checked_up_to_its_limit() {
    assert_eq!(voxel_range(1.5, 3.25), Some((-1, 6)));
    let limit = f64::from(i32::MAX / 4);
    assert_eq!(voxel_range(-limit + 3.0, 0.0), Some((-(i32::MAX / 4) + 1, 2)));
    assert_eq!(voxel_range(-limit + 2.0, 0.0), None);
    assert_eq!(voxel_range(0.0, limit - 3.0), Some((-2, i32::MAX / 4 - 1)));
    assert_eq!(voxel_range(0.0, limit - 2.0), None);
    // 2^26 voxels at h/2: 256 × 512 × 512, a box of 128 × 256 × 256 voxels.
    assert!(checked([0; 3], [128, 256, 256]));
    assert!(!checked([0; 3], [128, 256, 257]));
}

#[test]
fn a_voxel_at_h_over_2_is_sampled_at_its_centre() {
    let c = fine_centre([1.0, -2.0, 0.5], [0.5, 1.0, 2.0], [2, -3, 0]);
    let want: [f64; 3] = [1.625, -3.25, 1.0];
    assert_eq!(c.map(f64::to_bits), want.map(f64::to_bits));
}

#[test]
fn a_box_beyond_i64_at_h_over_2_has_no_count() {
    assert_eq!(fine_voxels([0; 3], [1, 2, 3]), Some(48));
    let far = i32::MAX / 4;
    // Sides of 2^30 voxels, 2^31 at h/2: 2^93 voxels.
    assert_eq!(fine_voxels([-far; 3], [far; 3]), None);
}

/// Two points within reach, the first in the cell below the second's along each axis
/// in turn, at a reach of 1 and of 4: they are one place, as ARCHITECTURE.md §8.2
/// promises of points within 2h, found by looking in the cells on both sides.
#[test]
fn points_within_reach_across_a_cell_boundary_are_one_place() {
    for reach in [1.0, 4.0] {
        for axis in 0..3 {
            let at = |c: f64| {
                let mut p = [0.5; 3];
                p[axis] = c * reach;
                Found { kind: ThinKind::Wall, at: p, measure: 1.0 }
            };
            let got = places(&[at(-0.1), at(0.1)], ThinKind::Wall, reach);
            assert_eq!(got.len(), 1, "reach {reach}, axis {axis}: {got:?}");
            assert_eq!(got[0].points, 2);
        }
    }
}

/// A ray finds the distance to the nearest triangle along it within its reach, and
/// nothing beyond the reach or behind it: a mutant that measures every ray as thin
/// fails here, before the tests that would only wait for the places it makes.
#[test]
fn a_ray_measures_the_nearest_triangle_within_its_reach() {
    let vertices = vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [0.0, 1.0, 1.0],
        [0.0, 0.0, 3.0],
        [1.0, 0.0, 3.0],
        [0.0, 1.0, 3.0],
    ];
    let triangles = vec![[0, 1, 2], [3, 4, 5], [6, 7, 8]];
    let bvh = Bvh::new(&colino::mesh::Mesh::new(vertices, triangles)).unwrap();
    let x = [0.25, 0.25, 0.0];
    let up = ray(&bvh, x, [0.0, 0.0, 1.0], 4.0).unwrap();
    // The ray starts off its plane by 2⁻⁴⁰ of the largest coordinate it works with, 4
    // here: the distance found is 1 to within twice that.
    assert!((up - 1.0).abs() <= 2.0 * 4.0 / 1_099_511_627_776.0, "{up}");
    assert_eq!(ray(&bvh, x, [0.0, 0.0, 1.0], 0.5), None);
    assert_eq!(ray(&bvh, x, [0.0, 0.0, -1.0], 4.0), None);
}

/// Joining points into places ends: a mutant that makes finding a root loop for ever
/// fails here within a minute, in the first test binary, before the tests that would
/// only wait for it (TESTING.md T11). Three points in a row are one place
/// (ARCHITECTURE.md §8.2).
#[test]
fn joining_three_points_ends_in_time() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let at = |x: f64| Found { kind: ThinKind::Gap, at: [x, 0.0, 0.0], measure: 1.0 };
        let got = places(&[at(0.0), at(1.0), at(2.0)], ThinKind::Gap, 1.0);
        tx.send(got.iter().map(|t| t.points).collect::<Vec<_>>()).unwrap_or(());
    });
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(60)), Ok(vec![3]));
}
