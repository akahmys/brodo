use super::*;

/// The bevel's reach is c1·c2 / (c1 + c2 − √(c1² + c2²)), worked in exact arithmetic:
/// (1 + 1/√2)·c when symmetric, and about c1 when c2 is far below it, where the
/// difference's form gave infinity or a value far from it.
#[test]
fn a_bevels_reach_holds_where_one_side_is_far_below_the_other() {
    let symmetric = Join::Bevel(2.0, 2.0).reach();
    assert!((symmetric - 2.0 * (1.0 + 0.5_f64.sqrt())).abs() < 1e-15);
    for (c1, c2) in [(1.0, 1e-9), (1e-9, 1.0), (1e300, 1e-300)] {
        let r = Join::Bevel(c1, c2).reach();
        let big = f64::max(c1, c2);
        assert!(r.is_finite() && (r - big).abs() <= big * 1e-8, "{c1} {c2}: {r}");
    }
}

/// A blend's normal is its value's gradient (ARCHITECTURE.md §8.8): each distance's part of
/// it is how fast the union changes with that distance, by differences.
#[test]
fn a_blends_parts_are_its_gradient() {
    for join in [Join::Round(0.8), Join::Bevel(0.5, 0.3)] {
        for (a, b) in [(0.1, 0.15), (0.0, 0.2), (0.2, 0.0), (-0.1, 0.25)] {
            let (u, v) = join.parts(a, b).unwrap();
            let e = 1e-6;
            let by = |da: f64, db: f64| {
                (join.merged(a + da, b + db) - join.merged(a - da, b - db)) / (2.0 * e)
            };
            let (x, y) = (by(e, 0.0), by(0.0, e));
            assert!((u - x).abs() < 1e-6 && (v - y).abs() < 1e-6, "{join:?} {a} {b}: {u} {v}");
        }
    }
}
