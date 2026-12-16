//! Integration tier (TESTING.md §1, T16): each of brodo's readers that reads one input at a
//! path and as bytes gives the same result or the same refusal both ways, at the edges of
//! the limits each takes.

#[path = "support/edges.rs"]
mod edges;
#[path = "support/scratch.rs"]
mod scratch;

use brodo::Limits;
use brodo::archive::{self, list, list_from_bytes, read_region, region_from_bytes};
use brodo::cache;
use brodo::meta::Bounds;
use brodo::vdb::{self, Options};
use edges::edges;

/// Every file a test vector of each version holds of the cache and archive profiles.
const CACHE: [&str; 4] = ["cache_v3.bin", "cache_v2.bin", "cache_v3_empty.bin", "hermite_v3.bin"];
const ARCHIVE: [&str; 4] =
    ["archive_v3_grids.bin", "archive_v2_grids.bin", "archive_v3_quantised.bin", "archive_v2.bin"];
const VDB: [&str; 4] =
    ["vdb_by14_v225.bin", "vdb_by12_v224.bin", "vdb_vec_by14_v225.bin", "vdb_by14_none.bin"];

fn data(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name))
        .unwrap()
}

fn length(bytes: &[u8]) -> u64 {
    u64::try_from(bytes.len()).unwrap()
}

/// The error's variant, its figures left out.
fn refusal<E: std::fmt::Debug>(e: &E) -> String {
    format!("{e:?}").split([' ', '(']).next().unwrap_or("").to_owned()
}

/// `a`, read at a path, and `b`, read as bytes, alike: both read, and alike by `same`, or
/// refused as the same error. An error's figures may differ, a length counted first from a
/// file's length at a path and from what its bytes make (`CacheError::FileTooLarge`,
/// `VdbError::FileTooLarge`). Where `reading`, the limit at a path also counts the bytes
/// it reads, which bytes in memory do not: `a` may then be refused as too large where `b`
/// is read or refused otherwise, but never `b` alone.
fn alike<T, E: std::fmt::Debug>(
    a: &Result<T, E>,
    b: &Result<T, E>,
    same: impl Fn(&T, &T) -> bool,
    reading: bool,
    case: &str,
) {
    match (a, b) {
        (Ok(a), Ok(b)) => assert!(same(a, b), "{case}: read differently"),
        (Err(a), _) if reading && refusal(a) == "FileTooLarge" => {}
        (Err(a), Err(b)) => {
            assert_eq!(refusal(a), refusal(b), "{case}: {a:?} at a path, {b:?} as bytes");
        }
        (a, b) => {
            panic!("{case}: {:?} at a path, {:?} as bytes", a.as_ref().err(), b.as_ref().err())
        }
    }
}

/// `debug` with each topology's stamp left out, which differs between any two reads.
fn unstamped(debug: &str) -> String {
    let mut out = String::new();
    let mut rest = debug;
    while let Some(at) = rest.find("stamp: ") {
        out.push_str(&rest[..at]);
        rest = rest[at + 7..].trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out.push_str(rest);
    out
}

/// A cache file at a path, within a limit, gives what its bytes give, which take none; below
/// the least limit it takes, it is refused as too large.
#[test]
fn a_cache_file_at_a_path_reads_as_its_bytes() {
    let path = scratch::dir().join("file.brdc");
    for name in CACHE {
        let bytes = data(name);
        std::fs::write(&path, &bytes).unwrap();
        let whole = cache::from_bytes(&bytes).unwrap();
        let at_path = |l: u64| cache::read(&path, &Limits::new(l));
        for limit in edges(length(&bytes), &[&|l| at_path(l).is_ok()]) {
            match at_path(limit) {
                Ok(file) => {
                    assert_eq!(format!("{file:?}"), format!("{whole:?}"), "{name}, {limit}")
                }
                Err(e) => {
                    assert!(limit < length(&bytes), "{name}, {limit}: {e:?}");
                    assert!(
                        matches!(e, brodo::error::CacheError::FileTooLarge { .. }),
                        "{name}, {limit}: {e:?}"
                    );
                }
            }
        }
    }
}

/// An archive at a path gives what its bytes give, read whole and as each grid's region, at
/// the edges of the limit both take; its listing, at a path within a limit, what its bytes
/// give, which take none.
#[test]
fn an_archive_at_a_path_reads_as_its_bytes() {
    let path = scratch::dir().join("file.brda");
    let extent = Bounds::Box { min: [-16; 3], max: [16; 3] };
    for name in ARCHIVE {
        let bytes = data(name);
        std::fs::write(&path, &bytes).unwrap();
        let len = length(&bytes);
        let at_path = |l: u64| archive::read(&path, &Limits::new(l));
        let whole = |l: u64| archive::from_bytes(&bytes, &Limits::new(l));
        let file =
            |a: &cache::CacheFile, b: &cache::CacheFile| format!("{a:?}") == format!("{b:?}");
        for limit in edges(len, &[&|l| at_path(l).is_ok(), &|l| whole(l).is_ok()]) {
            alike(&at_path(limit), &whole(limit), file, false, &format!("{name}, {limit}"));
        }
        let grids = whole(u64::MAX).unwrap().grids().len();
        for index in 0..=grids {
            let a = |l: u64| read_region(&path, index, extent, &Limits::new(l));
            let b = |l: u64| region_from_bytes(&bytes, index, extent, &Limits::new(l));
            let region = |a: &archive::Region, b: &archive::Region| {
                (format!("{:?}", a.meta()), a.extent()) == (format!("{:?}", b.meta()), b.extent())
            };
            for limit in edges(len, &[&|l| a(l).is_ok(), &|l| b(l).is_ok()]) {
                let case = format!("{name}, region {index}, {limit}");
                alike(&a(limit), &b(limit), region, true, &case);
            }
        }
        let listed = format!("{:?}", list_from_bytes(&bytes).unwrap());
        let at_path = |l: u64| list(&path, &Limits::new(l));
        for limit in edges(len, &[&|l| at_path(l).is_ok()]) {
            match at_path(limit) {
                Ok(l) => assert_eq!(format!("{l:?}"), listed, "{name}, {limit}"),
                Err(e) => assert!(
                    matches!(e, brodo::error::CacheError::FileTooLarge { .. }),
                    "{name}, {limit}: {e:?}"
                ),
            }
        }
    }
}

/// An archive cut short, inside its header or after it, is refused at a path as its bytes
/// are, listed, read whole and read as a region.
#[test]
fn an_archive_cut_short_is_refused_at_a_path_as_its_bytes_are() {
    let path = scratch::dir().join("cut.brda");
    let extent = Bounds::Box { min: [-16; 3], max: [16; 3] };
    let bytes = data("archive_v3_grids.bin");
    let limits = Limits::new(u64::MAX);
    for cut in [0, 1, 20, 31, 32, 40, 64, 95, bytes.len() - 32, bytes.len() - 1] {
        let short = &bytes[..cut];
        std::fs::write(&path, short).unwrap();
        let case = format!("cut at {cut}");
        alike(&list(&path, &limits), &list_from_bytes(short), |_, _| true, false, &case);
        alike(
            &archive::read(&path, &limits),
            &archive::from_bytes(short, &limits),
            |_, _| true,
            false,
            &case,
        );
        let a = read_region(&path, 0, extent, &limits);
        alike(&a, &region_from_bytes(short, 0, extent, &limits), |_, _| true, false, &case);
        assert!(a.is_err(), "{case}");
    }
}

/// A `.vdb` file at a path gives what its bytes give, at the edges of the limit both take,
/// which at a path counts the file's length as well as what it makes.
#[test]
fn a_vdb_file_at_a_path_reads_as_its_bytes() {
    let path = scratch::dir().join("file.vdb");
    for name in VDB {
        let bytes = data(name);
        std::fs::write(&path, &bytes).unwrap();
        let options = |l: u64| Options::new("m", Limits::new(l));
        let at_path = |l: u64| vdb::read(&path, &options(l));
        let whole = |l: u64| vdb::from_bytes(&bytes, &options(l));
        let file = |a: &vdb::VdbFile, b: &vdb::VdbFile| {
            unstamped(&format!("{a:?}")) == unstamped(&format!("{b:?}"))
        };
        for limit in edges(length(&bytes), &[&|l| at_path(l).is_ok(), &|l| whole(l).is_ok()]) {
            alike(&at_path(limit), &whole(limit), file, true, &format!("{name}, {limit}"));
        }
    }
}
