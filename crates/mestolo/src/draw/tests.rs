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
