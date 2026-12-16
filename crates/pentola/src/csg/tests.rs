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
