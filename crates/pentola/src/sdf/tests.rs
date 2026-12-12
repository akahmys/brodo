use super::*;

/// A voxel size of zero is refused as `Transform`, which `Sdf::from_parts`,
/// `dual_contour` and the offsets promise, on metadata `GridMeta::check` has not seen.
#[test]
fn a_voxel_size_of_zero_is_refused() {
    let mut meta = GridMeta::new("sdf", [1.0; 3], "mm").unwrap();
    assert_eq!(voxel_size(&meta), Ok(1.0));
    for row in &mut meta.transform {
        row.iter_mut().take(3).for_each(|x| *x = 0.0);
    }
    assert_eq!(voxel_size(&meta), Err(SdfError::Transform));
}
