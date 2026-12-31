use super::write::bytes_with;
use super::*;
use crate::Limits;
use crate::cache::{CacheEntry, Payload};
use crate::field::Field;
use crate::meta::GridMeta;
use crate::topology::Topology;

/// Every grid of `entries`, exact.
fn exact(entries: &[CacheEntry]) -> Vec<(&CacheEntry, Encoding)> {
    entries.iter().map(|e| (e, Encoding::Exact)).collect()
}

/// Entries of 1100 leaves, three chunks of them, and a tile, of `f32` and `[f64; 3]`, and
/// of none.
fn entries() -> Vec<CacheEntry> {
    let empty = Topology::new();
    let mut e = empty.edit();
    for i in 0..1100 {
        e.activate([8 * i, 0, 8 * (i % 3)]).unwrap();
    }
    e.add_tile(crate::tree::TileLevel::Lower, [0, 4096, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let meta = GridMeta::new("g", [1.0; 3], "mm").unwrap();
    vec![
        CacheEntry::new(&meta, &t, &Field::new(&t, 1.5_f32)).unwrap(),
        CacheEntry::new(&meta, &t, &Field::new(&t, [0.5_f64, 1.0, -1.0])).unwrap(),
        CacheEntry::new(&meta, &empty, &Field::new(&empty, 0_u8)).unwrap(),
    ]
}

/// An archive is read back as the cache file of the same grids (docs/formats.md §8):
/// the bytes it decompresses into are the cache file's, byte for byte.
#[test]
fn an_archive_reads_back_as_the_cache_file_of_the_same_grids() {
    let e = entries();
    let grids: Vec<_> = e.iter().map(|e| (e, EntryOptions::default())).collect();
    let file = from_bytes(&to_bytes(&grids, &WriteOptions::new()).unwrap(), &Limits::new(u64::MAX))
        .unwrap();
    let cached = crate::cache::to_bytes(&e, &crate::cache::WriteOptions::new()).unwrap();
    assert!(file.storage.bytes() == cached.as_slice());
    let leaves = 16 * 4 * 1100;
    // The frozen buffer itself, aligned as the header needs; a copy may not be.
    fn frozen(g: &CacheEntry) -> &[u8] {
        match &g.payload {
            Payload::Grid { frozen, .. } => frozen.as_bytes(),
            Payload::Bytes { .. } => panic!("a grid"),
        }
    }
    let starts: Vec<Vec<_>> = e.iter().map(|g| cuts(frozen(g)).unwrap()).collect();
    assert_eq!(starts[0].len(), 5, "the nodes, three chunks of leaves and the tiles");
    let flags: Vec<_> = starts[0].iter().map(|(_, leaf)| *leaf).collect();
    assert_eq!(flags, [false, true, true, true, false]);
    assert_eq!(starts[0][1..4].iter().map(|(r, _)| r).sum::<usize>(), leaves);
    assert_eq!(starts[1][1..4].iter().map(|(r, _)| r).sum::<usize>(), leaves * 6);
}

/// A grid cut otherwise than docs/formats.md §8.3 cuts it is refused (§8.4, rule 6),
/// though each chunk decompresses: here into one chunk.
#[test]
fn a_grid_cut_otherwise_is_refused() {
    let e = entries();
    let one = |b: &[u8]| Ok(vec![(b.len() / BLOCK, false)]);
    let bytes = bytes_with(&exact(&e), one, Version::Three).unwrap();
    assert!(matches!(from_bytes(&bytes, &Limits::new(u64::MAX)), Err(CacheError::Chunks(0))));
}
