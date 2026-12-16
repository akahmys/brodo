use super::*;

pub(super) fn commit_with(
    t: &Topology,
    f: impl FnOnce(&mut TopologyEditor<'_>),
) -> (Topology, Remap) {
    let mut e = t.edit();
    f(&mut e);
    e.commit().unwrap()
}

/// The places of the upper node a topology holds are its tree's, the order pentola's
/// `label` walks them in.
#[test]
fn a_topology_gives_its_upper_nodes_places() {
    let (t, _) = commit_with(&Topology::new(), |e| {
        e.activate([128, 0, 0]).unwrap();
    });
    let places = t.upper_places([0, 0, 0]);
    assert_eq!(places.len(), 32 * 32 * 32);
    assert_eq!(places[1], crate::tree::Place::Child);
    assert_eq!(places.iter().filter(|p| **p != crate::tree::Place::Empty).count(), 1);
}

/// The places of a lower node a topology holds are its tree's.
#[test]
fn a_topology_gives_its_lower_nodes_places() {
    let (t, _) = commit_with(&Topology::new(), |e| {
        e.activate([8, 0, 0]).unwrap();
    });
    let places = t.lower_places([0, 0, 0]);
    assert_eq!(places.len(), 16 * 16 * 16);
    assert_eq!(places[1], crate::tree::Place::Child);
    assert_eq!(places.iter().filter(|p| **p != crate::tree::Place::Empty).count(), 1);
}

#[test]
fn leaf_voxels_follow_the_order_of_a_leafs_values() {
    let (t, _) = commit_with(&Topology::new(), |e| {
        e.activate([8, -16, 24]).unwrap();
    });
    let n = t.leaf_numbers().next().unwrap();
    let voxels: Vec<Coord> = t.leaf_voxels(n).unwrap().collect();
    assert_eq!(voxels.len(), 512);
    assert_eq!(voxels[0], [8, -16, 24]);
    assert_eq!(voxels[1], [9, -16, 24]);
    assert_eq!(voxels[8], [8, -15, 24]);
    assert_eq!(voxels[64], [8, -16, 25]);
    assert_eq!(voxels[511], [15, -9, 31]);
    for (i, v) in voxels.iter().enumerate() {
        assert_eq!(crate::field::local_index(*v), i);
        assert_eq!(t.locate(*v), Location::Leaf(n));
    }
    assert_eq!(t.leaf_voxels(LeafNumber(1)).err(), Some(TreeError::UnknownLeaf(1)));
}

#[test]
fn leaves_are_numbered_in_morton_order() {
    let (t, _) = commit_with(&Topology::new(), |e| {
        for v in [[0, 0, 8], [0, 8, 0], [-8, 0, 0], [8, 0, 0], [0, 0, 0]] {
            e.activate(v).unwrap();
        }
    });
    let order: Vec<Coord> = t.leaf_numbers().map(|n| t.leaf_origin(n).unwrap()).collect();
    assert_eq!(order, vec![[-8, 0, 0], [0, 0, 0], [8, 0, 0], [0, 8, 0], [0, 0, 8]]);
    for n in t.leaf_numbers() {
        assert_eq!(t.locate(t.leaf_origin(n).unwrap()), Location::Leaf(n));
    }
}

#[test]
fn tiles_are_numbered_in_morton_order_across_levels() {
    let (t, _) = commit_with(&Topology::new(), |e| {
        e.add_tile(TileLevel::Upper, [128, 0, 0]).unwrap();
        e.add_tile(TileLevel::Root, [-1, 0, 0]).unwrap();
        e.add_tile(TileLevel::Lower, [8, 0, 0]).unwrap();
    });
    let tiles: Vec<(TileLevel, Coord)> = t.tile_numbers().map(|n| t.tile(n).unwrap()).collect();
    assert_eq!(
        tiles,
        vec![
            (TileLevel::Root, [-4096, 0, 0]),
            (TileLevel::Lower, [8, 0, 0]),
            (TileLevel::Upper, [128, 0, 0]),
        ]
    );
    assert_eq!(t.locate([130, 5, 5]), Location::Tile(TileNumber(2), TileLevel::Upper));
}

fn neighbour(t: &Topology, at: Coord, d: [i32; 3]) -> Location {
    let Location::Leaf(n) = t.locate(at) else { panic!("no leaf at {at:?}") };
    let o = crate::manifest::Offset::all().find(|o| o.delta() == d).unwrap();
    t.neighbour(n, o).unwrap()
}

#[test]
fn neighbours_cross_root_boundaries_and_meet_tiles() {
    let (t, _) = commit_with(&Topology::new(), |e| {
        for v in [[4095, 0, 0], [4096, 0, 0], [-1, -1, -1], [0, 0, 0], [120, 0, 0]] {
            e.activate(v).unwrap();
        }
        e.add_tile(TileLevel::Upper, [128, 0, 0]).unwrap();
    });
    let leaf_at = |v| t.locate(v);
    assert_eq!(neighbour(&t, [4095, 0, 0], [1, 0, 0]), leaf_at([4096, 0, 0]));
    assert_eq!(neighbour(&t, [4096, 0, 0], [-1, 0, 0]), leaf_at([4095, 0, 0]));
    assert_eq!(neighbour(&t, [0, 0, 0], [-1, -1, -1]), leaf_at([-1, -1, -1]));
    assert_eq!(neighbour(&t, [-1, -1, -1], [1, 1, 1]), leaf_at([0, 0, 0]));
    assert_eq!(neighbour(&t, [0, 0, 0], [0, 1, 0]), Location::Background);
    assert!(matches!(neighbour(&t, [120, 0, 0], [1, 0, 0]), Location::Tile(_, TileLevel::Upper)));
}

#[test]
fn neighbours_beyond_the_coordinate_range_are_the_background() {
    let (t, _) = commit_with(&Topology::new(), |e| {
        e.activate([i32::MAX, i32::MIN, 0]).unwrap();
        e.activate([i32::MAX - 8, i32::MIN, 0]).unwrap();
    });
    let at = [i32::MAX, i32::MIN, 0];
    assert_eq!(neighbour(&t, at, [1, 0, 0]), Location::Background);
    assert_eq!(neighbour(&t, at, [0, -1, 0]), Location::Background);
    assert_eq!(neighbour(&t, at, [-1, 0, 0]), t.locate([i32::MAX - 8, i32::MIN, 0]));
}

/// A path last used with another topology answers as a new one would, where it named
/// that topology's nodes.
#[test]
fn a_path_used_with_another_topology_answers_as_a_new_one() {
    let empty = Topology::new();
    let mut e = empty.edit();
    for k in 0..20 {
        e.activate([k * 128, 0, 0]).unwrap();
    }
    let many = e.commit().unwrap().0;
    let mut e = empty.edit();
    e.activate([19 * 128 + 8, 0, 0]).unwrap();
    let one = e.commit().unwrap().0;
    let mut path = Path::default();
    assert!(matches!(many.locate_on(&mut path, [19 * 128, 0, 0]), Location::Leaf(_)));
    for v in [[19 * 128 + 8, 0, 0], [19 * 128, 0, 0], [0, 0, 0]] {
        assert_eq!(one.locate_on(&mut path, v), one.locate(v), "at {v:?}");
    }
}
