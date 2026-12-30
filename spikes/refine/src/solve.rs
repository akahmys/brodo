//! pentola's `dual.rs` solver at the crates' commit, unchanged: a cell's vertex from its
//! crossings. That it is the same is shown by one level giving pentola's mesh, bit by bit.
use colino::distance::dot;

const EIGEN_THRESHOLD: f64 = 1e-2;
const RELAXED_LIMIT: f64 = 0.5;
const RELAXED_RMS: f64 = 1e-3;
const JACOBI_SWEEPS: usize = 30;
const JACOBI_TOL: f64 = 1e-15;
pub type Sample = ([f64; 3], [f64; 3]);

/// A cell's crossings' mass point and its vertex, relative to its lowest corner.
pub fn solve(samples: &[Sample]) -> ([f64; 3], [f64; 3]) {
    let mass = mass_point(samples);
    let (a, b) = normal_equations(mass, samples);
    let (values, vectors) = jacobi(a);
    let largest = values[0].max(values[1]).max(values[2]);
    let mut x = [0.0; 3];
    if largest > 0.0 {
        for (j, &value) in values.iter().enumerate() {
            if value > EIGEN_THRESHOLD * largest {
                let e = vectors.map(|row| row[j]);
                let coefficient = dot(e, b) / value;
                for (xk, ek) in x.iter_mut().zip(e) {
                    *xk += coefficient * ek;
                }
            }
        }
    }
    let u = [0, 1, 2].map(|k| mass[k] + x[k]);
    let near = u.iter().all(|c| (-RELAXED_LIMIT..=1.0 + RELAXED_LIMIT).contains(c))
        && rms(u, samples) <= RELAXED_RMS;
    (mass, if near { u } else { u.map(|c| c.clamp(0.0, 1.0)) })
}

/// The mean of the samples' places.
fn mass_point(samples: &[Sample]) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for (place, _) in samples {
        for (s, p) in sum.iter_mut().zip(place) {
            *s += p;
        }
    }
    let k = samples.len() as f64;
    if k > 0.0 { sum.map(|s| s / k) } else { [0.5; 3] }
}

/// The normal equations `A x = b` of the planes' squared distances, about `mass`.
fn normal_equations(mass: [f64; 3], samples: &[Sample]) -> ([[f64; 3]; 3], [f64; 3]) {
    let mut a = [[0.0; 3]; 3];
    let mut b = [0.0; 3];
    for &(place, n) in samples {
        let d = dot(n, [0, 1, 2].map(|k| place[k] - mass[k]));
        for r in 0..3 {
            b[r] += d * n[r];
            for c in 0..3 {
                a[r][c] += n[r] * n[c];
            }
        }
    }
    (a, b)
}

/// The root mean square distance from `u` to the samples' planes.
fn rms(u: [f64; 3], samples: &[Sample]) -> f64 {
    let mut sum = 0.0;
    for &(place, n) in samples {
        let r = dot(n, [0, 1, 2].map(|k| u[k] - place[k]));
        sum += r * r;
    }
    let k = samples.len() as f64;
    if k > 0.0 { (sum / k).sqrt() } else { 0.0 }
}

/// The eigenvalues of a symmetric 3×3 matrix and its eigenvectors, eigenvector `j` in
/// column `j`, by Jacobi rotations of its largest off-diagonal entry.
fn jacobi(mut a: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..JACOBI_SWEEPS {
        let (mut p, mut q, mut largest) = (0, 1, a[0][1].abs());
        for (i, j) in [(0, 2), (1, 2)] {
            if a[i][j].abs() > largest {
                (p, q, largest) = (i, j, a[i][j].abs());
            }
        }
        if largest < JACOBI_TOL {
            break;
        }
        rotate(&mut a, &mut v, p, q);
    }
    ([a[0][0], a[1][1], a[2][2]], v)
}

/// One Jacobi rotation, making `a[p][q]` zero.
fn rotate(a: &mut [[f64; 3]; 3], v: &mut [[f64; 3]; 3], p: usize, q: usize) {
    let (app, aqq, apq) = (a[p][p], a[q][q], a[p][q]);
    let tau = (aqq - app) / (2.0 * apq);
    let t = if tau >= 0.0 {
        1.0 / (tau + (1.0 + tau * tau).sqrt())
    } else {
        -1.0 / (-tau + (1.0 + tau * tau).sqrt())
    };
    let c = 1.0 / (1.0 + t * t).sqrt();
    let s = t * c;
    a[p][p] = app - t * apq;
    a[q][q] = aqq + t * apq;
    a[p][q] = 0.0;
    a[q][p] = 0.0;
    for r in 0..3 {
        if r != p && r != q {
            let (arp, arq) = (a[r][p], a[r][q]);
            a[r][p] = c * arp - s * arq;
            a[p][r] = a[r][p];
            a[r][q] = s * arp + c * arq;
            a[q][r] = a[r][q];
        }
        let (vrp, vrq) = (v[r][p], v[r][q]);
        v[r][p] = c * vrp - s * vrq;
        v[r][q] = s * vrp + c * vrq;
    }
}
