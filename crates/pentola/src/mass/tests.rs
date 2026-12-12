use super::Sums;

/// A cube of edge e about its own centre holds ∫ x² dV = e⁵/12 on each axis and nothing
/// off it: a tile of eight voxels, 341.33…, against 0 were the cube's own part left out.
#[test]
fn a_cube_s_second_moment_is_its_own() {
    let e = 8.0_f64;
    let mut sums =
        Sums { origin: [3.0, -2.0, 5.0], weight: 0.0, first: [0.0; 3], second: [[0.0; 3]; 3] };
    sums.add([3.0, -2.0, 5.0], e, 1.0);
    let want = e.powi(5) / 12.0;
    for (i, row) in sums.second.iter().enumerate() {
        for (j, x) in row.iter().enumerate() {
            let w = if i == j { want } else { 0.0 };
            assert!((x - w).abs() <= 1e-12 * want, "({i}, {j}): {x}");
        }
    }
    assert!((sums.weight - e.powi(3)).abs() <= 1e-12 * e.powi(3), "{}", sums.weight);
}
