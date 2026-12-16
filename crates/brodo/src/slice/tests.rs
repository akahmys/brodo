use super::*;
use crate::tree::TileLevel;

fn draw(map: ColorMap) -> Result<Image, SliceError> {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let f = Field::new(&t, 1.0_f32);
    render(&t, &f, Slice::new(Axis::Z, 0, [0, 0], [7, 7]), map)
}

#[test]
fn a_colour_map_with_no_usable_range_is_refused() {
    for map in [
        ColorMap::Diverging { limit: 0.0 },
        ColorMap::Diverging { limit: -1.0 },
        ColorMap::Diverging { limit: f64::NAN },
        ColorMap::Diverging { limit: f64::INFINITY },
        ColorMap::Sequential { min: 1.0, max: 1.0 },
        ColorMap::Sequential { min: 2.0, max: 1.0 },
        ColorMap::Sequential { min: f64::NAN, max: 1.0 },
        ColorMap::Sequential { min: 0.0, max: f64::INFINITY },
    ] {
        // By text, since a NaN is not equal to itself.
        let refused = match draw(map) {
            Err(SliceError::BadColorMap(m)) => format!("{m:?}"),
            other => format!("{other:?}"),
        };
        assert_eq!(refused, format!("{map:?}"));
    }
}

#[test]
fn a_colour_map_with_a_range_draws() {
    for map in [ColorMap::Diverging { limit: 3.0 }, ColorMap::Sequential { min: -1.0, max: 1.0 }] {
        assert_eq!(draw(map).unwrap().rgba.len(), 8 * 8 * 4, "{map:?}");
    }
}

#[test]
fn a_range_too_large_to_hold_is_refused() {
    let t = Topology::new();
    let f = Field::new(&t, 1.0_f32);
    let map = ColorMap::Diverging { limit: 3.0 };
    // 2^32 pixels wide, beyond a u32 width; 2^31 - 2 square, beyond any memory; and
    // 2^24 square, its pixels beyond memory though its width and height are not.
    let ranges =
        [([i32::MIN, 0], [i32::MAX, 0]), ([0, 0], [i32::MAX - 2; 2]), ([0, 0], [(1 << 24) - 1; 2])];
    for (min, max) in ranges {
        let got = render(&t, &f, Slice { axis: Axis::Z, position: 0, min, max }, map);
        assert!(matches!(got, Err(SliceError::TooLarge)), "{max:?}: {got:?}");
    }
}

#[test]
fn a_range_empty_along_one_axis_is_refused() {
    let t = Topology::new();
    let f = Field::new(&t, 1.0_f32);
    let map = ColorMap::Diverging { limit: 3.0 };
    for (min, max) in [([0, 0], [-1, 7]), ([0, 0], [7, -1])] {
        let got = render(&t, &f, Slice { axis: Axis::Z, position: 0, min, max }, map);
        assert!(matches!(got, Err(SliceError::EmptyRange)), "{max:?}: {got:?}");
    }
}

/// Two neighbours of equal size and opposite sign are both on the contour: neither is
/// nearer zero, so leaving either out would break the line.
#[test]
fn equal_and_opposite_neighbours_are_both_on_the_contour() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let mut f = Field::new(&t, 2.0_f32);
    let n = t.leaf_numbers().next().unwrap();
    let leaf = f.leaf_mut(&t, n).unwrap();
    leaf.fill(2.0);
    (leaf[0], leaf[1]) = (0.5, -0.5);
    let slice = Slice::new(Axis::Z, 0, [0, 0], [7, 7]);
    let image = render(&t, &f, slice, ColorMap::Diverging { limit: 3.0 }).unwrap();
    // Rows run from the top, so y = 0 is the last of eight.
    let rgb = |x: usize| &image.rgba[(7 * 8 + x) * 4..(7 * 8 + x) * 4 + 3];
    assert_eq!((rgb(0), rgb(1)), (&CONTOUR[..], &CONTOUR[..]));
    assert_ne!(rgb(2), &CONTOUR[..]);
}

/// Where a leaf's voxel far from zero meets a tile's value near it, of the other sign,
/// the tile's voxel is on the contour, so that the line does not break at the leaf's
/// edge.
#[test]
fn a_tile_nearer_zero_than_its_leaf_neighbour_is_on_the_contour() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    e.add_tile(TileLevel::Lower, [8, 0, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let mut f = Field::new(&t, 5.0_f32);
    let tile = t.tile_numbers().next().unwrap();
    f.set_tile(&t, tile, -0.1).unwrap();
    let slice = Slice::new(Axis::Z, 0, [0, 0], [15, 7]);
    let image = render(&t, &f, slice, ColorMap::Diverging { limit: 6.0 }).unwrap();
    // The bottom row, y = 0: x = 7 the leaf's last voxel at 5, x = 8 the tile's first.
    let rgb = |x: usize| &image.rgba[(7 * 16 + x) * 4..(7 * 16 + x) * 4 + 3];
    assert_ne!(rgb(7), &CONTOUR[..]);
    assert_eq!(rgb(8), &CONTOUR[..]);
    assert_ne!(rgb(9), &CONTOUR[..]);
}

/// A sequential map runs from dark at `min` through the middle colour to light at
/// `max`, wherever the range lies.
#[test]
fn a_sequential_map_spans_its_range() {
    let map = ColorMap::Sequential { min: 10.0, max: 30.0 };
    let at = |c: [f64; 3]| lerp(c, c, 0.0);
    let dark = at(DARK);
    assert_eq!(color(map, 10.0), dark);
    assert_eq!(color(map, 5.0), dark);
    assert_eq!(color(map, 20.0), at(MIDDLE));
    assert_eq!(color(map, 30.0), at(LIGHT));
    assert_eq!(color(map, 25.0), lerp(MIDDLE, LIGHT, 0.5));
}

/// A range wider than an f64 holds, which a map takes, spans it as any other: the extremes
/// at its ends, zero at its middle, and no value as black, the contour's colour.
#[test]
fn a_sequential_map_wider_than_an_f64_spans_its_range() {
    let map = ColorMap::Sequential { min: -f64::MAX, max: f64::MAX };
    let at = |c: [f64; 3]| lerp(c, c, 0.0);
    assert_eq!(color(map, -f64::MAX), at(DARK));
    assert_eq!(color(map, 0.0), at(MIDDLE));
    assert_eq!(color(map, f64::MAX), at(LIGHT));
    assert_eq!(color(map, f64::INFINITY), at(LIGHT));
    assert_eq!(color(map, f64::MAX / 2.0), lerp(MIDDLE, LIGHT, 0.5));
    let tiny = ColorMap::Sequential { min: 0.0, max: 5e-324 };
    assert_eq!(color(tiny, 5e-324), at(LIGHT));
}

/// Zeros beside positive values, and beside each other, are not on the contour: zero
/// counts with the positive side, so no sign changes there.
#[test]
fn zeros_among_positives_are_off_the_contour() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let mut f = Field::new(&t, 2.0_f32);
    let n = t.leaf_numbers().next().unwrap();
    let leaf = f.leaf_mut(&t, n).unwrap();
    leaf.fill(2.0);
    (leaf[0], leaf[1]) = (0.0, 0.0);
    let slice = Slice::new(Axis::Z, 0, [0, 0], [7, 7]);
    let image = render(&t, &f, slice, ColorMap::Diverging { limit: 3.0 }).unwrap();
    for x in [0, 1] {
        let at = (7 * 8 + x) * 4;
        assert_eq!(&image.rgba[at..at + 3], &lerp(WHITE, WHITE, 0.0)[..], "pixel {x}");
    }
}
