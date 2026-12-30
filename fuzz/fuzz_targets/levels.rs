//! Fuzzes `LevelsView::find`, the reader of a set of levels in a cache file
//! (`crates/brodo/src/levels/view.rs`, its checks in `levels/check.rs`), for every set a file
//! names and for one it does not, and what is asked of each set it finds: its masks, itself
//! thawed, the faces of each level, and its first and last leaves' parents and children. No
//! input may panic, and a set found is one `to_levels` takes (TESTING.md T6).

#![no_main]

use brodo::levels::{Levels, LevelsView, OCTANTS};
use brodo::topology::LeafNumber;
use libfuzzer_sys::fuzz_target;

fn exercise(levels: &Levels) {
    let _graded = levels.is_graded();
    for l in 0..=levels.count() {
        assert_eq!(levels.faces(l).is_ok(), l < levels.count() && levels.is_full());
        let count = levels.topology(l).map_or(0, |t| t.leaf_count());
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        for n in [0, count.saturating_sub(1), count].map(LeafNumber::new) {
            let _parent = levels.parent(l, n);
            for k in 0..=OCTANTS {
                let _child = levels.child(l, n, k);
            }
        }
    }
}

fuzz_target!(|data: &[u8]| {
    if let Ok(file) = brodo::cache::from_bytes(data) {
        let mut sets = LevelsView::names(&file);
        sets.push(String::new());
        for set in sets {
            let Ok(view) = LevelsView::find(&file, &set) else { continue };
            for l in 0..=view.count() {
                let _grids = view.grids(l).map(<[_]>::len);
                for n in [0, u32::MAX].map(LeafNumber::new) {
                    let _mask = view.refined(l, n);
                }
            }
            let levels = view.to_levels().expect("a set found is one of levels");
            assert_eq!(levels.is_full(), view.is_full());
            exercise(&levels);
        }
    }
});
