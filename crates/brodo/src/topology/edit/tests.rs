use super::*;
use crate::topology::tests::commit_with;

#[test]
fn what_an_edit_puts_where_it_removed_a_leaf_holds_the_background() {
    // The leaf at the regions' origin, where each new tile's source is looked for.
    let (t, _) = commit_with(&Topology::new(), |e| {
        e.activate([0, 0, 0]).unwrap();
        e.activate([8, 0, 0]).unwrap();
    });
    for level in [TileLevel::Lower, TileLevel::Upper, TileLevel::Root] {
        let (after, remap) = commit_with(&t, |e| {
            e.deactivate([0, 0, 0]).unwrap();
            if level != TileLevel::Lower {
                e.deactivate([8, 0, 0]).unwrap();
            }
            e.add_tile(level, [0, 0, 0]).unwrap();
        });
        assert_eq!(after.tile(TileNumber(0)), Ok((level, [0; 3])));
        assert_eq!(remap.tile_sources(), [TileSource::Background], "{level:?}");
    }
    // A leaf removed and made again.
    let (_, remap) = commit_with(&t, |e| {
        e.deactivate([0, 0, 0]).unwrap();
        e.activate([0, 0, 0]).unwrap();
    });
    assert_eq!(remap.leaf_sources(), [LeafSource::Background, LeafSource::Leaf(LeafNumber(1))]);
}

#[test]
fn a_commit_leaves_the_old_topology_as_it_was() {
    let (t1, _) = commit_with(&Topology::new(), |e| {
        e.activate([0, 0, 0]).unwrap();
    });
    let (t2, r) = commit_with(&t1, |e| {
        e.activate([-1, 0, 0]).unwrap();
        e.add_tile(TileLevel::Lower, [16, 0, 0]).unwrap();
    });
    assert_eq!(t1.leaf_count(), 1);
    assert_eq!(t1.locate([-1, 0, 0]), Location::Background);
    assert_eq!(t2.leaf_count(), 2);
    assert_ne!(t1.stamp(), t2.stamp());
    assert_eq!(r.leaf_sources(), &[LeafSource::Background, LeafSource::Leaf(LeafNumber(0))]);
    assert_eq!(r.tile_sources(), &[TileSource::Background]);
}

#[test]
fn a_commit_keeps_no_arena_entry_a_merge_left() {
    let (t1, _) = commit_with(&Topology::new(), |e| {
        for x in 0..32 {
            e.activate([x * 8, 0, 0]).unwrap();
        }
    });
    let (t2, _) = commit_with(&t1, |e| {
        for x in 0..16 {
            e.merge(TileLevel::Lower, [x * 8, 0, 0]).unwrap();
        }
    });
    assert_eq!(t1.tree.arena_lens(), [1, 2, 32]);
    assert_eq!(t2.tree.arena_lens(), [1, 2, 16]);
    assert_eq!((t2.leaf_count(), t2.tile_count()), (16, 16));
}

#[test]
fn a_split_records_the_tile_each_new_part_came_from() {
    let (t1, _) = commit_with(&Topology::new(), |e| {
        e.add_tile(TileLevel::Upper, [0, 0, 0]).unwrap();
    });
    let (t2, r) = commit_with(&t1, |e| e.split_tile([9, 0, 0]).unwrap());
    assert_eq!(t2.leaf_count(), 1);
    assert_eq!(t2.tile_count(), 4095);
    assert_eq!(r.leaf_sources(), &[LeafSource::Split(TileNumber(0))]);
    assert!(r.tile_sources().iter().all(|s| *s == TileSource::Tile(TileNumber(0))));
}

/// An upper-level tile merged where the old lower node held leaves, but none at its
/// origin, merges them; held here as well as by `remap_reference`, since these tests run
/// first and a mutant taking the walk for every tile fails here before the slower ones
/// time out (TESTING.md T11).
#[test]
fn a_merge_whose_origin_was_empty_merges_the_leaves() {
    let (t, _) = commit_with(&Topology::new(), |e| {
        for i in 1..4096 {
            e.activate([i % 16 * 8, i / 16 % 16 * 8, i / 256 * 8]).unwrap();
        }
    });
    let (_, remap) = commit_with(&t, |e| {
        e.activate([0, 0, 0]).unwrap();
        e.merge(TileLevel::Upper, [0, 0, 0]).unwrap();
    });
    assert!(matches!(remap.tile_sources(), [TileSource::Merged(_)]), "{:?}", remap.tile_sources());
}
