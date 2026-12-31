//! A voxel's neighbours, as the dense searches the tests compare with take them.

use pentola::analysis::Connectivity;

/// The neighbours' offsets under a connectivity.
pub fn offsets(conn: Connectivity) -> Vec<[i32; 3]> {
    (-1..=1_i32)
        .flat_map(|z| (-1..=1).flat_map(move |y| (-1..=1).map(move |x| [x, y, z])))
        .filter(|d: &[i32; 3]| {
            let n: i32 = d.iter().map(|c| c.abs()).sum();
            n > 0 && (conn == Connectivity::TwentySix || n == 1)
        })
        .collect()
}
