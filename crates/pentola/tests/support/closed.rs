//! Whether a mesh is closed, as the tests of Dual Contouring hold one to be.

use std::collections::BTreeMap;

use colino::mesh::Mesh;

/// Whether each edge of the triangles is met as often from one end as from the other, as a
/// closed mesh's are.
pub fn closed(m: &Mesh) -> bool {
    let mut met = BTreeMap::new();
    for t in &m.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *met.entry((a.min(b), a.max(b))).or_insert(0_i64) += if a < b { 1 } else { -1 };
        }
    }
    met.values().all(|&n| n == 0)
}
