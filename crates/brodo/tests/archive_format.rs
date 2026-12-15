//! Format tier (TESTING.md §1) for the archive profile: an archive reads back as the cache
//! file of the same grids, the same grids give the same bytes whatever the threads, the
//! format keeps the bytes of its committed files (TESTING.md V6), a region reads as the
//! whole grid does within its box (§8.6), a listing gives what a whole read does without
//! decompressing a chunk (§8.7), and damaged archives are refused, never read wrongly or
//! with a panic.

#![cfg(feature = "archive")]

#[path = "support/scratch.rs"]
mod scratch;

use std::collections::BTreeMap;

use brodo::archive::{
    Encoding, EntryOptions, Listing, StreamWriter, Version, Writer, from_bytes, list,
    list_from_bytes, read, read_region, region_from_bytes, to_bytes, write,
};
use brodo::cache::{self, CacheEntry, CacheFile};
use brodo::error::{CacheError, FormatError};
use brodo::field::{Field, Value, ValueType};
use brodo::meta::{Bounds, GridMeta};
use brodo::topology::{LeafNumber, Topology};
use brodo::tree::{Coord, TileLevel};
use brodo::view::ViewLocation;
use brodo::{Limits, archive};
use proptest::prelude::*;

/// Every entry of `entries`, exact.
fn exact(entries: &[CacheEntry]) -> Vec<(&CacheEntry, EntryOptions)> {
    entries.iter().map(|e| (e, EntryOptions::default())).collect()
}

/// Each grid stored by its encoding.
fn encoded<'a>(grids: &[(&'a CacheEntry, Encoding)]) -> Vec<(&'a CacheEntry, EntryOptions)> {
    grids.iter().map(|(e, encoding)| (*e, EntryOptions::new(*encoding))).collect()
}

fn build(leaves: &[Coord], tiles: &[(TileLevel, Coord)]) -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    for v in leaves {
        e.activate(*v).unwrap();
    }
    for (l, v) in tiles {
        // A tile where something already is, is skipped.
        let _occupied = e.add_tile(*l, *v);
    }
    e.commit().unwrap().0
}

fn numbered<T: Value>(t: &Topology, background: T, of: impl Fn(u32) -> T) -> Field<T> {
    let mut f = Field::new(t, background);
    let mut k = 0;
    for n in t.leaf_numbers() {
        for v in f.leaf_mut(t, n).unwrap() {
            *v = of(k);
            k += 1;
        }
    }
    for n in t.tile_numbers() {
        f.set_tile(t, n, of(k)).unwrap();
        k += 1;
    }
    f
}

fn meta(name: &str, extra: &[(&str, &str)]) -> GridMeta {
    let mut m = GridMeta::new(name, [0.5, 0.5, 0.25], "mm").unwrap();
    m.transform[0][3] = -12.5;
    m.extra = extra.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    m
}

/// The grids of the committed files `archive_v3_grids.bin` and `archive_v3_quantised.bin`,
/// and of their version 2: those of `cache_v3.bin`.
fn golden_entries() -> Vec<CacheEntry> {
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

const GOLDEN: &[u8] = include_bytes!("data/archive_v3_grids.bin");

/// Fails unless `bytes` are the committed file `name`'s, writing them beside the target
/// for a look when they are not.
fn keeps(bytes: &[u8], golden: &[u8], name: &str) {
    if bytes != golden {
        let path = scratch::dir().join(name);
        std::fs::write(&path, bytes).unwrap();
        panic!(
            "the bytes of {name} changed; raise the version (TESTING.md V6): {}",
            path.display()
        );
    }
}
const GOLDEN_2: &[u8] = include_bytes!("data/archive_v3.bin");
const V2_ALL: &[u8] = include_bytes!("data/archive_v2.bin");
const V2_GRIDS: &[u8] = include_bytes!("data/archive_v2_grids.bin");
const V2_QUANTISED: &[u8] = include_bytes!("data/archive_v2_quantised.bin");

/// The entries of the committed files `archive_v3.bin` and `archive_v2.bin`: the grids, and
/// an entry of bytes between them.
fn all_entries() -> Vec<CacheEntry> {
    let mut e = golden_entries();
    let extra = std::collections::BTreeMap::from([("kind".to_owned(), "notes".to_owned())]);
    e.insert(1, CacheEntry::bytes("readme", extra, b"brodo, 2026".to_vec()).unwrap());
    e
}

/// The options writing version 2.
fn version_2() -> archive::WriteOptions {
    archive::WriteOptions::new().with_version(Version::Two)
}

/// Version 2 keeps its bytes, written on request by `to_bytes` and `write` (docs/formats.md
/// §8.8), and reads back as version 3 does, entry for entry, whole, at a path and listed,
/// each read telling the archive's version (ADR-0067's amendment of 2026-12-14).
#[test]
fn format_version_2_keeps_its_bytes() {
    let (e, g) = (all_entries(), golden_entries());
    let v2 = [
        (to_bytes(&exact(&e), &version_2()).unwrap(), V2_ALL, GOLDEN_2, "archive_v2.bin"),
        (to_bytes(&exact(&g), &version_2()).unwrap(), V2_GRIDS, GOLDEN, "archive_v2_grids.bin"),
        (
            to_bytes(&encoded(&quantised(&g)), &version_2()).unwrap(),
            V2_QUANTISED,
            QUANTISED,
            "archive_v2_quantised.bin",
        ),
    ];
    for (bytes, golden, three, name) in v2 {
        keeps(&bytes, golden, name);
        let (a, b) = (
            from_bytes(golden, &Limits::new(u64::MAX)).unwrap(),
            from_bytes(three, &Limits::new(u64::MAX)).unwrap(),
        );
        assert_eq!(
            (a.archive_version(), b.archive_version(), a.version(), a.grids().len()),
            (Some(Version::Two), Some(Version::Three), None, b.grids().len())
        );
        for (x, y) in a.grids().iter().zip(b.grids()) {
            assert_eq!((x.meta(), x.bounds(), x.encoding()), (y.meta(), y.bounds(), y.encoding()));
        }
        let path = scratch::dir().join(name);
        std::fs::write(&path, golden).unwrap();
        let at = read(&path, &Limits::new(u64::MAX)).unwrap();
        assert_eq!((at.archive_version(), at.grids().len()), (Some(Version::Two), b.grids().len()));
        let listed = list(&path, &Limits::new(u64::MAX)).unwrap();
        assert_eq!((listed.version(), listed.grids().len()), (Version::Two, b.grids().len()));
        assert_eq!(list_from_bytes(three).unwrap().version().number(), 3);
        read_both(golden, u64::MAX, true).unwrap();
    }
    let path = scratch::dir().join("written_v2.brda");
    write(&path, &exact(&e), &version_2()).unwrap();
    assert!(std::fs::read(&path).unwrap() == V2_ALL);
}

/// An archive of version 3 keeps its bytes, holds an entry of bytes cut every 256 KiB, and
/// reads back as the cache file of the same entries (docs/formats.md §8); one of more
/// than a chunk is cut so too.
#[test]
fn format_version_3_keeps_its_bytes() {
    let e = all_entries();
    let bytes = to_bytes(&exact(&e), &archive::WriteOptions::new()).unwrap();
    keeps(&bytes, GOLDEN_2, "archive_v3.bin");
    let file = from_bytes(GOLDEN_2, &Limits::new(u64::MAX)).unwrap();
    let cached =
        brodo::cache::from_bytes(&cache::to_bytes(&e, &cache::WriteOptions::new()).unwrap())
            .unwrap();
    assert_eq!(
        (file.archive_version(), file.version(), file.grids().len()),
        (Some(archive::Version::Three), None, cached.grids().len())
    );
    assert_eq!(cached.version(), Some(cache::Version::Three));
    assert!(file.bytes_entries()[0].bytes == b"brodo, 2026");
    assert_eq!(file.bytes_entries()[0].name, cached.bytes_entries()[0].name);
    for i in 0..2 {
        assert_eq!(file.grids()[i].meta(), cached.grids()[i].meta());
    }
    let large: Vec<u8> = (0..600_000_u32).map(|i| (i % 251) as u8).collect();
    let big = [CacheEntry::bytes("large", Default::default(), large.clone()).unwrap()];
    let read = from_bytes(
        &to_bytes(&exact(&big), &archive::WriteOptions::new()).unwrap(),
        &Limits::new(u64::MAX),
    )
    .unwrap();
    assert!(read.bytes_entries()[0].bytes == large.as_slice());
    let packed = to_bytes(&exact(&big), &archive::WriteOptions::new()).unwrap();
    assert_eq!(word(&packed, dir(&packed, 0) + 3), 3, "chunks of 8192, 8192 and the rest");
    let encoded =
        to_bytes(&encoded(&[(&big[0], Encoding::Binary16)]), &archive::WriteOptions::new());
    assert!(matches!(encoded, Err(CacheError::NotQuantised { index: 0, value_type: None })));
    let mut one = GOLDEN_2.to_vec();
    one[4..8].copy_from_slice(&1_u32.to_le_bytes());
    assert!(matches!(
        from_bytes(&one, &Limits::new(u64::MAX)),
        Err(CacheError::UnsupportedVersion(1))
    ));
}
const QUANTISED: &[u8] = include_bytes!("data/archive_v3_quantised.bin");

/// How far a binary16 value restores from x (docs/formats.md §8.5): 2⁻¹¹ × |x| + 2⁻²⁵.
const BINARY16_RELATIVE: f32 = 1.0 / 2048.0;
const BINARY16_ABSOLUTE: f32 = 1.0 / 33_554_432.0;
/// The 8-bit grid's ranges, hi − lo per component: the golden velocity's k over its leaves,
/// 0 to 1023, then 1 and −1 alone.
const EIGHT_BIT_RANGES: [f64; 3] = [1023.0, 0.0, 0.0];
/// An 8-bit value restores within the range over this of x (docs/formats.md §8.5).
const EIGHT_BIT_DIVISOR: f64 = 510.0;
/// The rounding of `f64` an 8-bit value restores within (docs/formats.md §8.5), relative to
/// the range: a few roundings of a product and a sum.
const EIGHT_BIT_F64_ROUNDING: f64 = 4.0 * f64::EPSILON;

/// The golden grids, the first in binary16 and the second in 8 bits.
fn quantised(e: &[CacheEntry]) -> Vec<(&CacheEntry, Encoding)> {
    e.iter().zip([Encoding::Binary16, Encoding::EightBit]).collect()
}

/// Grids of `leaves` leaves in a row, several chunks of them for more than 512.
fn row(leaves: i32) -> Vec<CacheEntry> {
    let coords: Vec<Coord> = (0..leaves).map(|i| [8 * i, 0, 8 * (i % 5)]).collect();
    let t = build(&coords, &[(TileLevel::Upper, [0, 4096, 0])]);
    let f = numbered(&t, 0.0_f32, |k| (k % 977) as f32 * 0.25);
    let g = numbered(&t, [0.0_f64; 3], |k| [f64::from(k), 0.0, -1.0]);
    vec![
        CacheEntry::new(&meta("f", &[]), &t, &f).unwrap(),
        CacheEntry::new(&meta("v", &[("k", "v")]), &t, &g).unwrap(),
    ]
}

/// Two files read alike: every grid's metadata, bounds, type and values at its leaves.
fn same(a: &CacheFile, b: &CacheFile, t: &Topology) {
    assert_eq!(a.grids().len(), b.grids().len());
    for i in 0..a.grids().len() {
        assert_eq!(a.grids()[i].meta(), b.grids()[i].meta());
        assert_eq!(a.grids()[i].bounds(), b.grids()[i].bounds());
        assert_eq!(a.grids()[i].value_type(), b.grids()[i].value_type());
    }
    let (x, y) = (a.grids()[0].view::<f32>().unwrap(), b.grids()[0].view::<f32>().unwrap());
    for n in t.leaf_numbers() {
        let o = t.leaf_origin(n).unwrap();
        for v in [o, [o[0] + 7, o[1] + 3, o[2] + 5], [o[0] - 1, o[1], o[2]]] {
            assert_eq!(x.get(v).unwrap().to_bits(), y.get(v).unwrap().to_bits());
        }
    }
}

#[test]
fn an_archive_reads_as_the_cache_file_of_the_same_grids() {
    for leaves in [0, 1, 512, 513, 1300] {
        let e = row(leaves);
        let coords: Vec<Coord> = (0..leaves).map(|i| [8 * i, 0, 8 * (i % 5)]).collect();
        let t = build(&coords, &[(TileLevel::Upper, [0, 4096, 0])]);
        let archived = from_bytes(
            &to_bytes(&exact(&e), &archive::WriteOptions::new()).unwrap(),
            &Limits::new(u64::MAX),
        )
        .unwrap();
        let cached =
            brodo::cache::from_bytes(&cache::to_bytes(&e, &cache::WriteOptions::new()).unwrap())
                .unwrap();
        same(&archived, &cached, &t);
    }
}

/// Chunks are compressed in parallel, and the bytes are the same on one thread or many
/// (ARCHITECTURE.md §2's reproducibility).
#[test]
fn the_same_grids_give_the_same_bytes_whatever_the_threads() {
    let e = row(1300);
    let on = |n: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap();
        pool.install(|| to_bytes(&exact(&e), &archive::WriteOptions::new()).unwrap())
    };
    let one = on(1);
    assert_eq!(on(8), one);
    let file = |n: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap();
        pool.install(|| from_bytes(&one, &Limits::new(u64::MAX)).unwrap())
    };
    let coords: Vec<Coord> = (0..1300).map(|i| [8 * i, 0, 8 * (i % 5)]).collect();
    same(&file(1), &file(8), &build(&coords, &[(TileLevel::Upper, [0, 4096, 0])]));
}

#[test]
fn an_archive_of_grids_keeps_its_bytes_and_a_file_round_trips() {
    keeps(
        &to_bytes(&exact(&golden_entries()), &archive::WriteOptions::new()).unwrap(),
        GOLDEN,
        "archive_v3_grids.bin",
    );
    let path = scratch::dir().join("archive_grids.brda");
    // A file an earlier run left must not stand in for this one's.
    let _absent = std::fs::remove_file(&path);
    write(&path, &exact(&golden_entries()), &archive::WriteOptions::new()).unwrap();
    let cached = brodo::cache::from_bytes(
        &cache::to_bytes(&golden_entries(), &cache::WriteOptions::new()).unwrap(),
    )
    .unwrap();
    let t = build(
        &[[-1, 0, 0], [4096, 7, 9]],
        &[(TileLevel::Lower, [8, 8, 8]), (TileLevel::Root, [0, 8192, 0])],
    );
    same(&read(&path, &Limits::new(u64::MAX)).unwrap(), &cached, &t);
}

/// What `file` holds: the cache file of its grids, then its entries of bytes, and each
/// grid's encoding.
fn held(file: &CacheFile) -> (Vec<u8>, Vec<Encoding>) {
    let mut e: Vec<CacheEntry> = file.grids().into_iter().map(CacheEntry::copy).collect();
    e.extend(file.bytes_entries().into_iter().map(CacheEntry::copy_bytes));
    (
        cache::to_bytes(&e, &cache::WriteOptions::new()).unwrap(),
        file.grids().iter().map(|g| g.encoding()).collect(),
    )
}

/// What `from_bytes` gives of `bytes`, held to what `read` gives of them as a file, one
/// entry at a time (ADR-0016's amendment of 2026-11-28): the same entries, or an error,
/// the same one where `named`, as it is of a file that breaks one rule.
fn read_both(bytes: &[u8], limit: u64, named: bool) -> Result<CacheFile, CacheError> {
    let path = scratch::dir().join("read_both.brda");
    std::fs::write(&path, bytes).unwrap();
    let at_path = read(&path, &Limits::new(limit));
    let whole = from_bytes(bytes, &Limits::new(limit));
    match (&whole, &at_path) {
        (Ok(a), Ok(b)) => {
            assert_eq!((a.archive_version(), held(a)), (b.archive_version(), held(b)))
        }
        (Err(a), Err(b)) if named => assert_eq!(format!("{a:?}"), format!("{b:?}")),
        (Err(_), Err(_)) => {}
        (a, b) => {
            panic!("{:?} as bytes, {:?} at a path", a.as_ref().map(|_| ()), b.as_ref().map(|_| ()))
        }
    }
    whole
}

/// A read at a path gives what a read of its bytes gives, of archives of grids exact and
/// quantised, of entries of bytes, of many entries, and of none.
#[test]
fn a_read_at_a_path_gives_what_its_bytes_give() {
    let t = build(&(0..40).map(|i| [8 * i, 8 * (i % 3), 0]).collect::<Vec<_>>(), &[]);
    let f = numbered(&t, 0.0_f32, |k| (k as f32 * 0.01).sin());
    let grid = |name: &str| CacheEntry::new(&meta(name, &[]), &t, &f).unwrap();
    let mut many = Vec::new();
    for i in 0..30 {
        many.push(grid(&format!("g{i}")));
        many.push(CacheEntry::bytes(&format!("b{i}"), BTreeMap::new(), vec![i; 300]).unwrap());
    }
    let encodings = [Encoding::Exact, Encoding::Binary16, Encoding::EightBit];
    let with: Vec<_> = many
        .iter()
        .enumerate()
        .map(|(i, e)| (e, if i % 2 == 0 { encodings[i / 2 % 3] } else { Encoding::Exact }))
        .collect();
    for bytes in [
        GOLDEN.to_vec(),
        GOLDEN_2.to_vec(),
        QUANTISED.to_vec(),
        to_bytes(&exact(&[]), &archive::WriteOptions::new()).unwrap(),
        to_bytes(&exact(&many), &archive::WriteOptions::new()).unwrap(),
        to_bytes(&encoded(&with), &archive::WriteOptions::new()).unwrap(),
    ] {
        read_both(&bytes, u64::MAX, true).unwrap();
    }
}

fn with_word(bytes: &[u8], word: usize, value: u32) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[word * 4..word * 4 + 4].copy_from_slice(&value.to_le_bytes());
    out
}

fn word(bytes: &[u8], w: usize) -> u32 {
    u32::from_le_bytes(bytes[w * 4..w * 4 + 4].try_into().unwrap())
}

/// The count of entries of an archive, in its last block (docs/formats.md §8.1).
fn count(bytes: &[u8]) -> usize {
    word(bytes, bytes.len() / 4 - 8) as usize
}

/// The word where directory entry `e` of an archive starts: the directory lies before the
/// last block, a block for each entry (docs/formats.md §8.1).
fn dir(bytes: &[u8], e: usize) -> usize {
    bytes.len() / 4 - 8 * (count(bytes) + 1 - e)
}

/// An archive with the block before its directory cut out: its last entry's last part
/// runs into the directory.
fn cut_short(bytes: &[u8]) -> Vec<u8> {
    let at = dir(bytes, 0) * 4;
    [&bytes[..at - 32], &bytes[at..]].concat()
}

/// A file of no grid is its header alone (docs/formats.md §8), and is read as such.
#[test]
fn a_file_of_no_grid_is_its_header() {
    assert_eq!(to_bytes(&exact(&[]), &version_2()).unwrap().len(), 32);
    let bytes = to_bytes(&exact(&[]), &archive::WriteOptions::new()).unwrap();
    assert_eq!(bytes.len(), 64);
    assert_eq!(from_bytes(&bytes, &Limits::new(u64::MAX)).unwrap().grids().len(), 0);
    let mut longer = bytes.clone();
    longer.extend([0; 32]);
    assert!(matches!(
        from_bytes(&longer, &Limits::new(u64::MAX)),
        Err(CacheError::Inconsistent("end"))
    ));
}

/// A cache file larger than the limit is refused by the lengths the archive states, before
/// it is made; a file longer than it, before it is read (ADR-0036).
#[test]
fn the_limit_bounds_the_file_and_what_it_decompresses_into() {
    let g = to_bytes(&exact(&golden_entries()), &archive::WriteOptions::new()).unwrap();
    let made =
        cache::to_bytes(&golden_entries(), &cache::WriteOptions::new()).unwrap().len() as u64;
    assert!(made > g.len() as u64, "the golden file compresses");
    assert!(from_bytes(&g, &Limits::new(made)).is_ok());
    assert!(matches!(
        from_bytes(&g, &Limits::new(made - 1)),
        Err(CacheError::FileTooLarge { length, limit }) if length == made && limit == made - 1
    ));
    // A frozen buffer said to be 2²⁴ blocks, 512 MiB, its first chunk the more: refused by
    // the limit, not made.
    let table = word(&g, dir(&g, 0) + 2) as usize * 8;
    let first = (1 << 24) - (word(&g, dir(&g, 0) + 4) - word(&g, table));
    let huge = with_word(&with_word(&g, dir(&g, 0) + 4, 1 << 24), table, first);
    assert!(matches!(
        from_bytes(&huge, &Limits::new(1 << 20)),
        Err(CacheError::FileTooLarge { .. })
    ));
    let path = scratch::dir().join("archive_limit.brda");
    std::fs::write(&path, &g).unwrap();
    assert!(matches!(
        read(&path, &Limits::new(g.len() as u64 - 1)),
        Err(CacheError::FileTooLarge { length, .. }) if length == g.len() as u64
    ));
    // A file of exactly the limit is read, and refused only for the cache file it makes.
    assert!(matches!(
        read(&path, &Limits::new(g.len() as u64)),
        Err(CacheError::FileTooLarge { length, .. }) if length == made
    ));
}

/// What `read_from` gives of a named pipe, which reports no length, written 1 MiB of zeros:
/// the reader stops at its limit and closes the pipe, and the rest is refused.
#[cfg(unix)]
fn read_of_a_fifo<T>(name: &str, read_from: impl FnOnce(&std::path::Path) -> T) -> T {
    use std::io::Write;
    let path = scratch::dir().join(name);
    std::fs::remove_file(&path).unwrap_or(());
    let made = std::process::Command::new("mkfifo").arg(&path).status().unwrap();
    assert!(made.success());
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 0);
    let writer = {
        let path = path.clone();
        std::thread::spawn(move || {
            let mut pipe = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
            pipe.write_all(&vec![0_u8; 1 << 20]).unwrap_or(());
        })
    };
    let read = read_from(&path);
    writer.join().unwrap();
    std::fs::remove_file(&path).unwrap_or(());
    read
}

/// An archive longer than the limit is refused by `read` by the bytes read, whatever
/// length it reports: a named pipe reports none, as `/dev/zero` does, and a file can grow
/// after its length is read (ADR-0036). A region's read and a listing at a path read
/// within the length the file reports, which for both holds no header (ADR-0016).
#[cfg(unix)]
#[test]
fn an_archive_longer_than_the_limit_is_refused_whatever_length_it_reports() {
    let extent = Bounds::Box { min: [0; 3], max: [7; 3] };
    let whole = read_of_a_fifo("archive_longer.fifo", |p| read(p, &Limits::new(1024)).map(|_| ()));
    assert!(matches!(whole, Err(CacheError::FileTooLarge { limit: 1024, .. })), "{whole:?}");
    let region = read_of_a_fifo("archive_region_longer.fifo", |p| {
        read_region(p, 0, extent, &Limits::new(1024)).map(|_| ())
    });
    assert!(matches!(region, Err(CacheError::Truncated("header"))), "{region:?}");
    let zero = std::path::Path::new("/dev/zero");
    let zero_whole = read(zero, &Limits::new(1024)).map(|_| ());
    assert!(
        matches!(zero_whole, Err(CacheError::FileTooLarge { length: 1025, limit: 1024 })),
        "{zero_whole:?}"
    );
    let zero_region = read_region(zero, 0, extent, &Limits::new(1024)).map(|_| ());
    assert!(matches!(zero_region, Err(CacheError::Truncated("header"))), "{zero_region:?}");
    let zero_list = list(zero, &Limits::new(1024)).map(|_| ());
    assert!(matches!(zero_list, Err(CacheError::Truncated("header"))), "{zero_list:?}");
}

#[test]
fn each_check_refuses_its_damage() {
    let g = GOLDEN.to_vec();
    let d = dir(&g, 0);
    let read = |b: &[u8]| read_both(b, u64::MAX, true).map(|_| ());
    let cache_file = cache::to_bytes(&golden_entries(), &cache::WriteOptions::new()).unwrap();
    assert!(matches!(read(&cache_file), Err(CacheError::BadMagic(_))));
    assert!(matches!(read(&with_word(&g, 1, 4)), Err(CacheError::UnsupportedVersion(4))));
    assert!(matches!(read(&with_word(&g, 3, 2)), Err(CacheError::Inconsistent("header"))));
    assert!(matches!(read(&with_word(&g, 4, 256)), Err(CacheError::Inconsistent("header"))));
    assert!(matches!(read(&with_word(&g, 5, 1)), Err(CacheError::Inconsistent("header"))));
    // Version 3 states no count in its header (docs/formats.md §8.1).
    assert!(matches!(read(&with_word(&g, 2, 1)), Err(CacheError::Inconsistent("header"))));
    assert!(matches!(read(&cut_short(&g)), Err(CacheError::Truncated("chunk"))));
    assert!(matches!(read(&g[..g.len() - 32]), Err(CacheError::Inconsistent("last block"))));
    assert!(matches!(read(&g[..g.len() - 1]), Err(CacheError::Inconsistent("length"))));
    // Grid 0's directory entry, from word d: metadata at, length, table at, chunks,
    // blocks, type, encoding, then one unused.
    assert!(matches!(read(&with_word(&g, d + 7, 1)), Err(CacheError::Inconsistent("directory"))));
    assert!(matches!(read(&with_word(&g, d + 6, 3)), Err(CacheError::UnknownEncoding(3))));
    // Exact chunks said to be binary16: the first leaf chunk does not decompress to half
    // its length.
    assert!(matches!(
        read(&with_word(&g, d + 6, 1)),
        Err(CacheError::Decompress { index: 0, chunk: 1 })
    ));
    // Eight bits want ranges after the table, which then holds what is not one.
    assert!(read(&with_word(&g, d + 6, 2)).is_err());
    assert!(matches!(read(&with_word(&g, d, 4)), Err(CacheError::Inconsistent("metadata"))));
    assert!(matches!(
        read(&with_word(&g, d + 2, word(&g, d + 2) + 1)),
        Err(CacheError::Inconsistent("chunk table"))
    ));
    assert!(matches!(
        read(&with_word(&g, d + 4, word(&g, d + 4) + 1)),
        Err(CacheError::Inconsistent("chunk table"))
    ));
    assert!(matches!(
        read(&with_word(&g, d + 5, 5)),
        Err(CacheError::Grid { index: 0, error: FormatError::WrongValueType { .. } })
    ));
    // Grid 0's first chunk said one block longer before compression, its second one
    // shorter: they add up, and neither decompresses to its length.
    let table = word(&g, d + 2) as usize * 8;
    let (first, second, chunks) = (word(&g, table), word(&g, table + 2), word(&g, d + 3) as usize);
    let moved = with_word(&with_word(&g, table, first + 1), table + 2, second - 1);
    assert!(matches!(read(&moved), Err(CacheError::Decompress { index: 0, chunk: 0 })));
    // The same of grid 1, whose directory entry follows: an error names a grid by its
    // number among the grids.
    let later = word(&g, dir(&g, 1) + 2) as usize * 8;
    let (one, two) = (word(&g, later), word(&g, later + 2));
    let moved_later = with_word(&with_word(&g, later, one + 1), later + 2, two - 1);
    assert!(matches!(read(&moved_later), Err(CacheError::Decompress { index: 1, chunk: 0 })));
    // A chunk of no blocks, the next holding its blocks, so that they still add up.
    let none = with_word(&with_word(&g, table, 0), table + 2, first + second);
    assert!(matches!(read(&none), Err(CacheError::Inconsistent("chunk table"))));
    // The padding after the chunk table is zero.
    let pad = table * 4 + chunks * 8;
    assert!(!pad.is_multiple_of(32), "the table needs padding");
    let mut padded = g.clone();
    padded[pad] = 1;
    assert!(matches!(read(&padded), Err(CacheError::Inconsistent("padding"))));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Damaged archives, exact or quantised: changed words, or a cut. Either refused, or
    /// every read answers without a panic.
    #[test]
    fn damaged_files_are_refused_or_read_safely(
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u32>()), 1..6),
        cut in prop::option::of(any::<prop::sample::Index>()),
        early in any::<bool>(),
        quantised in any::<bool>(),
    ) {
        let mut bytes = if quantised { QUANTISED } else { GOLDEN }.to_vec();
        let words = if early { 64 } else { bytes.len() / 4 };
        for (i, x) in changes {
            let w = i.index(words);
            bytes[w * 4..w * 4 + 4].copy_from_slice(&x.to_le_bytes());
        }
        if let Some(c) = cut {
            bytes.truncate(c.index(bytes.len()));
        }
        if let Ok(file) = read_both(&bytes, 1 << 24, false) {
            for g in file.grids() {
                let _meta = g.meta();
                if let Ok(view) = g.view::<f32>() {
                    let _read = view.get([0, 0, 0]);
                }
            }
        }
        let extent = Bounds::Box { min: [-16; 3], max: [16; 3] };
        if let Ok(region) = region_from_bytes(&bytes, 0, extent, &Limits::new(1 << 24))
            && let Ok(view) = region.view::<f32>()
        {
            let _read = view.get([0, 0, 0]);
            for (n, o) in view.leaves() {
                let _leaf = view.leaf(n);
                let _value = view.get(o);
            }
        }
    }
}

/// Each grid read from an archive, whole or as a region, gives the encoding it was written
/// with, entries of bytes not counted among the grids, and a cache file's grids `Exact`.
#[test]
fn each_grid_read_gives_the_encoding_it_was_written_with() {
    let mut e = row(3);
    e.push(e[0].clone());
    let note = CacheEntry::bytes("note", Default::default(), b"n".to_vec()).unwrap();
    let written = [
        (&e[0], Encoding::Binary16),
        (&note, Encoding::Exact),
        (&e[1], Encoding::EightBit),
        (&e[2], Encoding::Exact),
    ];
    let bytes = to_bytes(&encoded(&written), &archive::WriteOptions::new()).unwrap();
    let expected = [Encoding::Binary16, Encoding::EightBit, Encoding::Exact];
    let file = from_bytes(&bytes, &Limits::new(u64::MAX)).unwrap();
    assert_eq!(file.grids().iter().map(|g| g.encoding()).collect::<Vec<_>>(), expected);
    let all = Bounds::Box { min: [0; 3], max: [9; 3] };
    for (i, encoding) in expected.into_iter().enumerate() {
        assert_eq!(
            region_from_bytes(&bytes, i, all, &Limits::new(u64::MAX)).unwrap().encoding(),
            encoding
        );
    }
    let cache =
        cache::from_bytes(&cache::to_bytes(&e, &cache::WriteOptions::new()).unwrap()).unwrap();
    assert!(cache.grids().iter().all(|g| g.encoding() == Encoding::Exact));
}

/// Quantised grids keep their bytes (TESTING.md V6), and read back within their bounds
/// (docs/formats.md §8.5): binary16 within 2⁻¹¹ × |x| + 2⁻²⁵, 8 bits within a 510th of
/// the range; the background and the tiles exact.
#[test]
fn quantised_values_keep_their_bytes_and_read_back_within_their_bounds() {
    let e = golden_entries();
    let bytes = to_bytes(&encoded(&quantised(&e)), &archive::WriteOptions::new()).unwrap();
    keeps(&bytes, QUANTISED, "archive_v3_quantised.bin");
    assert!(bytes.len() < GOLDEN.len(), "quantised is smaller");
    let path = scratch::dir().join("archive_q.brda");
    let _absent = std::fs::remove_file(&path);
    write(&path, &encoded(&quantised(&e)), &archive::WriteOptions::new()).unwrap();
    assert!(
        std::fs::read(&path).unwrap()
            == to_bytes(&encoded(&quantised(&e)), &archive::WriteOptions::new()).unwrap()
    );
    let file = read(&path, &Limits::new(u64::MAX)).unwrap();
    let exact =
        brodo::cache::from_bytes(&cache::to_bytes(&e, &cache::WriteOptions::new()).unwrap())
            .unwrap();
    let t = build(
        &[[-1, 0, 0], [4096, 7, 9]],
        &[(TileLevel::Lower, [8, 8, 8]), (TileLevel::Root, [0, 8192, 0])],
    );
    let (a, x) = (file.grids()[0].view::<f32>().unwrap(), exact.grids()[0].view::<f32>().unwrap());
    let (b, y) =
        (file.grids()[1].view::<[f32; 3]>().unwrap(), exact.grids()[1].view::<[f32; 3]>().unwrap());
    // Within (hi − lo) / 510 of x, to the rounding of `f64` and of `f32`, half a step of x'.
    let eight_bit = |c: usize, x: f32| {
        EIGHT_BIT_RANGES[c] * (1.0 / EIGHT_BIT_DIVISOR + EIGHT_BIT_F64_ROUNDING)
            + f64::from(x.abs() * f32::EPSILON / 2.0)
    };
    for n in t.leaf_numbers() {
        let o = t.leaf_origin(n).unwrap();
        for i in 0..512 {
            let v = [o[0] + i % 8, o[1] + i / 8 % 8, o[2] + i / 64];
            let (got, want) = (a.get(v).unwrap(), x.get(v).unwrap());
            assert!(
                (got - want).abs() <= want.abs() * BINARY16_RELATIVE + BINARY16_ABSOLUTE,
                "{want} as {got}"
            );
            let (got, want) = (b.get(v).unwrap(), y.get(v).unwrap());
            for (c, (g, w)) in got.iter().zip(want).enumerate() {
                let off = (f64::from(*g) - f64::from(w)).abs();
                assert!(off <= eight_bit(c, *g), "{w} as {g}");
            }
        }
    }
    // Outside the leaves: a tile and the background, exact.
    for v in [[8, 8, 8], [0, 8192, 0], [-4096, 0, 0]] {
        assert_eq!(a.get(v).unwrap().to_bits(), x.get(v).unwrap().to_bits());
        assert_eq!(b.get(v).unwrap().map(f32::to_bits), y.get(v).unwrap().map(f32::to_bits));
    }
}

/// A grid quantised but not of a floating type, and a value its encoding cannot hold, are
/// refused at write, naming the grid.
#[test]
fn a_value_its_encoding_cannot_hold_is_refused() {
    let t = build(&[[0, 0, 0]], &[]);
    let m = meta("g", &[]);
    let bytes = CacheEntry::new(&m, &t, &Field::new(&t, 3_u8)).unwrap();
    let exact = CacheEntry::new(&m, &t, &Field::new(&t, 1.0_f32)).unwrap();
    for encoding in [Encoding::Binary16, Encoding::EightBit] {
        assert!(matches!(
            to_bytes(
                &encoded(&[(&exact, encoding), (&bytes, encoding)]),
                &archive::WriteOptions::new()
            ),
            Err(CacheError::NotQuantised { index: 1, value_type: Some(ValueType::U8) })
        ));
    }
    let with = |x: f64| {
        let mut f = Field::new(&t, [0.0_f64; 3]);
        f.leaf_mut(&t, t.leaf_numbers().next().unwrap()).unwrap()[7] = [0.0, x, 0.0];
        CacheEntry::new(&m, &t, &f).unwrap()
    };
    for (x, encoding) in [
        (65504.5, Encoding::Binary16),
        (-1.0e6, Encoding::Binary16),
        (f64::NAN, Encoding::Binary16),
        (f64::NAN, Encoding::EightBit),
        (f64::INFINITY, Encoding::EightBit),
    ] {
        let g = with(x);
        assert!(
            matches!(
                to_bytes(
                    &encoded(&[(&exact, Encoding::Exact), (&g, encoding)]),
                    &archive::WriteOptions::new()
                ),
                Err(CacheError::Unrepresentable(1))
            ),
            "{x} in {encoding:?}"
        );
    }
    // Wider than an f64 holds: the range from -f64::MAX to f64::MAX.
    let mut f = Field::new(&t, [0.0_f64; 3]);
    let leaf = f.leaf_mut(&t, t.leaf_numbers().next().unwrap()).unwrap();
    leaf[0] = [f64::MAX; 3];
    leaf[1] = [-f64::MAX; 3];
    let g = CacheEntry::new(&m, &t, &f).unwrap();
    assert!(matches!(
        to_bytes(&encoded(&[(&g, Encoding::EightBit)]), &archive::WriteOptions::new()),
        Err(CacheError::Unrepresentable(0))
    ));
    assert!(
        to_bytes(&encoded(&[(&with(65504.0), Encoding::Binary16)]), &archive::WriteOptions::new())
            .is_ok()
    );
}

/// Quantised chunks are encoded in parallel, and the bytes are the same on one thread or
/// many; binary16 read back and written again gives the same bytes.
#[test]
fn quantised_grids_give_the_same_bytes_whatever_the_threads() {
    let e = row(1300);
    let grids = quantised(&e);
    let on = |n: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap();
        pool.install(|| to_bytes(&encoded(&grids), &archive::WriteOptions::new()).unwrap())
    };
    let one = on(1);
    assert_eq!(on(8), one);
    let back = from_bytes(&one, &Limits::new(u64::MAX)).unwrap();
    let (t, f) = back.grids()[0].view::<f32>().unwrap().thaw().unwrap();
    let again = CacheEntry::new(back.grids()[0].meta(), &t, &f).unwrap();
    let first =
        to_bytes(&encoded(&[(&e[0], Encoding::Binary16)]), &archive::WriteOptions::new()).unwrap();
    assert_eq!(
        to_bytes(&encoded(&[(&again, Encoding::Binary16)]), &archive::WriteOptions::new()).unwrap(),
        first
    );
}

/// An 8-bit grid's ranges are checked: finite, the least at or below the greatest.
#[test]
fn an_eight_bit_grids_ranges_are_checked() {
    let q = QUANTISED.to_vec();
    let read = |b: &[u8]| from_bytes(b, &Limits::new(u64::MAX)).map(|_| ());
    assert!(read(&q).is_ok());
    // Grid 1's directory entry is the second; its ranges follow its table's entries.
    let ranges = word(&q, dir(&q, 1) + 2) as usize * 8 + word(&q, dir(&q, 1) + 3) as usize * 2;
    let lo = f64::from_le_bytes(q[ranges * 4..ranges * 4 + 8].try_into().unwrap());
    let hi = f64::from_le_bytes(q[ranges * 4 + 8..ranges * 4 + 16].try_into().unwrap());
    assert!(lo < hi, "the x component spans {lo}..{hi}");
    for bad in [f64::NAN, f64::INFINITY, hi + 1.0] {
        let mut b = q.clone();
        b[ranges * 4..ranges * 4 + 8].copy_from_slice(&bad.to_le_bytes());
        assert!(matches!(read(&b), Err(CacheError::Inconsistent("chunk table"))), "lo {bad}");
    }
    // Ranges said to be binary16's: the table is then shorter than its part, the padding
    // not zero.
    assert!(matches!(
        read(&with_word(&q, dir(&q, 1) + 6, 1)),
        Err(CacheError::Inconsistent("padding"))
    ));
}

/// The leaves of `row`'s grids, their numbers being the frozen buffer's (docs/formats.md §2).
fn row_topology(leaves: i32) -> Topology {
    let coords: Vec<Coord> = (0..leaves).map(|i| [8 * i, 0, 8 * (i % 5)]).collect();
    build(&coords, &[(TileLevel::Upper, [0, 4096, 0])])
}

/// Whether a cube of `edge` voxels at `o` meets the box from `min` to `max`.
fn meets(o: Coord, edge: i32, min: Coord, max: Coord) -> bool {
    (0..3).all(|k| o[k] <= max[k] && o[k] + edge > min[k])
}

/// A region answers every voxel within its box as the whole grid does, bit for bit,
/// quantised or not, lists the leaves meeting it, and refuses a voxel outside it and a leaf
/// not meeting it (docs/formats.md §8.6).
#[test]
fn a_region_answers_within_its_box_as_the_whole_grid_does() {
    let e = row(1300);
    let t = row_topology(1300);
    let boxes = [
        ([0, 0, 0], [0, 0, 0]),
        ([4085, -3, 0], [4100, 0, 40]),
        ([-100, -100, -100], [20000, 100, 100]),
        ([0, 4100, 5], [3, 4200, 9]),
        ([-50, 0, 0], [-10, 9, 9]),
        ([9, 1, 9], [9, 1, 9]),
        // Just past leaf 0 along x, and below leaf 1 along z: no leaf.
        ([8, 0, 0], [15, 7, 7]),
    ];
    for encoding in [Encoding::Exact, Encoding::Binary16, Encoding::EightBit] {
        let bytes = to_bytes(
            &encoded(&[(&e[0], encoding), (&e[1], Encoding::Exact)]),
            &archive::WriteOptions::new(),
        )
        .unwrap();
        let whole = from_bytes(&bytes, &Limits::new(u64::MAX)).unwrap();
        for (min, max) in boxes {
            same_within(&bytes, &whole, &t, min, max);
        }
        let region = region_from_bytes(
            &bytes,
            1,
            Bounds::Box { min: [0; 3], max: [9; 3] },
            &Limits::new(u64::MAX),
        );
        let v = region.unwrap();
        assert_eq!(v.value_type(), whole.grids()[1].value_type());
        let (r, w) = (v.view::<[f64; 3]>().unwrap(), whole.grids()[1].view::<[f64; 3]>().unwrap());
        assert_eq!(
            r.get([8, 0, 8]).unwrap().map(f64::to_bits),
            w.get([8, 0, 8]).unwrap().map(f64::to_bits)
        );
    }
    let path = scratch::dir().join("archive_region.brda");
    let _absent = std::fs::remove_file(&path);
    write(&path, &exact(&e), &archive::WriteOptions::new()).unwrap();
    let extent = Bounds::Box { min: [0; 3], max: [7; 3] };
    let r = read_region(&path, 0, extent, &Limits::new(u64::MAX)).unwrap();
    assert_eq!(r.view::<f32>().unwrap().leaves().count(), 1);
    assert!(matches!(
        read_region(&path, 0, extent, &Limits::new(31)),
        Err(CacheError::FileTooLarge { .. })
    ));
}

/// The region `min` to `max` of grid 0 of `bytes`, whose whole read is `whole` and whose
/// topology is `t`, answers as `whole` does within it and refuses what lies outside.
fn same_within(bytes: &[u8], whole: &CacheFile, t: &Topology, min: Coord, max: Coord) {
    let w = whole.grids()[0].view::<f32>().unwrap();
    let region =
        region_from_bytes(bytes, 0, Bounds::Box { min, max }, &Limits::new(u64::MAX)).unwrap();
    assert_eq!(region.meta(), whole.grids()[0].meta());
    assert_eq!(region.bounds(), whole.grids()[0].bounds());
    assert_eq!(region.extent(), Bounds::Box { min, max });
    assert_eq!(region.value_type(), whole.grids()[0].value_type());
    let r = region.view::<f32>().unwrap();
    let want: Vec<(LeafNumber, Coord)> = t
        .leaf_numbers()
        .map(|n| (n, t.leaf_origin(n).unwrap()))
        .filter(|(_, o)| meets(*o, 8, min, max))
        .collect();
    assert_eq!(r.leaves().collect::<Vec<_>>(), want, "{min:?}");
    let bits = |l: &[f32; 512]| l.map(f32::to_bits);
    for (n, _) in &want {
        assert_eq!(bits(r.leaf(*n).unwrap()), bits(w.leaf(*n).unwrap()));
    }
    let mut voxels = vec![min, max, [min[0], max[1], min[2]]];
    voxels.extend(want.iter().map(|(_, o)| o.map(|c| c + 3)));
    for v in voxels.into_iter().filter(|v| (0..3).all(|k| min[k] <= v[k] && v[k] <= max[k])) {
        assert_eq!(r.locate(v).unwrap(), w.locate(v).unwrap(), "at {v:?}");
        assert_eq!(r.get(v).unwrap().to_bits(), w.get(v).unwrap().to_bits(), "at {v:?}");
    }
    for v in [[min[0] - 1, min[1], min[2]], [max[0], max[1], max[2] + 1]] {
        assert_eq!(r.get(v), Err(FormatError::OutsideRegion), "at {v:?}");
    }
    let away = t.leaf_numbers().find(|n| want.iter().all(|(m, _)| m != n));
    if let Some(n) = away {
        assert_eq!(r.leaf(n), Err(FormatError::OutsideRegion));
    }
    assert!(matches!(
        region.view::<u8>(),
        Err(CacheError::Grid { index: 0, error: FormatError::WrongValueType { .. } })
    ));
}

/// The byte range of chunk `k` of the grid of directory entry `e`, in an exact archive.
fn chunk_at(bytes: &[u8], e: usize, k: usize) -> std::ops::Range<usize> {
    let d = dir(bytes, e);
    let table = word(bytes, d + 2) as usize * 32;
    let count = word(bytes, d + 3) as usize;
    let mut at = (table + 8 * count).next_multiple_of(32);
    for j in 0..k {
        at = (at + word(bytes, table / 4 + 2 * j + 1) as usize).next_multiple_of(32);
    }
    at..at + word(bytes, table / 4 + 2 * k + 1) as usize
}

/// A region holds and checks only its grid's first chunk, its tile chunk and the leaf
/// chunks it needs: the limit bounds those alone, and a chunk it does not decompress is not
/// checked, though a whole read refuses it (docs/formats.md §8.6).
#[test]
fn a_region_holds_and_checks_only_the_chunks_it_needs() {
    let e = row(1300);
    let bytes = to_bytes(&exact(&e), &archive::WriteOptions::new()).unwrap();
    // Grid 0: the nodes, three chunks of leaves, the tiles.
    assert_eq!(word(&bytes, dir(&bytes, 0) + 3), 5);
    let table = word(&bytes, dir(&bytes, 0) + 2) as usize * 8;
    let raw = |k: usize| u64::from(word(&bytes, table + 2 * k)) * 32;
    let near = Bounds::Box { min: [0; 3], max: [7; 3] };
    let held = raw(0) + raw(1) + raw(4);
    assert!(region_from_bytes(&bytes, 0, near, &Limits::new(held)).is_ok());
    assert!(matches!(
        region_from_bytes(&bytes, 0, near, &Limits::new(held - 1)),
        Err(CacheError::FileTooLarge { length, .. }) if length == held
    ));
    let mut broken = bytes.clone();
    broken[chunk_at(&bytes, 0, 3)].fill(0xff);
    assert!(matches!(
        from_bytes(&broken, &Limits::new(u64::MAX)),
        Err(CacheError::Decompress { index: 0, chunk: 3 })
    ));
    let r = region_from_bytes(&broken, 0, near, &Limits::new(u64::MAX)).unwrap();
    assert_eq!(r.view::<f32>().unwrap().get([1, 0, 0]).unwrap().to_bits(), 0.25_f32.to_bits());
    // Leaf 1299, at z = 8 × (1299 mod 5).
    let far = Bounds::Box { min: [8 * 1299, 0, 32], max: [8 * 1299, 0, 32] };
    assert!(matches!(
        region_from_bytes(&broken, 0, far, &Limits::new(u64::MAX)),
        Err(CacheError::Decompress { index: 0, chunk: 3 })
    ));
}

/// A grid refused while an archive is read, whole or as a region, is named by its place
/// among the file's grids, as `GridEntry::index` numbers it, past an entry of bytes before
/// it (ADR-0057; issue 14).
#[test]
fn a_refused_grid_is_named_by_its_place_among_the_grids() {
    let t = row_topology(3);
    let f = numbered(&t, 0.0_f32, |k| k as f32);
    let entries = [
        CacheEntry::bytes("a", BTreeMap::new(), vec![1, 2, 3]).unwrap(),
        CacheEntry::new(&meta("f", &[]), &t, &f).unwrap(),
    ];
    let g = to_bytes(&exact(&entries), &archive::WriteOptions::new()).unwrap();
    let extent = Bounds::Box { min: [0; 3], max: [9; 3] };
    let whole = |b: &[u8]| from_bytes(b, &Limits::new(u64::MAX)).map(|_| ());
    let region = |b: &[u8]| region_from_bytes(b, 0, extent, &Limits::new(u64::MAX)).map(|_| ());
    // The grid is directory entry 1: metadata at, length, table at, chunks,
    // blocks, type, encoding, kind. Its chunks: the nodes, the leaves, the tile.
    assert_eq!(word(&g, dir(&g, 1) + 3), 3);
    type Read<'a> = &'a dyn Fn(&[u8]) -> Result<(), CacheError>;
    let reads: [Read<'_>; 2] = [&whole, &region];
    for read in reads {
        assert!(matches!(
            read(&with_word(&g, dir(&g, 1) + 5, 5)),
            Err(CacheError::Grid { index: 0, error: FormatError::WrongValueType { .. } })
        ));
        let mut broken = g.clone();
        broken[chunk_at(&g, 1, 0)].fill(0xff);
        assert!(matches!(read(&broken), Err(CacheError::Decompress { index: 0, chunk: 0 })));
        // A block moved from the leaf chunk to the tile chunk: they add up, the nodes'
        // chunk decompresses, and the cut is not the format's.
        let table = word(&g, dir(&g, 1) + 2) as usize * 8;
        let (leaf, tile) = (word(&g, table + 2), word(&g, table + 4));
        let moved = with_word(&with_word(&g, table + 2, leaf - 1), table + 4, tile + 1);
        assert!(matches!(read(&moved), Err(CacheError::Chunks(0))));
    }
    // A second grid (grid index 1) refused by `region_from_bytes` is named 1, not 0.
    let two = [
        CacheEntry::bytes("a", BTreeMap::new(), vec![1, 2, 3]).unwrap(),
        CacheEntry::new(&meta("f", &[]), &t, &f).unwrap(),
        CacheEntry::new(&meta("g", &[]), &t, &f).unwrap(),
    ];
    let g2 = to_bytes(&exact(&two), &archive::WriteOptions::new()).unwrap();
    let mut broken2 = g2.clone();
    broken2[chunk_at(&g2, 2, 0)].fill(0xff);
    assert!(matches!(
        region_from_bytes(&broken2, 1, extent, &Limits::new(u64::MAX)),
        Err(CacheError::Decompress { index: 1, chunk: 0 })
    ));
}

/// An entry of bytes refused while an archive is read is named as one, by its place among
/// the file's entries of bytes, as `CacheFile::bytes_entries` lists them, past a grid and
/// an entry of bytes before it (issue 14).
#[test]
fn a_refused_entry_of_bytes_is_named_by_its_place_among_them() {
    let t = row_topology(3);
    let f = numbered(&t, 0.0_f32, |k| k as f32);
    let long: Vec<u8> = (0..600_000_u32).map(|k| (k % 251) as u8).collect();
    let entries = [
        CacheEntry::bytes("a", BTreeMap::new(), vec![1, 2, 3]).unwrap(),
        CacheEntry::new(&meta("f", &[]), &t, &f).unwrap(),
        CacheEntry::bytes("b", BTreeMap::new(), long).unwrap(),
    ];
    let g = to_bytes(&exact(&entries), &archive::WriteOptions::new()).unwrap();
    let read = |b: &[u8]| from_bytes(b, &Limits::new(u64::MAX)).map(|_| ());
    assert!(read(&g).is_ok());
    // "b" is directory entry 2, words 24..32: metadata at, length, table at, chunks, ...
    // Its chunks: 512 × 512 bytes, as many again, the rest.
    assert_eq!(word(&g, dir(&g, 2) + 3), 3);
    let mut broken = g.clone();
    broken[chunk_at(&g, 2, 0)].fill(0xff);
    assert!(matches!(read(&broken), Err(CacheError::BytesDecompress { index: 1, chunk: 0 })));
    let table = word(&g, dir(&g, 2) + 2) as usize * 8;
    let (second, third) = (word(&g, table + 2), word(&g, table + 4));
    let moved = with_word(&with_word(&g, table + 2, second - 1), table + 4, third + 1);
    assert!(matches!(read(&moved), Err(CacheError::BytesChunks(1))));
}

/// A region's read checks the archive's structure and its grid's first chunk as a whole
/// read does, and refuses a grid the archive does not hold; a box of no voxel holds no leaf
/// and answers nothing.
#[test]
fn a_region_checks_the_archives_structure() {
    let g = GOLDEN.to_vec();
    let extent = Bounds::Box { min: [0; 3], max: [9; 3] };
    let region = |b: &[u8]| region_from_bytes(b, 0, extent, &Limits::new(u64::MAX)).map(|_| ());
    assert!(region(&g).is_ok());
    assert!(matches!(
        region_from_bytes(&g, 2, extent, &Limits::new(u64::MAX)),
        Err(CacheError::NoGrid(2))
    ));
    assert!(matches!(
        region(&cache::to_bytes(&golden_entries(), &cache::WriteOptions::new()).unwrap()),
        Err(CacheError::BadMagic(_))
    ));
    assert!(matches!(region(&with_word(&g, 4, 256)), Err(CacheError::Inconsistent("header"))));
    assert!(matches!(
        region(&with_word(&g, dir(&g, 0) + 7, 1)),
        Err(CacheError::Inconsistent("directory"))
    ));
    assert!(matches!(region(&cut_short(&g)), Err(CacheError::Truncated(_))));
    assert!(matches!(region(&g[..g.len() - 32]), Err(CacheError::Inconsistent("last block"))));
    assert!(matches!(
        region(&with_word(&g, dir(&g, 0) + 5, 5)),
        Err(CacheError::Grid { index: 0, error: FormatError::WrongValueType { .. } })
    ));
    // Grid 1's damage is found by grid 0's region: its padding is checked.
    let table = word(&g, dir(&g, 1) + 2) as usize * 32 + word(&g, dir(&g, 1) + 3) as usize * 8;
    let mut padded = g.clone();
    padded[table] = 1;
    assert!(matches!(region(&padded), Err(CacheError::Inconsistent("padding"))));
    let empty = region_from_bytes(&g, 0, Bounds::Empty, &Limits::new(u64::MAX)).unwrap();
    let view = empty.view::<f32>().unwrap();
    assert_eq!(view.leaves().count(), 0);
    assert_eq!(view.locate([0, 0, 0]), Err(FormatError::OutsideRegion));
    let full =
        region_from_bytes(&g, 0, Bounds::Box { min: [-9; 3], max: [9; 3] }, &Limits::new(u64::MAX));
    let full = full.unwrap();
    let r = full.view::<f32>().unwrap();
    assert_eq!(
        r.locate([8, 8, 8]).unwrap(),
        from_bytes(&g, &Limits::new(u64::MAX)).unwrap().grids()[0]
            .view::<f32>()
            .unwrap()
            .locate([8, 8, 8])
            .unwrap()
    );
    assert!(matches!(r.locate([8, 8, 8]).unwrap(), ViewLocation::Tile(..)));
    assert_eq!(r.background().to_bits(), (-1.0_f32).to_bits());
}

/// A region about a root tile, and one about every leaf and tile, answer as the whole grid
/// does: a root tile holds no node to walk.
#[test]
fn a_region_about_a_root_tile_answers_as_the_whole_grid_does() {
    let t = build(
        &[[-1, 0, 0], [4096, 7, 9]],
        &[(TileLevel::Lower, [8, 8, 8]), (TileLevel::Root, [0, 8192, 0])],
    );
    let whole = from_bytes(GOLDEN, &Limits::new(u64::MAX)).unwrap();
    same_within(GOLDEN, &whole, &t, [0, 8192, 0], [4095, 12287, 4095]);
    same_within(GOLDEN, &whole, &t, [-5000; 3], [5000, 13000, 5000]);
}

/// A grid of one chunk, its nodes, is read as a region holding that chunk alone: the limit
/// bounds it alone.
#[test]
fn a_region_of_a_grid_of_one_chunk_holds_that_chunk_alone() {
    let t = build(&[], &[]);
    let e = CacheEntry::new(&meta("g", &[]), &t, &Field::new(&t, 2.0_f32)).unwrap();
    let bytes = to_bytes(&exact(std::slice::from_ref(&e)), &archive::WriteOptions::new()).unwrap();
    assert_eq!(word(&bytes, dir(&bytes, 0) + 3), 1, "one chunk");
    let held = u64::from(word(&bytes, word(&bytes, dir(&bytes, 0) + 2) as usize * 8)) * 32;
    let extent = Bounds::Box { min: [0; 3], max: [9; 3] };
    let r = region_from_bytes(&bytes, 0, extent, &Limits::new(held)).unwrap();
    assert_eq!(r.view::<f32>().unwrap().get([1, 2, 3]).unwrap().to_bits(), 2.0_f32.to_bits());
    assert!(matches!(
        region_from_bytes(&bytes, 0, extent, &Limits::new(held - 1)),
        Err(CacheError::FileTooLarge { length, .. }) if length == held
    ));
}

/// Each grid's leaf chunks are restored by its own cut: a quantised grid next to a grid cut
/// otherwise reads back as it does alone.
#[test]
fn each_grid_is_restored_by_its_own_cut() {
    let (g, r) = (golden_entries(), row(1300));
    let (tg, tr) = (
        build(
            &[[-1, 0, 0], [4096, 7, 9]],
            &[(TileLevel::Lower, [8, 8, 8]), (TileLevel::Root, [0, 8192, 0])],
        ),
        row_topology(1300),
    );
    let bits = |file: &CacheFile, i: usize, t: &Topology| -> Vec<u32> {
        let v = file.grids()[i].view::<f32>().unwrap();
        t.leaf_numbers().flat_map(|n| v.leaf(n).unwrap().map(f32::to_bits)).collect()
    };
    for encoding in [Encoding::Binary16, Encoding::EightBit] {
        let alone = |e: &CacheEntry| {
            from_bytes(
                &to_bytes(&encoded(&[(e, encoding)]), &archive::WriteOptions::new()).unwrap(),
                &Limits::new(u64::MAX),
            )
            .unwrap()
        };
        let (ga, ra) = (alone(&g[0]), alone(&r[0]));
        for (first, second) in
            [((&g[0], &tg, &ga), (&r[0], &tr, &ra)), ((&r[0], &tr, &ra), (&g[0], &tg, &ga))]
        {
            let both = to_bytes(
                &encoded(&[(first.0, encoding), (second.0, Encoding::Exact)]),
                &archive::WriteOptions::new(),
            )
            .unwrap();
            let file = from_bytes(&both, &Limits::new(u64::MAX)).unwrap();
            assert_eq!(bits(&file, 0, first.1), bits(first.2, 0, first.1), "{encoding:?}");
            let exact = from_bytes(
                &to_bytes(&exact(std::slice::from_ref(second.0)), &archive::WriteOptions::new())
                    .unwrap(),
                &Limits::new(u64::MAX),
            )
            .unwrap();
            assert_eq!(bits(&file, 1, second.1), bits(&exact, 0, second.1), "{encoding:?}");
        }
    }
}

/// Fails unless `listing` gives each grid and entry of bytes as the whole read `file` does.
fn lists(listing: &Listing, file: &CacheFile) {
    let (listed, read) = (listing.grids(), file.grids());
    assert_eq!(listed.len(), read.len());
    for (l, g) in listed.iter().zip(&read) {
        assert_eq!(l.index(), g.index());
        assert_eq!(l.meta(), g.meta());
        assert_eq!(l.bounds(), g.bounds());
        assert_eq!(l.value_type(), g.value_type());
        assert_eq!(l.encoding(), g.encoding());
    }
    let (listed, read) = (listing.bytes_entries(), file.bytes_entries());
    assert_eq!(listed.len(), read.len());
    for (l, b) in listed.iter().zip(&read) {
        assert_eq!((l.name.as_str(), &l.extra), (b.name, b.extra));
        assert_eq!(l.len, b.bytes.len() as u64);
    }
}

/// An archive of two grids and an entry of bytes, the bytes between them, as the committed
/// `archive_v3.bin` holds them.
fn with_bytes() -> Vec<u8> {
    let mut e = golden_entries();
    let extra = BTreeMap::from([("kind".to_owned(), "notes".to_owned())]);
    e.insert(1, CacheEntry::bytes("readme", extra, b"brodo, 2026".to_vec()).unwrap());
    to_bytes(&exact(&e), &archive::WriteOptions::new()).unwrap()
}

/// A listing gives each grid's number, metadata, bounds, value type and encoding, and each
/// entry of bytes' name, pairs and length, as a whole read does, without decompressing a
/// chunk: a file whose chunks are damaged is listed, though a whole read refuses it
/// (docs/formats.md §8.7; issue 2).
#[test]
fn a_listing_gives_what_a_whole_read_gives_without_decompressing() {
    for bytes in [
        GOLDEN.to_vec(),
        QUANTISED.to_vec(),
        with_bytes(),
        to_bytes(&exact(&[]), &archive::WriteOptions::new()).unwrap(),
    ] {
        lists(
            &list_from_bytes(&bytes).unwrap(),
            &from_bytes(&bytes, &Limits::new(u64::MAX)).unwrap(),
        );
    }
    let g = with_bytes();
    let listed = list_from_bytes(&g).unwrap();
    let mut broken = g.clone();
    // Grid 0 is directory entry 0, the entry of bytes 1, grid 1 entry 2: each one's first
    // chunk filled with what decompresses to nothing.
    for e in 0..3 {
        broken[chunk_at(&g, e, 0)].fill(0xff);
    }
    assert!(from_bytes(&broken, &Limits::new(u64::MAX)).is_err());
    lists(&list_from_bytes(&broken).unwrap(), &from_bytes(&g, &Limits::new(u64::MAX)).unwrap());
    assert_eq!(listed.grids().len(), 2);
    let path = scratch::dir().join("listed.brda");
    std::fs::write(&path, &broken).unwrap();
    // At a path it reads the header, the directory and each entry's metadata and table.
    let structure = structure_len(&g);
    assert!(structure < g.len() as u64);
    lists(
        &list(&path, &Limits::new(structure)).unwrap(),
        &from_bytes(&g, &Limits::new(u64::MAX)).unwrap(),
    );
    assert!(matches!(
        list(&path, &Limits::new(structure - 1)),
        Err(CacheError::FileTooLarge { length, .. }) if length == structure
    ));
}

/// The bytes a read at a path takes before any chunk: the header, the last block, the
/// directory, and each entry's metadata and chunk table with their padding
/// (docs/formats.md §8.6), for an archive of exact grids and entries of bytes.
fn structure_len(bytes: &[u8]) -> u64 {
    let count = count(bytes);
    let tables: usize = (0..count)
        .map(|e| {
            let d = dir(bytes, e);
            let table = word(bytes, d + 2) as usize * 32 + 8 * word(bytes, d + 3) as usize;
            table.next_multiple_of(32) - word(bytes, d) as usize * 32
        })
        .sum();
    (64 + 32 * count + tables) as u64
}

/// `row(1300)`'s archive, written at a path of its own under `name`.
fn seek_archive(name: &str) -> (Vec<u8>, std::path::PathBuf) {
    let bytes = to_bytes(&exact(&row(1300)), &archive::WriteOptions::new()).unwrap();
    let path = scratch::dir().join(name);
    std::fs::write(&path, &bytes).unwrap();
    (bytes, path)
}

/// Two regions alike: metadata, leaves, and each leaf's values bit for bit.
fn same_region<T: brodo::field::Stored + Copy>(
    a: &brodo::archive::Region,
    b: &brodo::archive::Region,
    bits: fn(T) -> Vec<u64>,
) {
    assert_eq!(a.meta(), b.meta());
    let (a, b) = (a.view::<T>().unwrap(), b.view::<T>().unwrap());
    assert_eq!(a.leaves().collect::<Vec<_>>(), b.leaves().collect::<Vec<_>>());
    for (n, _) in b.leaves() {
        let of = |l: &[T; 512]| l.iter().flat_map(|v| bits(*v)).collect::<Vec<_>>();
        assert_eq!(of(a.leaf(n).unwrap()), of(b.leaf(n).unwrap()));
    }
}

/// A region read at a path answers as a read of its bytes does, reading only the structure
/// and the chunks it decompresses, each with its padding: the limit bounds those, not the
/// file (docs/formats.md §8.6, ADR-0016).
#[test]
fn a_region_read_at_a_path_takes_only_what_it_needs() {
    let (bytes, path) = seek_archive("archive_seek.brda");
    let near = Bounds::Box { min: [0; 3], max: [7; 3] };
    let far = Bounds::Box { min: [8 * 1299, 0, 32], max: [8 * 1299, 0, 32] };
    for extent in [near, far, Bounds::Box { min: [0; 3], max: [8 * 1300, 8, 40] }] {
        let read = |grid| read_region(&path, grid, extent, &Limits::new(u64::MAX)).unwrap();
        let of_bytes =
            |grid| region_from_bytes(&bytes, grid, extent, &Limits::new(u64::MAX)).unwrap();
        same_region::<f32>(&read(0), &of_bytes(0), |v| vec![u64::from(v.to_bits())]);
        same_region::<[f64; 3]>(&read(1), &of_bytes(1), |v| v.map(f64::to_bits).to_vec());
    }
    // Grid 0, directory entry 0: the nodes, three chunks of leaves, the tiles; the
    // near box needs the nodes, the first leaf chunk and the tiles.
    assert_eq!(word(&bytes, dir(&bytes, 0) + 3), 5);
    let padded = |k: usize| {
        let r = chunk_at(&bytes, 0, k);
        (r.end.next_multiple_of(32) - r.start) as u64
    };
    let read_len = structure_len(&bytes) + padded(0) + padded(1) + padded(4);
    let table = word(&bytes, dir(&bytes, 0) + 2) as usize * 8;
    let raw = |k: usize| u64::from(word(&bytes, table + 2 * k)) * 32;
    let limit = read_len.max(raw(0) + raw(1) + raw(4));
    assert!(limit < bytes.len() as u64);
    assert!(read_region(&path, 0, near, &Limits::new(limit)).is_ok());
    assert!(matches!(
        read_region(&path, 0, near, &Limits::new(limit - 1)),
        Err(CacheError::FileTooLarge { length, .. }) if length == limit
    ));
}

/// A region read at a path checks the padding it reads, every entry's metadata and table
/// and its own chunks', and not the padding of a chunk it does not read, which a read of
/// the bytes refuses (docs/formats.md §8.6, ADR-0016).
#[test]
fn a_region_read_at_a_path_checks_the_padding_it_reads() {
    let (bytes, path) = seek_archive("archive_seek_padding.brda");
    let near = Bounds::Box { min: [0; 3], max: [7; 3] };
    // After grid 0's leaf chunk 3, which the near box does not need, and its chunk 1,
    // which it does; after grid 1's chunk table, which every read at a path takes.
    let table1 = word(&bytes, dir(&bytes, 1) + 2) as usize * 32
        + word(&bytes, dir(&bytes, 1) + 3) as usize * 8;
    for (at, answered) in
        [(chunk_at(&bytes, 0, 3).end, true), (chunk_at(&bytes, 0, 1).end, false), (table1, false)]
    {
        assert!(!at.is_multiple_of(32), "padding at {at}");
        let mut damaged = bytes.clone();
        damaged[at] = 1;
        assert!(matches!(
            region_from_bytes(&damaged, 0, near, &Limits::new(u64::MAX)),
            Err(CacheError::Inconsistent("padding"))
        ));
        std::fs::write(&path, &damaged).unwrap();
        let at_path = read_region(&path, 0, near, &Limits::new(u64::MAX));
        if answered {
            assert!(at_path.is_ok(), "{at}: {at_path:?}");
        } else {
            assert!(
                matches!(at_path, Err(CacheError::Inconsistent("padding"))),
                "{at}: {at_path:?}"
            );
        }
    }
    std::fs::write(&path, &bytes[..bytes.len() - 32]).unwrap();
    assert!(matches!(
        read_region(&path, 0, near, &Limits::new(u64::MAX)),
        Err(CacheError::Truncated(_) | CacheError::Inconsistent(_))
    ));
}

/// A listing refuses a file whose structure, or any entry's metadata, breaks the format,
/// whichever entry it is (docs/formats.md §8.7).
#[test]
fn a_listing_checks_the_structure_and_every_entrys_metadata() {
    let g = with_bytes();
    let listed = |b: &[u8]| list_from_bytes(b).map(|_| ());
    assert!(listed(&g).is_ok());
    assert!(matches!(
        listed(&cache::to_bytes(&golden_entries(), &cache::WriteOptions::new()).unwrap()),
        Err(CacheError::BadMagic(_))
    ));
    assert!(matches!(listed(&with_word(&g, 1, 1)), Err(CacheError::UnsupportedVersion(1))));
    assert!(matches!(listed(&with_word(&g, 4, 256)), Err(CacheError::Inconsistent("header"))));
    assert!(matches!(
        listed(&with_word(&g, dir(&g, 0) + 7, 2)),
        Err(CacheError::Inconsistent("directory"))
    ));
    assert!(matches!(listed(&cut_short(&g)), Err(CacheError::Truncated(_))));
    assert!(matches!(listed(&g[..g.len() - 32]), Err(CacheError::Inconsistent("last block"))));
    assert!(matches!(listed(&g[..g.len() - 1]), Err(CacheError::Inconsistent("length"))));
    let mut longer = g.clone();
    longer.extend([0; 32]);
    assert!(matches!(listed(&longer), Err(CacheError::Inconsistent("end"))));
    // The chunks of the entry of bytes, directory entry 1, add up to less than its
    // payload.
    assert!(matches!(
        listed(&with_word(&g, dir(&g, 1) + 4, word(&g, dir(&g, 1) + 4) + 1)),
        Err(CacheError::Inconsistent("chunk table"))
    ));
    let table = word(&g, dir(&g, 1) + 2) as usize * 32 + word(&g, dir(&g, 1) + 3) as usize * 8;
    let mut padded = g.clone();
    padded[table] = 1;
    assert!(matches!(listed(&padded), Err(CacheError::Inconsistent("padding"))));
    // The last grid's metadata, at directory words 24..32: its name "velocity" and unit
    // "mm" take 20 bytes, its voxel size and transform 120, then its bounds' kind.
    let meta = word(&g, dir(&g, 2)) as usize * 8;
    assert!(matches!(
        listed(&with_word(&g, meta + 35, 2)),
        Err(CacheError::Inconsistent("bounds"))
    ));
    // Its voxel size's first, from 0.5 to -0.5.
    let mut negative = g.clone();
    negative[meta * 4 + 27] ^= 0x80;
    assert!(listed(&negative).is_err());
    // The entry of bytes' length, after its name "readme", said to be past its block.
    let bytes_meta = word(&g, dir(&g, 1)) as usize * 8;
    assert!(matches!(
        listed(&with_word(&g, bytes_meta + 3, 40)),
        Err(CacheError::Inconsistent("entry of bytes"))
    ));
}

/// Grids are found by name in an archive's listing and in a file read whole, every grid of
/// the name in the file's order, an entry of bytes of the name not among them (issue 2).
#[test]
fn grids_are_found_by_name_every_match_in_order() {
    let t = row_topology(3);
    let f = numbered(&t, 0.0_f32, |k| k as f32);
    let grid = |name: &str| CacheEntry::new(&meta(name, &[]), &t, &f).unwrap();
    let entries = [
        grid("a"),
        CacheEntry::bytes("a", BTreeMap::new(), vec![1, 2, 3]).unwrap(),
        grid("b"),
        grid("a"),
    ];
    let bytes = to_bytes(&exact(&entries), &archive::WriteOptions::new()).unwrap();
    let listing = list_from_bytes(&bytes).unwrap();
    let numbers = |name: &str| -> Vec<usize> {
        listing.grids_named(name).iter().map(|g| g.index()).collect()
    };
    assert_eq!((numbers("a"), numbers("b"), numbers("c")), (vec![0, 2], vec![1], vec![]));
    for file in [
        from_bytes(&bytes, &Limits::new(u64::MAX)).unwrap(),
        cache::from_bytes(&cache::to_bytes(&entries, &cache::WriteOptions::new()).unwrap())
            .unwrap(),
    ] {
        let numbers = |name: &str| -> Vec<usize> {
            file.grids_named(name).iter().map(|g| g.index()).collect()
        };
        assert_eq!((numbers("a"), numbers("b"), numbers("c")), (vec![0, 2], vec![1], vec![]));
    }
    // The grid found is read alone as a region over its bounds.
    let found = listing.grids_named("b")[0];
    let region =
        region_from_bytes(&bytes, found.index(), found.bounds(), &Limits::new(u64::MAX)).unwrap();
    assert_eq!(region.meta(), found.meta());
}

/// An archive written entry by entry holds the bytes `to_bytes` gives for them (issue 4),
/// the committed files' among them; an entry refused for itself is not written, the writer
/// going on; version 2 is refused before a hidden file is made, and a writer dropped
/// unfinished keeps the old file (ADR-0067).
#[test]
fn an_archive_written_entry_by_entry_is_the_one_written_at_once() {
    let dir = scratch::dir().join("archive_by_entry");
    let _fresh = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("grids.brda");
    let e = all_entries();
    let mut w = Writer::create(&path, &archive::WriteOptions::new()).unwrap();
    for x in &e {
        w.push(x, &EntryOptions::default()).unwrap();
    }
    w.finish().unwrap();
    assert!(std::fs::read(&path).unwrap() == GOLDEN_2);
    let g = golden_entries();
    let mut w = Writer::create(&path, &archive::WriteOptions::new()).unwrap();
    for (x, encoding) in quantised(&g) {
        w.push(x, &EntryOptions::new(encoding)).unwrap();
    }
    w.finish().unwrap();
    assert!(std::fs::read(&path).unwrap() == QUANTISED);
    let t = build(&[[0, 0, 0]], &[]);
    let bytes = CacheEntry::new(&meta("g", &[]), &t, &Field::new(&t, 3_u8)).unwrap();
    let mut w = Writer::create(&path, &archive::WriteOptions::new()).unwrap();
    w.push(&g[0], &EntryOptions::default()).unwrap();
    assert!(matches!(
        w.push(&bytes, &EntryOptions::new(Encoding::Binary16)),
        Err(CacheError::NotQuantised { index: 1, value_type: Some(ValueType::U8) })
    ));
    w.push(&g[1], &EntryOptions::new(Encoding::EightBit)).unwrap();
    w.finish().unwrap();
    let want = to_bytes(
        &encoded(&[(&g[0], Encoding::Exact), (&g[1], Encoding::EightBit)]),
        &archive::WriteOptions::new(),
    )
    .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), want);
    assert!(matches!(Writer::create(&path, &version_2()), Err(CacheError::Streamed(2))));
    assert!(matches!(StreamWriter::new(Vec::new(), &version_2()), Err(CacheError::Streamed(2))));
    let mut w = Writer::create(&path, &archive::WriteOptions::new()).unwrap();
    w.push(&g[0], &EntryOptions::default()).unwrap();
    drop(w);
    assert_eq!(std::fs::read(&path).unwrap(), want);
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names, ["grids.brda"]);
}

/// An archive streamed to a writer that cannot seek, a pipe, holds the bytes `to_bytes`
/// gives (ADR-0067), and reads back.
#[test]
fn an_archive_streamed_to_a_pipe_is_the_one_written_at_once() {
    let (mut reader, writer) = std::io::pipe().unwrap();
    let read_all = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut reader, &mut bytes).unwrap();
        bytes
    });
    let g = golden_entries();
    let mut w = StreamWriter::new(writer, &archive::WriteOptions::new()).unwrap();
    for (x, encoding) in quantised(&g) {
        w.push(x, &EntryOptions::new(encoding)).unwrap();
    }
    drop(w.finish().unwrap());
    let bytes = read_all.join().unwrap();
    assert!(bytes == QUANTISED);
    assert_eq!(from_bytes(&bytes, &Limits::new(u64::MAX)).unwrap().grids().len(), 2);
}

/// Reads an archive of `n` entries of one byte three times, returning the seconds the
/// fastest read took, so that a test run beside it slows one read and not the verdict.
fn seconds_to_read(n: usize) -> f64 {
    let one = CacheEntry::bytes("b", BTreeMap::new(), vec![1]).unwrap();
    let bytes = to_bytes(&exact(&vec![one; n]), &archive::WriteOptions::new()).unwrap();
    (0..3)
        .map(|_| {
            let start = std::time::Instant::now();
            let read = from_bytes(&bytes, &Limits::new(u64::MAX)).unwrap();
            let took = start.elapsed().as_secs_f64();
            assert_eq!(read.bytes_entries().len(), n);
            took
        })
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn an_archives_read_takes_time_in_proportion_to_its_entries() {
    // A read whose time grew as the square of the entries took 64 times as long for 8 times
    // as many; one in proportion takes 8 times, and the margin is left to a busy machine.
    let few = seconds_to_read(2_000).max(1e-3);
    let many = seconds_to_read(16_000);
    assert!(many < 24.0 * few, "{many} s for 16000 entries against {few} s for 2000");
}

/// A path's listing and region read the parts a quantised grid's chunk table holds, its
/// ranges after its entries however the two fall into blocks, and refuse what they cannot
/// read by name: a directory beyond the file, or a chunk table running past it; a file of no
/// grid is listed as none (docs/formats.md §8.6 and §8.7).
#[test]
fn a_paths_listing_and_region_read_what_the_bytes_do() {
    let path = scratch::dir().join("archive_paths.brda");
    let extent = Bounds::Box { min: [0; 3], max: [40; 3] };
    for leaves in [1, 600, 1100, 1600, 2100] {
        let e = row(leaves);
        let bytes = to_bytes(
            &encoded(&[(&e[0], Encoding::EightBit), (&e[1], Encoding::EightBit)]),
            &archive::WriteOptions::new(),
        )
        .unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let at_path = format!("{:?}", list(&path, &Limits::new(u64::MAX)).unwrap());
        assert_eq!(at_path, format!("{:?}", list_from_bytes(&bytes).unwrap()), "{leaves}");
        for index in 0..2 {
            let a = read_region(&path, index, extent, &Limits::new(u64::MAX)).unwrap();
            let b = region_from_bytes(&bytes, index, extent, &Limits::new(u64::MAX)).unwrap();
            assert_eq!(format!("{:?}", a.meta()), format!("{:?}", b.meta()), "{leaves}");
            assert_eq!(a.extent(), b.extent(), "{leaves}");
        }
    }
    let g = GOLDEN.to_vec();
    let refused = |bytes: &[u8]| {
        std::fs::write(&path, bytes).unwrap();
        list(&path, &Limits::new(u64::MAX)).map(|_| ())
    };
    assert!(matches!(refused(&g[..32]), Err(CacheError::Truncated("last block"))));
    let whole = read(&path, &Limits::new(u64::MAX)).map(|_| ());
    assert!(matches!(whole, Err(CacheError::Truncated("last block"))), "{whole:?}");
    assert!(matches!(refused(&g[..64]), Err(CacheError::Inconsistent("last block"))));
    let table_beyond = with_word(&g, dir(&g, 0) + 2, 1 << 20);
    assert!(matches!(refused(&table_beyond), Err(CacheError::Inconsistent("chunk table"))));
    std::fs::write(&path, to_bytes(&exact(&[]), &archive::WriteOptions::new()).unwrap()).unwrap();
    assert_eq!(list(&path, &Limits::new(u64::MAX)).unwrap().grids().len(), 0);
}

/// A chunk may end at the end of the file, its length a whole number of blocks: an entry of
/// bytes whose chunk is an LZ4 block of 32 bytes, 14 literals, a match of 4 and 14 more,
/// which this writer does not make, is read whole or at a path (docs/formats.md §8.4).
#[test]
fn a_chunk_ending_at_the_end_of_the_file_is_read() {
    let first: Vec<u8> = (1..=14).collect();
    let last: Vec<u8> = (101..=114).collect();
    let bytes = [&first[..], &first[10..], &last[..]].concat();
    assert_eq!(bytes.len(), 32);
    let mut block = vec![0xe0];
    block.extend(&first);
    block.extend([4, 0, 0xe0]);
    block.extend(&last);
    assert_eq!(
        (block.len(), lz4_flex::block::decompress(&block, 32).unwrap()),
        (32, bytes.clone())
    );

    let e = CacheEntry::bytes("b", BTreeMap::new(), bytes.clone()).unwrap();
    let written = to_bytes(&exact(&[e]), &archive::WriteOptions::new()).unwrap();
    let table = word(&written, dir(&written, 0) + 2) as usize * 8;
    let start = (table * 4 + 8).next_multiple_of(32);
    let mut file = with_word(&written, table + 1, 32);
    let tail = file[dir(&file, 0) * 4..].to_vec();
    file.truncate(start);
    file.extend(&block);
    file.resize(file.len().next_multiple_of(32), 0);
    file.extend(&tail);
    let read = from_bytes(&file, &Limits::new(u64::MAX)).unwrap();
    assert_eq!(read.bytes_entries()[0].bytes, &bytes[..]);
    let path = scratch::dir().join("archive_chunk_at_end.brda");
    std::fs::write(&path, &file).unwrap();
    assert_eq!(list(&path, &Limits::new(u64::MAX)).unwrap().bytes_entries().len(), 1);
}

/// A region read at a path reads the last block at version 3 alone, as `read_region` states:
/// beside an entry of bytes whose metadata it reads, larger than the chunks it
/// decompresses, the least limit it takes at version 3 is that at version 2 and the last
/// block's 32 bytes.
#[test]
fn a_region_at_a_path_reads_the_last_block_at_version_3_alone() {
    let mut e = golden_entries();
    let extra = BTreeMap::from([("note".to_owned(), "x".repeat(200_000))]);
    e.push(CacheEntry::bytes("long", extra, Vec::new()).unwrap());
    let extent = Bounds::Box { min: [1000; 3], max: [1000; 3] };
    let least = |version: archive::WriteOptions, name: &str| {
        let path = scratch::dir().join(name);
        std::fs::write(&path, to_bytes(&exact(&e), &version).unwrap()).unwrap();
        let takes = |l: u64| read_region(&path, 0, extent, &Limits::new(l)).is_ok();
        let (mut low, mut high) = (0_u64, 1 << 30);
        assert!(takes(high) && !takes(low));
        while high - low > 1 {
            let mid = low + (high - low) / 2;
            *if takes(mid) { &mut high } else { &mut low } = mid;
        }
        high
    };
    let two = least(version_2(), "two.brda");
    assert!(two > 200_000, "{two}: the metadata read is what the limit bounds");
    assert_eq!(least(archive::WriteOptions::new(), "three.brda"), two + 32);
}
