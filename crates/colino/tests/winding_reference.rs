//! Reference tier (TESTING.md §1) for the winding number (ADR-0027): known solid angles;
//! 1 inside and 0 outside closed surfaces; the far-field expansion's error falling as the
//! fifth power of distance, as a second-order expansion's should; and, on soups open,
//! overlapping and badly oriented, the approximation with β = 2 on the same side of 1/2 as
//! the exact sum wherever that is not close to 1/2.

use std::f64::consts::PI;

use colino::distance::Point;
use colino::mesh::Mesh;
use colino::winding::{Accuracy, Winding, solid_angle};
use proptest::prelude::*;

const BETA: Accuracy = Accuracy::Approximate { beta: 2.0 };

/// The rounding of one solid angle, or of a sum of nothing: a few ulps of π.
const ANGLE_ROUNDING: f64 = 1e-15;
/// The rounding of the exact sum over a few hundred triangles.
const SUM_ROUNDING: f64 = 1e-12;
/// How far the sum over every node opened lies from the exact sum, summed in another order.
const ORDER_ROUNDING: f64 = 1e-9;
/// Beyond the promise (T12): how far the approximation at β = 2 lies from 1 or 0 on a
/// closed surface.
const BETA_CLOSED: f64 = 0.01;
/// Beyond the promise (T12): how far from 1/2 the exact sum lies where the approximation
/// at β = 2 is held to its side.
const NEAR_HALF: f64 = 0.05;
/// The ratio of the expansion's errors a distance apart and twice as far: 2⁵ within 1/8.
const FIFTH_POWER: std::ops::Range<f64> = 28.0..36.0;

fn octahedron() -> Mesh {
    let vertices = vec![
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let triangles = vec![
        [0, 2, 4],
        [2, 1, 4],
        [1, 3, 4],
        [3, 0, 4],
        [2, 0, 5],
        [1, 2, 5],
        [3, 1, 5],
        [0, 3, 5],
    ];
    Mesh::new(vertices, triangles).with_unit(None)
}

/// The octahedron with each face split in four, `levels` times, its vertices pushed out to
/// the unit sphere: a closed, outward surface.
fn sphere(levels: u32) -> Mesh {
    let mut m = octahedron();
    for _ in 0..levels {
        let mut triangles = Vec::new();
        for [a, b, c] in m.triangles.clone() {
            let mut mid = |u: u32, v: u32| {
                let (p, q) = (m.vertices[u as usize], m.vertices[v as usize]);
                let s = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0];
                let n = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
                m.vertices.push(s.map(|x| x / n));
                u32::try_from(m.vertices.len() - 1).unwrap()
            };
            let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
            triangles.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
        m.triangles = triangles;
    }
    m
}

#[test]
fn an_octant_subtends_an_eighth_of_the_sphere() {
    let o = solid_angle([0.0; 3], [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    assert!((o - PI / 2.0).abs() < ANGLE_ROUNDING, "{o}");
    let reversed = solid_angle([0.0; 3], [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]]);
    assert!((reversed + PI / 2.0).abs() < ANGLE_ROUNDING, "{reversed}");
}

#[test]
fn closed_surfaces_wind_once_inside_and_not_outside() {
    for mesh in [octahedron(), sphere(3)] {
        let w = Winding::new(&mesh).unwrap();
        for (q, inside) in [
            ([0.0, 0.0, 0.0], true),
            ([0.1, -0.2, 0.3], true),
            ([2.0, 0.0, 0.0], false),
            ([0.5, 0.5, 0.9], false),
            ([-3.0, 4.0, 1.0], false),
        ] {
            let want = if inside { 1.0 } else { 0.0 };
            assert!((w.number(q, Accuracy::Exact) - want).abs() < SUM_ROUNDING, "{q:?}");
            // Beyond the promise (T12): at β = 2 Barill et al. report the approximation
            // thresholds as the exact sum does, held here so that a change to it is seen.
            assert!((w.number(q, BETA) - want).abs() < BETA_CLOSED, "{q:?}: {}", w.number(q, BETA));
        }
    }
}

/// The exact sum holds over the sizes `colino::winding`'s documentation states, 10⁻¹⁰⁰ to
/// 10¹⁰⁰: a sphere's number is 1 inside and 0 outside at every fifth power of ten between.
#[test]
fn the_exact_sum_holds_over_the_stated_sizes() {
    let unit = sphere(2);
    for p in (-100..=100).step_by(5) {
        let r = 10f64.powi(p);
        let mut mesh = unit.clone();
        mesh.vertices = unit.vertices.iter().map(|v| v.map(|x| x * r)).collect();
        let w = Winding::new(&mesh).unwrap();
        let (inside, outside) = (
            w.number([0.1 * r, -0.2 * r, 0.3 * r], Accuracy::Exact),
            w.number([3.0 * r, 0.5 * r, 0.2 * r], Accuracy::Exact),
        );
        assert!((inside - 1.0).abs() < SUM_ROUNDING, "{p}: {inside}");
        assert!(outside.abs() < SUM_ROUNDING, "{p}: {outside}");
    }
}

#[test]
fn the_expansion_error_falls_as_the_fifth_power_of_distance() {
    // A cluster of 40 triangles in the unit box, taken whole at the root by β = 0.
    let mut g = 12345_u64;
    let mut r = || {
        g = g.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (g >> 11) as f64 / (1_u64 << 53) as f64
    };
    let vertices: Vec<Point> = (0..120).map(|_| [r(), r(), r()]).collect();
    let triangles = (0..40).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
    let w = Winding::new(&Mesh::new(vertices, triangles).with_unit(None)).unwrap();
    let error = |d: f64| {
        let q = [0.6, -0.48, 0.64].map(|c| 0.5 + c * d);
        (w.number(q, Accuracy::Approximate { beta: 0.0 }) - w.number(q, Accuracy::Exact)).abs()
    };
    for d in [4.0, 8.0, 16.0] {
        let ratio = error(d) / error(2.0 * d);
        assert!(FIFTH_POWER.contains(&ratio), "from {d}: {ratio}");
    }
}

fn coordinate() -> impl Strategy<Value = f64> {
    -2.0..2.0_f64
}

fn point() -> impl Strategy<Value = Point> {
    [coordinate(), coordinate(), coordinate()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn the_approximation_falls_on_the_exact_sums_side(
        soup in prop::collection::vec([point(), point(), point()], 1..80),
        closed in any::<bool>(),
        flips in prop::collection::vec(any::<bool>(), 0..20),
        // Near the shapes, inside the sphere often; and far, where nodes are taken whole.
        queries in prop::collection::vec(prop_oneof![[-1.2..1.2_f64, -1.2..1.2, -1.2..1.2], [-10.0..10.0_f64, -10.0..10.0, -10.0..10.0]], 20),
    ) {
        // A soup of triangles, or the subdivided sphere with some faces turned over.
        let mesh = if closed {
            let mut m = sphere(2);
            for (t, flip) in m.triangles.iter_mut().zip(&flips) {
                if *flip {
                    t.swap(1, 2);
                }
            }
            m
        } else {
            let vertices: Vec<Point> = soup.iter().flatten().copied().collect();
            let triangles = (0..soup.len()).map(|i| u32::try_from(i).unwrap()).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect();
            Mesh::new(vertices, triangles).with_unit(None)
        };
        let w = Winding::new(&mesh).unwrap();
        for q in queries {
            let exact = w.number(q, Accuracy::Exact);
            let approx = w.number(q, BETA);
            let far = w.number(q, Accuracy::Approximate { beta: 1e9 });
            prop_assert!((far - exact).abs() < ORDER_ROUNDING, "β huge: {} against {}", far, exact);
            // Beyond the promise (T12), as above: the sign agrees away from 1/2.
            if (exact - 0.5).abs() >= NEAR_HALF {
                prop_assert_eq!(approx >= 0.5, exact >= 0.5, "{} against {} at {:?}", approx, exact, q);
            }
        }
    }
}

/// Triangles with no area wind nothing, approximated or summed: their expansions are taken
/// about their corners' mean, never about a centre weighted by no area.
#[test]
fn triangles_with_no_area_wind_nothing() {
    let vertices: Vec<Point> =
        (0..30).map(|i| [f64::from(i % 5), f64::from(i % 3) * 2.0, 1.0]).collect();
    let triangles = (0..10).map(|i| [3 * i, 3 * i, 3 * i + 1]).collect();
    let w = Winding::new(&Mesh::new(vertices, triangles).with_unit(None)).unwrap();
    for q in [[0.0, 0.0, 0.0], [10.0, 10.0, 10.0], [2.0, 2.0, 1.5]] {
        assert!(w.number(q, Accuracy::Exact).abs() < ANGLE_ROUNDING, "{q:?}");
        assert!(w.number(q, BETA).abs() < ANGLE_ROUNDING, "{q:?}");
    }
}
