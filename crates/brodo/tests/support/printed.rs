//! What `scripts/audit/formats.py`, the document's reader, prints, read back: included by
//! `#[path]` into the tests that hold its reading to the crate's.

use brodo::tree::{Coord, TileLevel};

/// Bytes as the reader prints them, `-` for none.
pub fn hex(bytes: &[u8]) -> String {
    let h: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    if h.is_empty() { "-".to_owned() } else { h }
}

/// The tile level the reader names.
pub fn level(name: &str) -> TileLevel {
    match name {
        "root" => TileLevel::Root,
        "upper" => TileLevel::Upper,
        _ => TileLevel::Lower,
    }
}

/// The coordinate of the first three words.
pub fn coord<S: AsRef<str>>(words: &[S]) -> Coord {
    [0, 1, 2].map(|k| words[k].as_ref().parse().unwrap())
}
