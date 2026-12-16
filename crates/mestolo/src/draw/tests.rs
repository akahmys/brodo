use super::*;

#[test]
fn a_slice_of_the_most_pixels_is_drawn_and_one_more_row_refused() {
    // 2¹³ × 2¹³ pixels is 2²⁶, from −4096 to 4095 on each side.
    assert!(size([-4096, -4096], [4095, 4095]).is_ok());
    assert!(matches!(
        size([-4096, -4096], [4095, 4096]),
        Err(MestoloError::ImageTooLarge { width: 8192, height: 8193, most: MOST_PIXELS })
    ));
    assert!(matches!(
        size([0, -8192], [8191, 0]),
        Err(MestoloError::ImageTooLarge { width: 8192, height: 8193, .. })
    ));
}

#[test]
fn a_level_set_diverges_at_its_band_and_another_grid_runs_over_its_values() {
    let seq = |min, max| ColorMap::Sequential { min, max };
    assert_eq!(color_map(true, -3.0, Some(-3.0), Some(3.0)), ColorMap::Diverging { limit: 3.0 });
    assert_eq!(color_map(false, 3.0, Some(-1.0), Some(2.0)), seq(-1.0, 2.0));
    // A level set with no band to saturate at takes the sequential map.
    assert_eq!(color_map(true, 0.0, Some(-1.0), Some(2.0)), seq(-1.0, 2.0));
    assert_eq!(color_map(true, f64::INFINITY, Some(-1.0), Some(2.0)), seq(-1.0, 2.0));
    assert_eq!(color_map(false, 0.0, Some(4.0), Some(4.0)), seq(3.5, 4.5));
    assert_eq!(color_map(false, 0.0, None, None), seq(-0.5, 0.5));
    // Where half a unit is below the value's precision, the range is the floats either side.
    let big = 1e17_f64;
    assert_eq!(color_map(false, 0.0, Some(big), Some(big)), seq(big.next_down(), big.next_up()));
}

/// A grid's colours run over its finite values alone: an infinity among them draws at the
/// range's end, where it made the range infinite and every value one colour.
#[test]
fn a_grids_colours_run_over_its_finite_values() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let mut f = Field::new(&t, 0.0_f32);
    let n = t.leaf_numbers().next().unwrap();
    let values = f.leaf_mut(&t, n).unwrap();
    values[0] = f32::NEG_INFINITY;
    values[1] = -2.0;
    values[2] = 5.0;
    values[3] = f32::INFINITY;
    values[4] = f32::NAN;
    let meta = brodo::meta::GridMeta::new("g", [1.0; 3], "m").unwrap();
    let g = Grid { meta, topology: t, field: AnyField::F32(f.clone()), encoding: None };
    let map = colors(false, &g, &f).unwrap();
    assert_eq!(map, ColorMap::Sequential { min: -2.0, max: 5.0 });
}
