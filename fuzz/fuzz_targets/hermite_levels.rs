//! Fuzzes `HermiteLevelsView::find`, the reader of Hermite data on levels in a cache file
//! (`crates/brodo/src/hermite/levels/view.rs`, its checks in `hermite/levels/check.rs`), for
//! every set a file names and for one it does not, and what is asked of each set it finds: its
//! signs, its first and last leaves' crossings on every level, and itself copied. No input may
//! panic, and a set found is one `to_hermite_levels` takes (TESTING.md T6).

#![no_main]

use brodo::hermite::HermiteLevelsView;
use brodo::topology::LeafNumber;
use brodo::tree::Axis;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(file) = brodo::cache::from_bytes(data) {
        let mut sets = HermiteLevelsView::names(&file);
        sets.push(String::new());
        for set in sets {
            let Ok(view) = HermiteLevelsView::find(&file, &set) else { continue };
            for l in 0..=view.levels().count() {
                let count = view.signs(l).map_or(0, |s| s.leaf_count());
                let count = u32::try_from(count).unwrap_or(u32::MAX);
                for n in [0, count.saturating_sub(1), count].map(LeafNumber::new) {
                    for axis in Axis::ALL {
                        for place in [0, 511, 512] {
                            let _crossing = view.crossing(l, n, axis, place);
                        }
                    }
                }
            }
            let copy = view.to_hermite_levels().expect("a set found is one of Hermite data");
            assert_eq!(copy.group_names(), view.group_names());
        }
    }
});
