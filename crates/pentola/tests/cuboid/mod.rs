//! The box the tests convert, in millimetres.

use colino::mesh::Mesh;

/// The box from `lo` to `hi`, its triangles counter-clockwise seen from outside, two a face:
/// of the least and greatest z, then y, then x.
pub fn cuboid(lo: [f64; 3], hi: [f64; 3]) -> Mesh {
    let corner = |k: usize| [0, 1, 2].map(|a| if k >> a & 1 == 0 { lo[a] } else { hi[a] });
    let triangles = vec![
        [0, 2, 1],
        [1, 2, 3],
        [4, 5, 6],
        [5, 7, 6],
        [0, 1, 4],
        [1, 5, 4],
        [2, 6, 3],
        [3, 6, 7],
        [0, 4, 2],
        [2, 4, 6],
        [1, 3, 5],
        [3, 7, 5],
    ];
    Mesh::new((0..8).map(corner).collect(), triangles).with_unit(Some("mm".to_owned()))
}
