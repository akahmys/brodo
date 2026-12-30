//! Closed meshes: a torus, boxes, one turned, and a rod of slivers.
use colino::mesh::Mesh;
type P = [f64; 3];
pub fn torus(ring: f64, tube: f64, n: u32) -> Mesh {
    let a = |i: u32| std::f64::consts::TAU * f64::from(i % n) / f64::from(n);
    let (mut v, mut t) = (vec![], vec![]);
    for i in 0..n { for j in 0..n {
        let (u, w) = (a(i), a(j));
        let r = ring + tube * w.cos();
        v.push([r * u.cos(), r * u.sin(), tube * w.sin()]);
    }}
    let at = |i: u32, j: u32| (i % n) * n + j % n;
    for i in 0..n { for j in 0..n {
        let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
        t.push([a, b, c]);
        t.push([a, c, d]);
    }}
    Mesh::new(v, t)
}
pub fn boxes(bs: &[(P, P)]) -> Mesh {
    let (mut v, mut t) = (vec![], vec![]);
    for (lo, hi) in bs {
        let o = v.len() as u32;
        for k in 0..8u32 { v.push(std::array::from_fn(|a| if k >> a & 1 == 1 { hi[a] } else { lo[a] })); }
        for q in [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]] {
            t.push([o + q[0], o + q[1], o + q[2]]);
            t.push([o + q[0], o + q[2], o + q[3]]);
        }
    }
    Mesh::new(v, t)
}
pub fn turned(m: &Mesh) -> Mesh {
    let ((s, c), (u, w)) = (0.5f64.sin_cos(), 0.3f64.sin_cos());
    let v = m.vertices.iter().map(|p| { let (x, y) = (c * p[0] - s * p[1], s * p[0] + c * p[1]); [x, w * y - u * p[2], u * y + w * p[2]] }).collect();
    Mesh::new(v, m.triangles.clone())
}
/// A rod along x of 4n triangles, its side's running its whole length.
pub fn rod(r: f64, half: f64, n: u32) -> Mesh {
    let mut v = vec![[-half, 0.0, 0.0], [half, 0.0, 0.0]];
    for i in 0..n { let a = std::f64::consts::TAU * f64::from(i) / f64::from(n); for x in [-half, half] { v.push([x, r * a.cos(), r * a.sin()]); } }
    let at = |i: u32, e: u32| 2 + 2 * (i % n) + e;
    let mut t = vec![];
    for i in 0..n {
        let (a, b, c, d) = (at(i, 0), at(i, 1), at(i + 1, 0), at(i + 1, 1));
        t.extend([[a, d, b], [a, c, d], [0, c, a], [1, b, d]]);
    }
    Mesh::new(v, t)
}
/// `m` without its triangles whose first corner lies in the box.
pub fn holed(m: &Mesh, lo: P, hi: P) -> Mesh {
    let t = m.triangles.iter().filter(|t| { let p = m.vertices[t[0] as usize]; !(0..3).all(|a| p[a] > lo[a] && p[a] < hi[a]) }).copied().collect();
    Mesh::new(m.vertices.clone(), t)
}
