use super::*;

#[test]
fn an_arena_holds_no_more_entries_than_a_u32_counts() {
    let last = u32::MAX as usize - 1;
    assert_eq!(next_id(last, NodeKind::Leaf), Ok(u32::MAX - 1));
    assert_eq!(next_id(last + 1, NodeKind::Leaf), Err(TreeError::ArenaFull(NodeKind::Leaf)));
}

#[test]
fn negative_coordinates_round_down() {
    let mut t = Tree::new();
    assert_eq!(t.activate([-1, -1, -1]), Ok(Activation::Created));
    let Probe::Leaf(id) = t.probe([-1, -1, -1]) else { panic!() };
    assert_eq!(t.leaf_origin(id), Ok([-8, -8, -8]));
    assert_eq!(t.probe([-8, -8, -8]), Probe::Leaf(id));
    assert_eq!(t.probe([-9, -1, -1]), Probe::Background);
    assert_eq!(t.probe([0, 0, 0]), Probe::Background);
    assert_eq!(t.activate([-8, -2, -5]), Ok(Activation::Existing));
}

/// An upper node's places, x fastest, read from its masks: the order pentola's `label`
/// walks an upper node in, on which its labels rest.
#[test]
fn an_upper_nodes_places_run_x_fastest() {
    let mut t = Tree::new();
    assert_eq!(t.activate([128, 256, 384]), Ok(Activation::Created));
    assert_eq!(t.add_tile(TileLevel::Upper, [640, 0, 0]), Ok(()));
    let places = t.upper_places([0, 0, 0]);
    assert_eq!(places.len(), 32 * 32 * 32);
    assert_eq!(places[1 + 32 * (2 + 32 * 3)], Place::Child);
    assert_eq!(places[5], Place::Tile);
    assert_eq!(places.iter().filter(|p| **p != Place::Empty).count(), 2);
    assert!(t.upper_places([4096, 0, 0]).is_empty());
}

/// A lower node's places, x fastest, read from its masks, as pentola's `label` walks them;
/// none where no lower node holds the voxel.
#[test]
fn a_lower_nodes_places_run_x_fastest() {
    let mut t = Tree::new();
    assert_eq!(t.activate([8, 16, 24]), Ok(Activation::Created));
    assert_eq!(t.add_tile(TileLevel::Lower, [40, 0, 0]), Ok(()));
    let places = t.lower_places([0, 0, 0]);
    assert_eq!(places.len(), 16 * 16 * 16);
    assert_eq!(places[1 + 16 * (2 + 16 * 3)], Place::Child);
    assert_eq!(places[5], Place::Tile);
    assert_eq!(places.iter().filter(|p| **p != Place::Empty).count(), 2);
    assert!(t.lower_places([128, 0, 0]).is_empty());
    assert!(t.lower_places([4096, 0, 0]).is_empty());
}

#[test]
fn leaves_either_side_of_a_root_boundary_differ() {
    let mut t = Tree::new();
    assert_eq!(t.activate([4095, 0, 0]), Ok(Activation::Created));
    assert_eq!(t.activate([4096, 0, 0]), Ok(Activation::Created));
    assert_ne!(t.probe([4095, 0, 0]), t.probe([4096, 0, 0]));
    assert_eq!(t.leaf_count(), 2);
    let Probe::Leaf(id) = t.probe([4096, 7, 7]) else { panic!() };
    assert_eq!(t.leaf_origin(id), Ok([4096, 0, 0]));
}
