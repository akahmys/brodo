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
