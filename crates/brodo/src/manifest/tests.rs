use super::*;

/// `from_index` and `from_delta` give back each direction from its number and its step,
/// and nothing for a number from 26 on, the step of none, or a step beyond one leaf.
#[test]
fn a_direction_is_made_from_its_number_and_its_step() {
    for o in Offset::all() {
        assert_eq!(Offset::from_index(o.index()), Some(o));
        assert_eq!(Offset::from_delta(o.delta()), Some(o));
    }
    assert_eq!([26, 27, 255, 256, usize::MAX].map(Offset::from_index), [None; 5]);
    let refused = [[0, 0, 0], [2, 0, 0], [0, -2, 0], [0, 0, i32::MAX], [i32::MIN, 1, 1]];
    assert_eq!(refused.map(Offset::from_delta), [None; 5]);
}

#[test]
fn directions_cover_the_block_but_its_centre() {
    let deltas: Vec<[i32; 3]> = Offset::all().map(Offset::delta).collect();
    assert_eq!(deltas.len(), 26);
    assert_eq!(deltas[0], [-1, -1, -1]);
    assert_eq!(deltas[1], [0, -1, -1]);
    assert_eq!(deltas[12], [-1, 0, 0]);
    assert_eq!(deltas[13], [1, 0, 0]);
    assert_eq!(deltas[25], [1, 1, 1]);
    assert!(!deltas.contains(&[0, 0, 0]));
    let mut sorted = deltas.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), 26);
    for d in Offset::all() {
        assert_eq!(d.opposite().delta(), d.delta().map(|c| -c));
        assert_eq!(d.opposite().opposite(), d);
    }
}

#[test]
fn a_step_beyond_the_coordinate_range_is_nothing() {
    assert_eq!(step([i32::MAX - 7, 0, 0], [1, 0, 0]), None);
    assert_eq!(step([i32::MIN, 0, 0], [-1, 0, 0]), None);
    assert_eq!(step([0, 0, 0], [-1, 1, 0]), Some([-8, 8, 0]));
}

#[test]
fn a_location_is_eight_bytes() {
    // The figure ADR-0014's amendment of 2026-12-13 quotes: 26 `Location`s are 208 bytes.
    assert_eq!(size_of::<Location>(), 8);
    assert_eq!(size_of::<[Location; DIRECTIONS]>(), 208);
}

#[test]
fn a_row_is_112_bytes() {
    // The figure ADR-0014's amendment of 2026-12-13 quotes for a row: 26 numbers of 4
    // bytes and a `u64` of their kinds.
    assert_eq!(size_of::<Row>(), 112);
}
