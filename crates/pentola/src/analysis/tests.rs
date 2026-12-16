use super::*;

#[test]
fn more_units_than_a_u32_numbers_are_refused_before_any_is_made() {
    // The outside, 512 units a leaf and one a tile: 2^23 - 1 leaves leave 511 units.
    let leaves = (1 << 23) - 1;
    assert!(fits_units(leaves, 510).is_ok());
    assert!(matches!(fits_units(leaves, 511), Err(AnalysisError::TooLarge)));
    assert!(matches!(fits_units(1 << 23, 0), Err(AnalysisError::TooLarge)));
}
use brodo::topology::TopologyEditor;

fn topology(edit: impl FnOnce(&mut TopologyEditor<'_>)) -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    edit(&mut e);
    e.commit().unwrap().0
}

fn positive(v: f32) -> bool {
    v > 0.0
}

/// Labelling a small grid ends: a mutant that makes it loop for ever fails here within a
/// minute, in the first test binary. This test's name and the next's sort before those of
/// the tests that would only wait for it, since libtest starts tests in the order of their
/// names, as many at once as the machine has threads, four on GitHub Actions (TESTING.md
/// T11).
#[test]
fn a_box_of_a_leaf_and_a_tile_is_labelled_in_time() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let t = topology(|e| {
            e.activate([0, 0, 0]).unwrap();
            e.add_tile(TileLevel::Lower, [8, 0, 0]).unwrap();
        });
        let f = Field::new(&t, 1.0_f32);
        tx.send(label(&t, &f, positive, Connectivity::Six).map(|l| l.count())).unwrap_or(());
    });
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(60)), Ok(Ok(1)));
}

/// Labelling a leaf in each of 16 root regions ends at once: the walk takes an upper node's empty places whole,
/// and a mutant that split each of them into its 4096 lower places, the same labels
/// found by 10⁸ more steps, fails here, in the first test binary (TESTING.md T11).
#[test]
fn a_bare_leaf_in_each_of_16_root_regions_is_labelled_in_time() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // A leaf in each of 16 root regions, each holding an upper node of 32 767
        // empty places.
        let t = topology(|e| {
            for i in 0..16 {
                e.activate([4096 * i, 0, 0]).unwrap();
            }
        });
        let mut f = Field::new(&t, -1.0_f32);
        for n in t.leaf_numbers() {
            f.leaf_mut(&t, n).unwrap().fill(1.0);
        }
        tx.send(label(&t, &f, positive, Connectivity::Six).map(|l| l.count())).unwrap_or(());
    });
    let got = rx.recv_timeout(std::time::Duration::from_secs(20));
    assert!(matches!(got, Ok(Ok(16))), "{got:?}");
}

#[test]
fn background_enclosed_by_leaves_is_apart_from_the_outside() {
    // A shell of leaves one region thick around the region at the origin.
    let t = topology(|e| {
        for i in 0..27 {
            let d = [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1];
            if d != [0, 0, 0] {
                e.activate(d.map(|c| c * 8)).unwrap();
            }
        }
    });
    let mut f = Field::new(&t, 1.0_f32);
    for n in t.leaf_numbers().collect::<Vec<_>>() {
        f.leaf_mut(&t, n).unwrap().fill(-1.0);
    }
    let l = label(&t, &f, positive, Connectivity::TwentySix).unwrap();
    assert_eq!(l.count(), 2);
    let inside = l.label_at(&t, [3, 3, 3]).unwrap();
    let outside = l.label_at(&t, [100, 0, 0]).unwrap();
    assert_ne!(inside, outside);
    // In the upper node, in no lower node: each of its lower regions is a unit.
    for v in [[200, 200, 200], [4000, 300, 2000]] {
        assert_eq!(l.label_at(&t, v), Ok(outside), "{v:?}");
    }
    assert!(!l.reaches_outside(inside) && l.reaches_outside(outside));
    assert_eq!(l.label_at(&t, [-8, 0, 0]).unwrap(), Label::Excluded);
}

#[test]
fn six_and_twenty_six_neighbours_are_one_step_away() {
    for (conn, n) in [(Connectivity::Six, 6), (Connectivity::TwentySix, 26)] {
        let o = conn.offsets();
        assert_eq!(o.len(), n, "{conn:?}");
        assert!(o.iter().all(|d| *d != [0, 0, 0] && d.iter().all(|c| c.abs() <= 1)));
    }
}

/// Voxels in an upper node's empty places, where no lower node is, are labelled through
/// the node's own empty units, not the root's: here they are the outside's, and a
/// flood from one reaches it. Eight leaves that do not meet the condition number the
/// first 4096 units after the outside, so a unit miscounted from an empty place's lands
/// among them, excluded.
#[test]
fn an_upper_nodes_empty_places_are_the_outsides() {
    let t = topology(|e| {
        for x in 0..8 {
            e.activate([x * 8, 0, 0]).unwrap();
        }
    });
    let mut f = Field::new(&t, 1.0_f32);
    for n in t.leaf_numbers().collect::<Vec<_>>() {
        f.leaf_mut(&t, n).unwrap().fill(-1.0);
    }
    let l = label(&t, &f, positive, Connectivity::Six).unwrap();
    let far = l.label_at(&t, [1_000_000, 0, 0]).unwrap();
    assert_ne!(far, Label::Excluded);
    for v in [[130, 0, 0], [500, 300, 200], [4095, 4095, 4095]] {
        assert_eq!(l.label_at(&t, v), Ok(far), "{v:?}");
    }
    let fill = flood_fill(&t, &f, positive, Connectivity::Six, [500, 300, 200]).unwrap();
    assert!(fill.reaches_outside());
    assert!(fill.contains(&t, [64, 0, 0]).unwrap() && !fill.contains(&t, [63, 0, 0]).unwrap());
}

#[test]
fn a_corner_joins_under_26_and_not_under_6() {
    let t = topology(|e| {
        e.activate([0, 0, 0]).unwrap();
    });
    let mut f = Field::new(&t, -1.0_f32);
    let n = t.leaf_numbers().next().unwrap();
    let leaf = f.leaf_mut(&t, n).unwrap();
    leaf.fill(-1.0);
    leaf[0] = 1.0;
    leaf[1 + 8 + 64] = 1.0;
    assert_eq!(label(&t, &f, positive, Connectivity::Six).unwrap().count(), 2);
    assert_eq!(label(&t, &f, positive, Connectivity::TwentySix).unwrap().count(), 1);
}

#[test]
fn root_tiles_can_enclose_a_root_region() {
    let t = topology(|e| {
        for i in 0..27 {
            let d = [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1];
            if d != [0, 0, 0] {
                e.add_tile(TileLevel::Root, d.map(|c| c * 4096)).unwrap();
            }
        }
    });
    let f = Field::new(&t, 1.0_f32);
    let mut f = f;
    for n in t.tile_numbers().collect::<Vec<_>>() {
        f.set_tile(&t, n, -1.0).unwrap();
    }
    let l = label(&t, &f, positive, Connectivity::Six).unwrap();
    let centre = l.label_at(&t, [100, 100, 100]).unwrap();
    let far = l.label_at(&t, [1_000_000, 0, 0]).unwrap();
    assert_eq!(l.count(), 2);
    assert!(!l.reaches_outside(centre) && l.reaches_outside(far));
}

/// Keys far apart along every axis, a leaf and root tiles, are labelled, each its own
/// component, and the regions between and beyond them the outside's: a grid of the
/// root's regions compressed around them would hold some 180³ cells, past the 2²² once
/// refused (ADR-0013's amendment of 2026-11-11).
#[test]
fn keys_scattered_along_every_axis_are_labelled() {
    let at = |i: i32| [i * 4 * 4096, (44 - i) * 5 * 4096, (i * 7 % 45) * 6 * 4096];
    let t = topology(|e| {
        e.activate(at(0)).unwrap();
        for i in 1..45 {
            e.add_tile(TileLevel::Root, at(i)).unwrap();
        }
    });
    let mut f = Field::new(&t, -1.0_f32);
    for n in t.tile_numbers().collect::<Vec<_>>() {
        f.set_tile(&t, n, 1.0).unwrap();
    }
    let n = t.leaf_numbers().next().unwrap();
    f.leaf_mut(&t, n).unwrap()[0] = 1.0;
    for conn in [Connectivity::Six, Connectivity::TwentySix] {
        let l = label(&t, &f, positive, conn).unwrap();
        assert_eq!(l.count(), 45, "{conn:?}");
        assert_ne!(l.label_at(&t, at(0)).unwrap(), l.label_at(&t, at(1)).unwrap());
        let inv = label(&t, &f, |v| v < 0.0, conn).unwrap();
        let far = inv.label_at(&t, [-2_000_000_000, 0, 0]).unwrap();
        assert!(inv.reaches_outside(far));
        for v in [[4096 * 3 + 4000, 4096 * 7, 4096 * 11], at(0).map(|c| c + 4095)] {
            assert_eq!(inv.label_at(&t, v), Ok(far), "{v:?} {conn:?}");
        }
    }
}

/// Two root regions enclosed by root tiles that touch only along an edge, in each
/// plane, or at a corner, are one component under 26-connectivity and two under 6,
/// neither the outside's.
#[test]
fn root_regions_touching_at_an_edge_or_a_corner_join_under_26_only() {
    // Along an edge in each plane, each way, and at a corner.
    let pairs = [
        [[1, 1, 1], [2, 2, 1]],
        [[2, 1, 1], [1, 2, 1]],
        [[1, 1, 1], [1, 2, 2]],
        [[1, 2, 1], [1, 1, 2]],
        [[1, 1, 1], [2, 1, 2]],
        [[2, 1, 1], [1, 1, 2]],
        [[1, 1, 1], [2, 2, 2]],
        [[2, 2, 1], [1, 1, 2]],
    ];
    for holes in pairs {
        let t = topology(|e| {
            for i in 0..64 {
                let c = [i % 4, i / 4 % 4, i / 16];
                if !holes.contains(&c) {
                    e.add_tile(TileLevel::Root, c.map(|v| v * 4096)).unwrap();
                }
            }
        });
        let mut f = Field::new(&t, 1.0_f32);
        for n in t.tile_numbers().collect::<Vec<_>>() {
            f.set_tile(&t, n, -1.0).unwrap();
        }
        let in_hole = |h: [i32; 3]| h.map(|v| v * 4096 + 9);
        for (conn, count) in [(Connectivity::Six, 3), (Connectivity::TwentySix, 2)] {
            let l = label(&t, &f, positive, conn).unwrap();
            assert_eq!(l.count(), count, "{conn:?} {holes:?}");
            let a = l.label_at(&t, in_hole(holes[0])).unwrap();
            let b = l.label_at(&t, in_hole(holes[1])).unwrap();
            assert_eq!(a == b, conn == Connectivity::TwentySix, "{holes:?}");
            assert!(!l.reaches_outside(a) && !l.reaches_outside(b));
        }
    }
}

#[test]
fn tiles_join_what_touches_them() {
    let t = topology(|e| {
        e.add_tile(TileLevel::Upper, [0, 0, 0]).unwrap();
        e.activate([128, 0, 0]).unwrap();
        e.add_tile(TileLevel::Lower, [200, 0, 0]).unwrap();
    });
    let mut f = Field::new(&t, -1.0_f32);
    for n in t.tile_numbers().collect::<Vec<_>>() {
        f.set_tile(&t, n, 1.0).unwrap();
    }
    let n = t.leaf_numbers().next().unwrap();
    f.leaf_mut(&t, n).unwrap()[8 * 3 + 64 * 5] = 1.0;
    let fill = flood_fill(&t, &f, positive, Connectivity::Six, [5, 3, 5]).unwrap();
    assert!(fill.contains(&t, [128, 3, 5]).unwrap(), "the leaf voxel on the tile's face");
    assert!(!fill.contains(&t, [129, 3, 5]).unwrap());
    assert!(!fill.contains(&t, [200, 0, 0]).unwrap(), "the far tile is apart");
    assert!(!fill.reaches_outside());
    // A seed that does not meet the condition holds nothing, not even itself or the other
    // voxels that do not meet it (W5 of P5's review).
    let none = flood_fill(&t, &f, positive, Connectivity::Six, [129, 3, 5]).unwrap();
    assert_eq!(none.label(), Label::Excluded);
    for v in [[129, 3, 5], [130, 0, 0], [5000, 0, 0]] {
        assert!(!none.contains(&t, v).unwrap(), "{v:?}");
    }
    let (t2, _) = t.edit().commit().unwrap();
    for flood in [&fill, &none] {
        assert_eq!(
            flood.contains(&t2, [0, 0, 0]),
            Err(AnalysisError::Field(FieldError::StaleField))
        );
    }
}

/// A node's empty places are a unit for each run along x, not each place: a leaf alone in
/// its upper node makes the outside, its voxels' one component, the root's runs, at most
/// 27, and a run for each row of its upper node, 32², and of its lower node, 16², where
/// each of their 32³ and 16³ places was a unit (ADR-0013's amendment of 2026-12-16). Their
/// regions are the upper node's voxels but the leaf's, each once.
#[test]
fn a_nodes_empty_places_are_a_unit_for_each_run() {
    let t = topology(|e| {
        e.activate([0, 0, 0]).unwrap();
    });
    let l = label(&t, &Field::new(&t, 1.0_f32), positive, Connectivity::Six).unwrap();
    let units = l.labels.len();
    assert!(units <= 2 + 27 + 32 * 32 + 16 * 16, "{units} units");
    assert_eq!(l.count(), 1);
    let regions: Vec<_> = l.empty_regions().collect();
    assert!(regions.iter().all(|(_, _, x)| *x == Label::Component(0)));
    let voxels = |lo: [i64; 3], hi: [i64; 3]| (0..3).map(|k| hi[k] - lo[k] + 1).product::<i64>();
    let inside: i64 = regions
        .iter()
        .filter(|(lo, hi, _)| lo.iter().chain(hi).all(|c| (0..4096).contains(c)))
        .map(|(lo, hi, _)| voxels(*lo, *hi))
        .sum();
    assert_eq!(inside, 4096_i64.pow(3) - 512);
}
