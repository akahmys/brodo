use super::*;
use crate::field::Field;
use crate::frozen::freeze;
use crate::topology::Topology;

/// Leaves and tiles of every level, in several root regions, some at negative
/// coordinates.
pub(super) fn mixed() -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    for v in [[0, 0, 0], [8, 0, 0], [-9, 130, 7], [5000, -4097, 64], [127, 127, 127]] {
        e.activate(v).unwrap();
    }
    e.add_tile(TileLevel::Lower, [16, 0, 0]).unwrap();
    e.add_tile(TileLevel::Upper, [128, 0, 0]).unwrap();
    e.add_tile(TileLevel::Root, [0, 8192, 0]).unwrap();
    e.add_tile(TileLevel::Root, [-8192, 0, 0]).unwrap();
    e.commit().unwrap().0
}

#[test]
fn a_tiles_place_in_a_view_names_its_entry_among_the_views_tiles() {
    // Tiles at every level, so that the view's order, by level, and the topology's, by
    // origin, differ (ADR-0042's amendment of 2026-12-16).
    let t = mixed();
    let mut f = Field::new(&t, 0_u32);
    for n in t.tile_numbers() {
        f.set_tile(&t, n, 100 + n.get()).unwrap();
    }
    let frozen = freeze(&t, &f).unwrap();
    let view = frozen.view::<u32>().unwrap();
    let r = view.regions().unwrap();
    let (thawed, values) = view.thaw().unwrap();
    let mut differ = false;
    for n in thawed.tile_numbers() {
        let (level, o) = thawed.tile(n).unwrap();
        let ViewLocation::Tile(p, at) = view.locate(o).unwrap() else { panic!("no tile at {o:?}") };
        assert_eq!(at, level);
        let (l, origin, value) = r.tiles()[p.get() as usize];
        assert_eq!((l, origin, value), (level, o, values.tile(&thawed, n).unwrap()));
        differ |= p.get() != n.get();
    }
    assert!(differ, "the two orders agree here, so the test shows nothing");
}

#[test]
fn walking_a_view_finds_the_topologys_leaves_and_tiles() {
    let t = mixed();
    let frozen = freeze(&t, &Field::new(&t, 0_u8)).unwrap();
    let view = frozen.view::<u8>().unwrap();
    let r = view.regions().unwrap();
    let leaves: Vec<Coord> = t.leaf_numbers().map(|n| t.leaf_origin(n).unwrap()).collect();
    assert_eq!(r.leaves(), leaves);
    let mut tiles: Vec<(TileLevel, Coord)> = r.tiles().iter().map(|(l, o, _)| (*l, *o)).collect();
    let mut want: Vec<(TileLevel, Coord)> = t.tile_numbers().map(|n| t.tile(n).unwrap()).collect();
    tiles.sort_by_key(|(_, o)| *o);
    want.sort_by_key(|(_, o)| *o);
    assert_eq!(tiles, want);
    for ((level, o, _), i) in r.tiles().iter().zip(0_u32..) {
        assert_eq!(view.locate(*o).unwrap(), ViewLocation::Tile(TilePlace(i), *level), "at {o:?}");
    }
}

#[test]
fn views_of_one_topology_share_it_whatever_their_type() {
    let t = mixed();
    let a = freeze(&t, &Field::new(&t, 0_u8)).unwrap();
    let b = freeze(&t, &Field::new(&t, [1.0_f32; 3])).unwrap();
    let mut e = t.edit();
    e.activate([300, 0, 0]).unwrap();
    let other = e.commit().unwrap().0;
    let c = freeze(&other, &Field::new(&other, 0_u8)).unwrap();
    let (a, b, c) =
        (a.view::<u8>().unwrap(), b.view::<[f32; 3]>().unwrap(), c.view::<u8>().unwrap());
    assert!(a.same_topology(&b));
    assert!(!a.same_topology(&c));
}
