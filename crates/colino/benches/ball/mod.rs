//! The sphere's mesh colino's and pentola's benchmarks convert, included by `#[path]` into
//! pentola's.

use colino::mesh::Mesh;

/// The octahedron split `levels` times onto a sphere of radius `r`, its centre off the
/// lattice so that no vertex lies on a voxel's boundary.
pub fn sphere(levels: u32, r: f64) -> Mesh {
    let mut m = Mesh::new(
        vec![
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
        ],
        vec![
            [0, 2, 4],
            [2, 1, 4],
            [1, 3, 4],
            [3, 0, 4],
            [2, 0, 5],
            [1, 2, 5],
            [3, 1, 5],
            [0, 3, 5],
        ],
    )
    .with_unit(Some("millimeter".into()));
    for _ in 0..levels {
        let mut midpoints = std::collections::BTreeMap::new();
        let mut triangles = Vec::with_capacity(m.triangles.len() * 4);
        for [a, b, c] in m.triangles.clone() {
            let mut mid = |u: u32, v: u32| {
                *midpoints.entry((u.min(v), u.max(v))).or_insert_with(|| {
                    let (p, q) = (m.vertices[u as usize], m.vertices[v as usize]);
                    let s = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0];
                    let n = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
                    m.vertices.push(s.map(|x| x / n));
                    u32::try_from(m.vertices.len() - 1).unwrap_or(u32::MAX)
                })
            };
            let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
            triangles.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
        m.triangles = triangles;
    }
    for v in &mut m.vertices {
        *v = v.map(|x| x * r + 0.3);
    }
    m
}
