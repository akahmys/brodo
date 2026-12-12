use super::*;

/// The vector helpers on values worked by hand: a broken one fails here, in the first
/// test binary, before the tests that would only run slowly on it (TESTING.md T11).
#[test]
fn the_vector_helpers_give_what_is_worked_by_hand() {
    let (a, b) = ([1.0, -2.0, 3.0], [4.0, 0.5, -1.0]);
    let bits = |p: Point| p.map(f64::to_bits);
    assert_eq!(bits(add(a, b)), bits([5.0, -1.5, 2.0]));
    assert_eq!(bits(sub(a, b)), bits([-3.0, -2.5, 4.0]));
    assert_eq!(bits(scale(a, 2.0)), bits([2.0, -4.0, 6.0]));
    assert_eq!(bits(cross([1.0, 0.0, 0.0], [0.0, 1.0, 0.0])), bits([0.0, 0.0, 1.0]));
    assert_eq!(dot(a, [2.0, 1.0, -1.0]).to_bits(), (-3.0_f64).to_bits());
    assert_eq!(length([3.0, 4.0, 12.0]).to_bits(), 13.0_f64.to_bits());
    assert_eq!(squared(a, b).to_bits(), (9.0_f64 + 6.25 + 16.0).to_bits());
}

/// A normal of a triangle of edges 10⁻⁹⁰, or 10⁸⁰, whose squared length underflows to 0,
/// or overflows, is made of unit length all the same; a zero has none, nor a vector not
/// finite. Whether a triangle has area is its cross product's, however small.
#[test]
fn a_normal_of_any_size_is_made_unit() {
    for size in [1e-90, 1e-30, 1.0, 1e30, 1e80] {
        let t = [[0.0; 3], [size, 0.0, 0.0], [0.0, 2.0 * size, 0.0]];
        assert!(has_area(t), "{size}");
        let [a, b, c] = t;
        let n = unit(cross(sub(b, a), sub(c, a))).unwrap();
        assert_eq!(n.map(f64::to_bits), [0.0, 0.0, 1.0].map(f64::to_bits), "{size}");
        let tilted = unit([size, -size, 2.0 * size]).unwrap();
        // A division, a sum of squares and a square root, each a rounding of about 1.
        assert!((length(tilted) - 1.0).abs() <= 4.0 * f64::EPSILON, "{size}: {tilted:?}");
    }
    assert_eq!(unit([0.0; 3]), None);
    assert_eq!(unit([f64::INFINITY, 0.0, 0.0]), None);
    assert_eq!(unit([f64::NAN, 1.0, 0.0]), None);
    assert!(!has_area([[1.0, 2.0, 3.0], [2.0, 4.0, 6.0], [3.0, 6.0, 9.0]]));
}

/// A right triangle of legs `s` and `2s` has area `s²` exactly, at sizes whose cross
/// product would underflow or overflow if squared unscaled; a tilted one √2/2 of its
/// legs' product; one with none, 0.
#[test]
fn an_area_is_worked_by_hand_at_any_size() {
    for s in [1e-90, 1e-30, 1.0, 1e30, 1e80] {
        let t = [[0.0; 3], [s, 0.0, 0.0], [0.0, 2.0 * s, 0.0]];
        assert_eq!(area(t).to_bits(), (s * s).to_bits(), "{s}");
        let tilted = area([[0.0; 3], [s, 0.0, 0.0], [0.0, s, s]]);
        // A product, a division, a sum of squares, a root and a halving.
        let half_root_two = std::f64::consts::SQRT_2 / 2.0;
        assert!((tilted / (s * s) - half_root_two).abs() <= 4.0 * f64::EPSILON, "{s}");
    }
    assert_eq!(area([[1.0, 2.0, 3.0]; 3]).to_bits(), 0.0_f64.to_bits());
    assert_eq!(area([[0.0; 3], [1.0, 1.0, 1.0], [2.0, 2.0, 2.0]]).to_bits(), 0.0_f64.to_bits());
}

/// A triangle whose edges from its first corner, or whose distance to the point,
/// overflow has no scaled form: its first corner is given.
#[test]
fn a_triangle_beyond_the_range_of_its_differences_gives_its_first_corner() {
    let bits = |p: Point| p.map(f64::to_bits);
    let wide = [[-1e308, 0.0, 0.0], [1e308, 0.0, 0.0], [0.0, 1.0, 0.0]];
    assert_eq!(bits(on_triangle([0.0, 5.0, 0.0], wide)), bits(wide[0]));
    let far = [[1e308, 0.0, 0.0], [1e308, 1.0, 0.0], [1e308, 0.0, 1.0]];
    assert_eq!(bits(on_triangle([-1e308, 0.5, 0.5], far)), bits(far[0]));
}
