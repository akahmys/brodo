//! The two grids the committed cache files and archives hold, included by `#[path]` into the
//! tests of both; the file that includes it includes `built.rs` and `numbered.rs` too.

use brodo::cache::CacheEntry;
use brodo::meta::GridMeta;
use brodo::tree::TileLevel;

use crate::built::build;
use crate::numbered::numbered;

/// Metadata of an oblong voxel, moved along x, with these further pairs.
pub fn meta(name: &str, extra: &[(&str, &str)]) -> GridMeta {
    let mut m = GridMeta::new(name, [0.5, 0.5, 0.25], "mm").unwrap();
    m.transform[0][3] = -12.5;
    m.extra = extra.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    m
}

/// The grids of the committed files `cache_v3.bin`, `archive_v3_grids.bin` and
/// `archive_v3_quantised.bin`, and of their version 2: one of `f32` and one of `[f32; 3]`,
/// on leaves and two tiles.
pub fn golden_entries() -> Vec<CacheEntry> {
    let t = build(
        &[[-1, 0, 0], [4096, 7, 9]],
        &[(TileLevel::Lower, [8, 8, 8]), (TileLevel::Root, [0, 8192, 0])],
    );
    let f = numbered(&t, -1.0_f32, |k| k as f32 + 0.5);
    let g = numbered(&t, [0.0_f32; 3], |k| [k as f32, 1.0, -1.0]);
    vec![
        CacheEntry::new(&meta("density", &[("source", "test")]), &t, &f).unwrap(),
        CacheEntry::new(&meta("velocity", &[]), &t, &g).unwrap(),
    ]
}
