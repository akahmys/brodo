use super::*;

/// Whether `check` takes options with this voxel size and band.
fn taken(voxel_size: f64, band: u32) -> bool {
    let o = Options { band, ..Options::new(voxel_size) };
    let checked = o.check();
    assert!(matches!(checked, Ok(()) | Err(ConvertError::BadOption(_))), "{checked:?}");
    checked.is_ok()
}

/// The voxel size and the band are refused beyond what `Options` documents and taken at
/// its edge: f32's least normal voxel size, and a band's half-width of f32's largest
/// value.
#[test]
fn options_are_taken_up_to_their_documented_limits() {
    for h in [0.0, -1.0, f64::INFINITY, f64::NAN] {
        assert!(!taken(h, 3), "{h}");
    }
    assert!(!taken(1.0, 0));
    let least = f64::from(f32::MIN_POSITIVE);
    assert!(taken(least, 1));
    assert!(!taken(least / 2.0, 1));
    let largest = f64::from(f32::MAX);
    assert!(taken(largest, 1));
    assert!(!taken(largest / 2.0, 3));
}
