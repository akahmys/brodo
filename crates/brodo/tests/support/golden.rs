//! What the tests of a cache file and of an archive do with a file's bytes, included by
//! `#[path]` into both; the file that includes it includes `scratch.rs` too.

use crate::scratch;

/// Fails unless `bytes` are the committed file `name`'s, writing them beside the target
/// for a look when they are not.
pub fn keeps(bytes: &[u8], golden: &[u8], name: &str) {
    if bytes != golden {
        let path = scratch::dir().join(name);
        std::fs::write(&path, bytes).unwrap();
        panic!(
            "the bytes of {name} changed; raise the version (TESTING.md V6): {}",
            path.display()
        );
    }
}

/// The file's `w`-th word.
pub fn word(bytes: &[u8], w: usize) -> u32 {
    u32::from_le_bytes(bytes[w * 4..w * 4 + 4].try_into().unwrap())
}

/// The file with its word `word` made `value`.
pub fn with_word(bytes: &[u8], word: usize, value: u32) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[word * 4..word * 4 + 4].copy_from_slice(&value.to_le_bytes());
    out
}
