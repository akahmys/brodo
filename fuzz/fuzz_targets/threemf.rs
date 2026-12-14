//! Fuzzes `colino::threemf::from_bytes`, the reader of 3MF packages
//! (`crates/colino/src/threemf.rs`): no input may panic, and an accepted mesh names only its
//! own vertices, all finite (TESTING.md T6). Packages are ZIP archives, so most inputs stop
//! at the archive; the corpus grows into it from there.

#![no_main]

use colino::mesh::Limits;
use colino::threemf::from_bytes;
use libfuzzer_sys::fuzz_target;

const LIMITS: Limits = Limits::new(1 << 16, 1 << 18, 1 << 24);

fuzz_target!(|data: &[u8]| {
    if let Ok(mesh) = from_bytes(data, &LIMITS) {
        let n = mesh.vertices.len();
        assert!(mesh.triangles.iter().flatten().all(|i| (*i as usize) < n));
        assert!(mesh.vertices.iter().flatten().all(|c| c.is_finite()));
        assert!(mesh.welded().is_ok());
    }
});
