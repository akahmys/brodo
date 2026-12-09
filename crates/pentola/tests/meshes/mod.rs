//! The volume a closed mesh encloses, which the tests measure meshes by.

use colino::mesh::Mesh;

/// The volume a closed mesh encloses, positive when its triangles turn counter-clockwise
/// seen from outside: the sum of each triangle's tetrahedron with the origin.
pub fn volume(m: &Mesh) -> f64 {
    let p = |i: u32| m.vertices[usize::try_from(i).unwrap()];
    m.triangles
        .iter()
        .map(|&[a, b, c]| {
            let [a, b, c] = [p(a), p(b), p(c)];
            a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0])
        })
        .sum::<f64>()
        / 6.0
}
