use brodo::topology::Topology;

use super::regions::grown;

/// The regions an offset makes reach ⌊(reach + √3 + 7) / 8⌋ leaf edges from the leaves,
/// voxels, each step of 26: around one leaf, a cube of that many rings.
#[test]
fn an_offsets_regions_reach_as_far_as_its_values_need() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let (t, _) = e.commit().unwrap();
    let rings = |k: usize| (2 * k + 1).pow(3) - 1;
    for (reach, k) in [(4.0, 1), (6.0, 1), (7.5, 2), (10.0, 2), (16.0, 3)] {
        assert_eq!(grown(&t, reach, 1.0, true, u64::MAX).unwrap().len(), rings(k), "{reach}");
    }
    assert_eq!(grown(&t, 20.0, 2.0, true, u64::MAX).unwrap().len(), rings(2));
}
