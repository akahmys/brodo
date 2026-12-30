//! Unit tests of `levels.rs` (TESTING.md T1).

use super::*;

#[test]
fn an_octant_and_the_leaf_over_it_name_each_other() {
    for o in [[0, 0, 0], [-8, 16, 1 << 29], [-(1 << 30), 0, (1 << 30) - 8]] {
        for k in 0..OCTANTS {
            let over = child_origin(o, k).unwrap();
            assert_eq!(over.map(|c| c.rem_euclid(8)), [0; 3]);
            assert_eq!((leaf_at(coarser(over, 1)), octant(coarser(over, 1))), (o, k));
        }
    }
    assert_eq!(child_origin([1 << 30, 0, 0], 0), None);
}

#[test]
fn a_voxel_is_halved_rounding_down_for_any_number_of_steps() {
    assert_eq!(coarser([5, -5, -1], 1), [2, -3, -1]);
    assert_eq!(coarser([7, i32::MIN, i32::MAX], 0), [7, i32::MIN, i32::MAX]);
    for steps in [31, 32, usize::MAX] {
        assert_eq!(coarser([i32::MAX, i32::MIN, -1], steps), [0, -1, -1]);
    }
}
