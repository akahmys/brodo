use super::*;

/// The default limits are those `Default` states.
#[test]
fn the_default_limits_are_two_to_the_26_triangles_and_vertices_and_4_gib() {
    assert_eq!(Limits::default(), Limits::new(1 << 26, 1 << 26, 1 << 32));
}

/// Two triangles over four vertices, the first two of them at one position.
fn pair(groups: Vec<u32>, names: &[&str]) -> Mesh {
    Mesh {
        vertices: vec![[0.0; 3], [0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        triangles: vec![[0, 2, 3], [1, 3, 2]],
        unit: None,
        groups,
        group_names: names.iter().map(|n| (*n).to_string()).collect(),
    }
}

#[test]
fn groups_that_fit_the_triangles_are_taken() {
    assert_eq!(pair(vec![], &[]).check_groups(), Ok(()));
    assert_eq!(pair(vec![0, 0], &[]).check_groups(), Ok(()));
    assert_eq!(pair(vec![1, 0], &["", "a"]).check_groups(), Ok(()));
    assert_eq!(pair(vec![], &["", "a"]).group(1), 0);
    assert_eq!(pair(vec![1, 2], &["", "a", "b"]).group(1), 2);
}

#[test]
fn groups_that_do_not_fit_are_refused() {
    assert_eq!(
        pair(vec![0], &[]).check_groups(),
        Err(MeshError::GroupCount { groups: 1, triangles: 2 })
    );
    assert_eq!(
        pair(vec![0, 1], &[]).check_groups(),
        Err(MeshError::UnnamedGroup { triangle: 1, group: 1 })
    );
    assert_eq!(
        pair(vec![2, 1], &["", "a"]).check_groups(),
        Err(MeshError::UnnamedGroup { triangle: 0, group: 2 })
    );
    assert_eq!(pair(vec![], &["a"]).check_groups(), Err(MeshError::GroupZeroNamed));
    // A later name empty, or an earlier group's: Hermite data would refuse the table.
    assert_eq!(pair(vec![1, 2], &["", "a", ""]).check_groups(), Err(MeshError::BadGroupName(2)));
    assert_eq!(pair(vec![1, 2], &["", "a", "a"]).check_groups(), Err(MeshError::BadGroupName(2)));
    assert_eq!(pair(vec![0], &[]).welded(), Err(MeshError::GroupCount { groups: 1, triangles: 2 }));
}

#[test]
fn welding_keeps_each_triangles_group() {
    let m = pair(vec![2, 1], &["", "a", "b"]);
    let w = m.welded().unwrap();
    assert_eq!(w.vertices.len(), 3);
    assert_eq!(w.triangles, vec![[0, 1, 2], [0, 2, 1]]);
    assert_eq!((w.groups, w.group_names), (m.groups, m.group_names));
}
