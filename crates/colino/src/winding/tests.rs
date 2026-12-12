use super::*;

/// A node's expansion is about its triangles' area-weighted centroid, and their
/// corners' mean when none has area: worked by hand, so that a broken expansion fails
/// here, in the first test binary, not in a slow test (TESTING.md T11).
#[test]
fn an_expansion_is_about_the_area_weighted_centroid() {
    // The centroids, below 2, are sums of products of corners below 2: 64 roundings of 2.
    let near = |a: Point, b: Point| (0..3).all(|k| (a[k] - b[k]).abs() <= 128.0 * f64::EPSILON);
    // Areas 2 and 0.5, centroids (2/3, 2/3, 0) and (1/3, 1/3, 1).
    let big = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
    let small = [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]];
    let e = Expansion::of(&[big, small]);
    assert!(near(e.centre, [0.6, 0.6, 0.2]), "{:?}", e.centre);
    let flat = |x: f64| [[x, 0.0, 0.0], [x, 0.0, 0.0], [x, 0.0, 0.0]];
    assert!(near(Expansion::of(&[flat(1.0), flat(4.0)]).centre, [2.5, 0.0, 0.0]));
}

/// Barill et al.'s second-order sum at `q` as written (equations 18 to 20, appendix A), its
/// 27 terms rebuilt from the moments of `triangles` about their expansion's centre; and
/// the largest term's magnitude, for the rounding a sum of them may carry.
fn reference(triangles: &[[Point; 3]], q: Point) -> (f64, f64) {
    let c = Expansion::of(triangles).centre;
    let (mut n, mut f, mut s) = ([0.0; 3], [[0.0; 3]; 3], [[[0.0; 3]; 3]; 3]);
    for t in triangles {
        let an = cross(sub(t[1], t[0]), sub(t[2], t[0])).map(|x| x / 2.0);
        let d = sub(centroid(*t), c);
        let m = [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]]
            .map(|[u, v]| sub([0, 1, 2].map(|k| (u[k] + v[k]) / 2.0), c));
        for i in 0..3 {
            n[i] += an[i];
            for j in 0..3 {
                f[i][j] += d[i] * an[j];
                let cij = (0..3).map(|e| m[e][i] * m[e][j]).sum::<f64>() / 3.0;
                for k in 0..3 {
                    s[i][j][k] += cij * an[k];
                }
            }
        }
    }
    let r = sub(c, q);
    let d = dot(r, r).sqrt();
    let g = |p: i32| 4.0 * PI * d.powi(p);
    let delta = |a: usize, b: usize| if a == b { 1.0 } else { 0.0 };
    let mut terms = vec![dot(n, r) / g(3)];
    for i in 0..3 {
        for j in 0..3 {
            terms.push(f[i][j] * (delta(i, j) / g(3) - 3.0 * r[i] * r[j] / g(5)));
            for k in 0..3 {
                let third = -3.0 * (r[i] * delta(j, k) + r[j] * delta(i, k) + r[k] * delta(i, j))
                    / g(5)
                    + 15.0 * r[i] * r[j] * r[k] / g(7);
                terms.push(0.5 * s[i][j][k] * third);
            }
        }
    }
    (terms.iter().sum(), terms.iter().map(|x| x.abs()).fold(0.0, f64::max))
}

/// The contracted expansion is Barill et al.'s, which `Accuracy::Approximate` promises:
/// held to their second-order sum as written, its 27 terms rebuilt at each point from the
/// moments (equations 18 to 20, appendix A), within the rounding of the largest term, at
/// points about nodes of an open box and of a soup with no symmetry to hide a term.
#[test]
fn the_contracted_expansion_is_the_second_order_sum() {
    let corner = |i: u32| [0, 1, 2].map(|k| if i >> k & 1 == 1 { 1.3 } else { -0.7 });
    let open_box: Vec<[Point; 3]> =
        [[0, 2, 3], [0, 3, 1], [0, 1, 5], [0, 5, 4], [2, 6, 7], [2, 7, 3], [0, 4, 6], [1, 3, 7]]
            .iter()
            .map(|t: &[u32; 3]| t.map(corner))
            .collect();
    let soup: Vec<[Point; 3]> = (0..40_u32)
        .map(|i| {
            [0, 1, 2].map(|v| {
                let x = f64::from(3 * i + v);
                [(x * 0.731).sin() * 2.0, (x * 1.37).cos() * 1.5, (x * 0.29).sin() + 0.1 * x]
            })
        })
        .collect();
    for triangles in [&open_box[..], &soup[..]] {
        for q in [[9.0, -4.0, 2.5], [-6.0, 7.5, -11.0], [0.5, 0.2, 30.0], [-20.0, 3.0, 1.0]] {
            let (want, largest) = reference(triangles, q);
            let got = Expansion::of(triangles).at(q);
            assert!((got - want).abs() <= 256.0 * f64::EPSILON * largest, "{got} {want} {largest}");
        }
    }
}

/// The approximation holds over the sizes the module's documentation states, 10⁻⁷⁵ to
/// 10⁷⁵: an octahedron's number is 1 inside and 0 outside at every fifth power of ten
/// between, its far nodes taken whole outside. Forming the seventh power of the distance
/// gave NaN from 10⁴⁵ (B-028).
#[test]
fn the_approximation_holds_over_the_stated_sizes() {
    let axes = [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0]];
    let faces = vec![
        [0, 2, 4],
        [2, 1, 4],
        [1, 3, 4],
        [3, 0, 4],
        [2, 0, 5],
        [1, 2, 5],
        [3, 1, 5],
        [0, 3, 5],
    ];
    for p in (-75..=75).step_by(5) {
        let r = 10f64.powi(p);
        let mut vertices: Vec<Point> = axes.iter().map(|a| a.map(|x| x * r)).collect();
        vertices.extend([[0.0, 0.0, r], [0.0, 0.0, -r]]);
        let w = Winding::new(&Mesh::new(vertices, faces.clone())).unwrap();
        let beta = Accuracy::Approximate { beta: 2.0 };
        let (inside, outside) =
            (w.number([0.1 * r, 0.0, 0.0], beta), w.number([3.0 * r, 0.5 * r, 0.2 * r], beta));
        assert!((inside - 1.0).abs() < 1e-3 && outside.abs() < 1e-3, "{p}: {inside} {outside}");
    }
}

/// Far from an open box, a cube without its top, the approximation takes nodes whole:
/// its value differs from the exact sum's by the expansion's truncation, far more than
/// summing every triangle in another order would.
#[test]
fn far_away_the_approximation_takes_nodes_whole() {
    let corner = |i: u32| [0, 1, 2].map(|k| if i >> k & 1 == 1 { 1.0 } else { -1.0 });
    let faces: [[u32; 3]; 10] = [
        [0, 2, 3],
        [0, 3, 1],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ];
    let w = Winding::new(&Mesh::new((0..8).map(corner).collect(), faces.to_vec())).unwrap();
    let q = [30.0, 20.0, 10.0];
    let (exact, near) =
        (w.number(q, Accuracy::Exact), w.number(q, Accuracy::Approximate { beta: 2.0 }));
    let off = (near - exact).abs();
    // The second-order expansion errs by about (r/d)³ of the number, r = √3 the cube's
    // half-diagonal and d = |q| ≈ 37 the distance, some 10⁻⁴: it must err, by more than
    // rounding, and by less than ten times that.
    let (r, d) = (3.0_f64.sqrt(), q.iter().map(|x| x * x).sum::<f64>().sqrt());
    let bound = 10.0 * (r / d).powi(3) * exact.abs().max(1e-6);
    assert!(off > 64.0 * f64::EPSILON && off < bound, "{exact} {near}");
}

/// The approximation over a few hundred triangles ends: a mutant that makes its walk
/// down the tree loop for ever fails here within a minute, in the first test binary,
/// before the tests that would only wait for it (TESTING.md T11).
#[test]
fn approximating_a_small_soup_ends_in_time() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let corner = |i: u32| [f64::from(i % 17), f64::from(i % 13) * 0.5, f64::from(i % 7)];
        let vertices: Vec<Point> = (0..900).map(corner).collect();
        let triangles = (0..300).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
        let w = Winding::new(&Mesh { vertices, triangles, unit: None, ..Mesh::default() });
        let n = w.map(|w| w.number([4.0, 3.0, 2.0], Accuracy::Approximate { beta: 2.0 }));
        tx.send(n.map(f64::is_finite)).unwrap_or(());
    });
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(60)), Ok(Ok(true)));
}
