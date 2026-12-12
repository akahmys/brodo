use super::*;
use crate::tree::TileLevel;

#[test]
fn a_grid_shows_its_topology_and_field() {
    let s = format!("{:?}", Grid::new(1.5_f32));
    assert!(s.starts_with("Grid {") && s.contains("topology:") && s.contains("1.5"), "{s}");
    assert!(s.ends_with(".. }"), "{s}");
}

#[test]
fn a_grid_writes_its_leaves_in_parallel_and_its_tiles() {
    let mut g = Grid::new(0_u32);
    g.edit(|e| {
        e.activate([0, 0, 0])?;
        e.activate([8, 0, 0])?;
        e.add_tile(TileLevel::Lower, [16, 0, 0])
    })
    .unwrap();
    g.par_update_leaves(|t, n, values| {
        let o = t.leaf_origin(n)?;
        values.fill(o[0].cast_unsigned() + 1);
        Ok::<(), GridError>(())
    })
    .unwrap();
    let n = g.topology().tile_numbers().next().unwrap();
    g.set_tile(n, 7).unwrap();
    let leaf = g.topology().leaf_numbers().nth(1).unwrap();
    g.leaf_mut(leaf).unwrap()[1] = 5;
    let at = |v| g.value_at(v).unwrap();
    assert_eq!([at([0, 0, 0]), at([8, 0, 0]), at([9, 0, 0]), at([20, 0, 0])], [1, 9, 5, 7]);
}

#[test]
fn an_edit_keeps_the_values_and_a_refused_one_changes_nothing() {
    let mut g = Grid::new(1.5_f32);
    g.edit(|e| e.add_tile(TileLevel::Lower, [0, 0, 0])).unwrap();
    let n = g.topology().tile_numbers().next().unwrap();
    g.set_tile(n, -2.0).unwrap();
    g.edit(|e| e.split_tile([3, 3, 3])).unwrap();
    assert_eq!(g.topology().leaf_count(), 1);
    assert_eq!(g.value_at([3, 3, 3]).map(f32::to_bits), Ok((-2.0_f32).to_bits()));
    assert_eq!(g.value_at([8, 0, 0]).map(f32::to_bits), Ok(1.5_f32.to_bits()));
    let before = g.topology().leaf_count();
    let refused = g.edit(|e| {
        e.activate([100, 0, 0])?;
        e.split_tile([500, 0, 0])
    });
    assert_eq!(refused, Err(GridError::Tree(TreeError::NotATile([500, 0, 0]))));
    assert_eq!(g.topology().leaf_count(), before);
    assert_eq!(g.value_at([3, 3, 3]).map(f32::to_bits), Ok((-2.0_f32).to_bits()));
}

#[test]
fn a_removed_root_tile_leaves_the_background_and_a_tile_added_again_takes_none_of_it() {
    let mut g = Grid::new(0_u32);
    g.edit(|e| e.add_tile(TileLevel::Root, [0, 0, 0])).unwrap();
    let n = g.topology().tile_numbers().next().unwrap();
    g.set_tile(n, 9).unwrap();
    assert_eq!(g.edit(|e| e.remove_tile([5, 6, 7])), Ok(TileLevel::Root));
    assert_eq!((g.topology().tile_count(), g.topology().leaf_count()), (0, 0));
    assert_eq!(g.value_at([4095, 0, 0]), Ok(0));
    g.edit(|e| e.add_tile(TileLevel::Root, [0, 0, 0])).unwrap();
    g.set_tile(g.topology().tile_numbers().next().unwrap(), 9).unwrap();
    g.edit(|e| {
        e.remove_tile([0, 0, 0])?;
        e.add_tile(TileLevel::Upper, [0, 0, 0])?;
        e.activate([200, 0, 0]).map(|_| ())
    })
    .unwrap();
    assert_eq!([g.value_at([1, 1, 1]), g.value_at([200, 0, 0])], [Ok(0), Ok(0)]);
    let refused = g.edit(|e| e.remove_tile([300, 0, 0]));
    assert_eq!(refused, Err(GridError::Tree(TreeError::NotATile([300, 0, 0]))));
}

#[test]
fn a_grid_is_made_from_its_parts_and_takes_a_remap() {
    let mut g = Grid::new(1_u8);
    g.edit(|e| e.activate([0, 0, 0]).map(|_| ())).unwrap();
    g.leaf_mut(g.topology().leaf_numbers().next().unwrap()).unwrap()[0] = 5;
    let (t, f, rule) = g.clone().into_parts();
    let again = Grid::from_parts(t.clone(), f.clone(), Arc::clone(&rule)).unwrap();
    assert_eq!(again.value_at([0, 0, 0]), Ok(5));
    let other = Topology::new();
    assert_eq!(
        Grid::from_parts(other, f.clone(), Arc::clone(&rule)).err(),
        Some(FieldError::StaleField)
    );
    // A commit's remap from the grid's topology: the values follow it.
    let mut ed = t.edit();
    ed.activate([8, 0, 0]).unwrap();
    let (bigger, remap) = ed.commit().unwrap();
    assert!(bigger.leaf_count() > 1);
    let want = f.remap(&remap, &*rule).unwrap();
    g.replace(bigger.clone(), &remap).unwrap();
    for v in [[0, 0, 0], [8, 0, 0], [100, 0, 0]] {
        assert_eq!(g.value_at(v), want.value_at(&bigger, v));
    }
    // A remap from another topology changes nothing.
    let before = g.topology().leaf_count();
    assert_eq!(g.replace(Topology::new(), &remap), Err(FieldError::StaleField));
    assert_eq!(g.topology().leaf_count(), before);
}
