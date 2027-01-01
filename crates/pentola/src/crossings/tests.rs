use super::*;

/// An edge along x from the origin, its lower end inside or not.
fn edge(inside: bool) -> Edge {
    Edge { v: [0; 3], place: 0, axis: Axis::X, inside }
}

/// A crossing's normal is the surface's unit normal turned out of the edge's inside end,
/// the way a set's normals point (docs/formats.md §4), whichever way it was found and
/// whatever its length.
#[test]
fn a_stored_normal_points_out_of_the_inside_end() {
    for inside in [true, false] {
        let out = if inside { 1.0 } else { -1.0 };
        for found in [[1.2, 1.6, 0.0], [-1.2, -1.6, 0.0]] {
            let c = Raw { fraction: 0.25, normal: found, group: 3 }.stored(&edge(inside));
            let near = |a: f32, b: f64| (f64::from(a) - b).abs() < 1e-6;
            assert!(near(c.normal[0], out * 0.6) && near(c.normal[1], out * 0.8), "{c:?}");
        }
    }
}

/// Where an edge runs along the surface, the normal's part along it is rounding: whatever
/// its sign, the normal stays the surface's, and only that part may go (issue 43). One past
/// an `f32`'s rounding still turns the whole.
#[test]
fn a_normal_across_its_edge_is_not_turned_by_rounding() {
    let bits = |n: [f32; 3]| n.map(f32::to_bits);
    for inside in [true, false] {
        let out = if inside { 1.0 } else { -1.0 };
        let stored = |along: f64| {
            Raw { fraction: 0.25, normal: [along, 0.0, 1.0], group: 3 }.stored(&edge(inside)).normal
        };
        for along in [1e-14, 5.9e-8] {
            assert_eq!(bits(stored(-out * along)), bits([0.0, 0.0, 1.0]), "{along}");
            let kept = stored(out * along);
            assert!(f64::from(kept[0]) * out > 0.0 && kept[2] > 0.0, "{kept:?}");
        }
        let turned = stored(-out * 6.1e-8);
        assert!(f64::from(turned[0]) * out > 0.0 && turned[2] < 0.0, "{turned:?}");
    }
}

/// A part along the edge of `ALONG` exactly is still rounding.
#[test]
fn a_normal_is_turned_only_past_the_rounding() {
    let found = [-ALONG, 0.0, (1.0 - ALONG * ALONG).sqrt()];
    assert_eq!(unit(found).unwrap()[0].to_bits(), (-ALONG).to_bits());
    let c = Raw { fraction: 0.25, normal: found, group: 3 }.stored(&edge(true));
    assert_eq!(c.normal.map(f32::to_bits), [0.0, 0.0, 1.0].map(f32::to_bits));
}

/// At the surface itself a value's gradient is its face's normal, which a crossing there
/// has (ARCHITECTURE.md §8.8), not none.
#[test]
fn a_point_on_the_surface_has_its_faces_normal() {
    let mesh = Mesh::new(vec![[0.0; 3], [4.0, 0.0, 0.0], [0.0, 4.0, 0.0]], vec![[0, 1, 2]]);
    let near = Nearest::over(&mesh).unwrap();
    let surface = Surface { mesh, near, h: 1.0 };
    for inside in [true, false] {
        let hit = surface.hit([1.0, 1.0, 0.0], inside, 1.0);
        assert_eq!((hit.value, hit.normal), (0.0, [0.0, 0.0, 1.0]));
    }
}

/// A crossing lies where the value is zero, whatever the value's shape between the edge's
/// ends (ARCHITECTURE.md §8.8): along a rippled one, each point's own slope twenty times
/// that of the whole, the steps by slope alone are still short of it after `STEPS`.
#[test]
fn a_rippled_values_crossing_is_found() {
    for inside in [true, false] {
        let s = if inside { 1.0 } else { -1.0 };
        for zero in [0.1, 0.37, 0.93] {
            let at = |f: f64| Hit { value: s * (f - zero), normal: [s * 20.0, 0.0, 0.0], group: 0 };
            let (f, _) = root(&edge(inside), 1.0, at, |hit| *hit);
            assert!((f - zero).abs() < 1e-7, "{f} for {zero}");
        }
    }
}
