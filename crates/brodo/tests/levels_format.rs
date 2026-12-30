//! Format tier (TESTING.md §1) for levels of grids (ADR-0068): a set written to a cache file
//! or an archive reads back with the same leaves, masks and values; the committed file keeps
//! its bytes; each rule of docs/formats.md §11.2, broken alone, is refused for that rule, and
//! by the document's reader too.

#[path = "support/scratch.rs"]
mod scratch;

use std::collections::BTreeMap;
use std::path::Path;

use brodo::cache::{CacheEntry, CacheFile, Version, WriteOptions, from_bytes, to_bytes};
use brodo::error::LevelsError;
use brodo::field::{Field, Stored};
use brodo::levels::{Levels, LevelsView};
use brodo::meta::{GridMeta, SDF_KEY, SDF_VERSION};
use brodo::topology::{LeafNumber, Topology};
use brodo::tree::{Coord, TileLevel};

const GOLDEN: &[u8] = include_bytes!("data/levels_v1.bin");

fn topology(leaves: &[Coord]) -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    for o in leaves {
        e.activate(*o).unwrap();
    }
    e.commit().unwrap().0
}

/// Three levels: the leaf at (−8, 0, 0) has octants 1 and 7 refined and octant 2 marked with
/// no leaf over it; of the next level's leaves the one over octant 1 is refined at its
/// octant 0, and the finest level holds a leaf past that octant's upper x side too.
fn levels() -> Levels {
    let topologies = vec![
        topology(&[[-8, 0, 0], [0, 0, 0]]),
        topology(&[[-8, 0, 0], [-8, 8, 8]]),
        topology(&[[-16, 0, 0], [-8, 0, 0]]),
    ];
    Levels::new(topologies, vec![vec![0b1000_0110, 0], vec![1, 0]]).unwrap()
}

/// Metadata whose voxels are not cubes, turned, and off the origin.
fn meta(name: &str) -> GridMeta {
    let mut m = GridMeta::new(name, [0.1, 0.2, 0.3], "millimeter").unwrap();
    m.transform = [[0.0, -0.2, 0.0, 5.0], [0.1, 0.0, 0.0, -7.0], [0.0, 0.0, 0.3, 0.7]];
    m.extra.insert("made".to_owned(), "by hand".to_owned());
    m
}

/// A field on `t` whose values follow the leaf's number and the place.
fn field<T: Stored>(t: &Topology, value: impl Fn(u32, u32) -> T, background: T) -> Field<T> {
    let mut f = Field::new(t, background);
    for n in t.leaf_numbers() {
        for (x, place) in f.leaf_mut(t, n).unwrap().iter_mut().zip(0..) {
            *x = value(n.get(), place);
        }
    }
    f
}

fn pressure(t: &Topology) -> Field<f32> {
    field(t, |n, i| f32::from(u16::try_from(1000 * n + i).unwrap()) * 0.5, -1.0)
}

fn velocity(t: &Topology) -> Field<[f64; 3]> {
    field(t, |n, i| [f64::from(n), f64::from(i), 0.25], [0.0; 3])
}

/// The golden set's entries: masks, then a pressure on each level, and a velocity on level 0.
fn entries(levels: &Levels) -> Vec<CacheEntry> {
    let mut out = vec![levels.masks_entry("golden", "refined")];
    for l in 0..levels.count() {
        let f = pressure(levels.topology(l).unwrap());
        out.push(levels.entry("golden", l, &meta("pressure"), &f).unwrap());
    }
    let v = velocity(levels.topology(0).unwrap());
    out.push(levels.entry("golden", 0, &meta("velocity"), &v).unwrap());
    out
}

fn written(entries: &[CacheEntry]) -> Vec<u8> {
    to_bytes(entries, &WriteOptions::new()).unwrap()
}

/// The set's leaves, masks and values as the golden set has them, read from `file`.
fn assert_golden(file: &CacheFile) {
    let ours = levels();
    assert_eq!(LevelsView::names(file), ["golden"]);
    let view = LevelsView::find(file, "golden").unwrap();
    let read = view.to_levels().unwrap();
    assert_eq!((view.count(), read.count()), (3, 3));
    assert!(!view.is_full() && !read.is_full());
    for l in 0..3 {
        let (t, was) = (read.topology(l).unwrap(), ours.topology(l).unwrap());
        assert_eq!(t.leaf_count(), was.leaf_count());
        for n in t.leaf_numbers() {
            assert_eq!(t.leaf_origin(n).unwrap(), was.leaf_origin(n).unwrap());
            assert_eq!(view.refined(l, n).unwrap(), ours.refined(l, n).unwrap());
            assert_eq!(read.refined(l, n).unwrap(), ours.refined(l, n).unwrap());
        }
        let g = view.grids(l).unwrap()[0];
        assert_eq!(
            (g.meta().name.as_str(), g.meta().extra["made"].as_str()),
            ("pressure", "by hand")
        );
        let f = g.view::<f32>().unwrap().thaw_on(t).unwrap();
        let expected = pressure(was);
        for n in t.leaf_numbers() {
            let bits = |x: &[f32; 512]| x.map(f32::to_bits);
            assert_eq!(bits(f.leaf(t, n).unwrap()), bits(expected.leaf(was, n).unwrap()));
        }
    }
    assert_eq!(view.grids(0).unwrap()[1].meta().name, "velocity");
    assert_eq!(view.grids(1).unwrap().len(), 1);
}

#[test]
fn format_version_1_keeps_its_bytes() {
    let bytes = written(&entries(&levels()));
    if bytes != GOLDEN {
        let path = scratch::dir().join("levels_v1.bin");
        std::fs::write(&path, &bytes).unwrap();
        panic!("the bytes of levels format version 1 changed; they are at {}", path.display());
    }
    assert_golden(&from_bytes(GOLDEN).unwrap());
}

#[test]
fn a_set_reads_back_from_a_cache_file_of_version_2_in_any_order() {
    let mut e = entries(&levels());
    // The coarsest level's pressure stays before its velocity: the file's order is theirs.
    e.swap(1, 3);
    e.swap(2, 3);
    e.rotate_left(1);
    let two = WriteOptions::new().with_version(Version::Two);
    assert_golden(&from_bytes(&to_bytes(&e, &two).unwrap()).unwrap());
}

#[cfg(feature = "archive")]
#[test]
fn a_set_reads_back_from_an_archive() {
    let options = brodo::archive::WriteOptions::new();
    let entries = entries(&levels());
    let exact: Vec<_> =
        entries.iter().map(|e| (e, brodo::archive::EntryOptions::default())).collect();
    let bytes = brodo::archive::to_bytes(&exact, &options).unwrap();
    assert_golden(&brodo::archive::from_bytes(&bytes, &brodo::Limits::new(1 << 20)).unwrap());
}

#[test]
fn a_levels_grid_has_half_the_voxel_of_the_one_above_its_corners_aligned() {
    let file = from_bytes(GOLDEN).unwrap();
    let view = LevelsView::find(&file, "golden").unwrap();
    let corner = |m: &GridMeta, v: [f64; 3]| {
        m.transform.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2] + r[3])
    };
    for l in 0..2 {
        let (a, b) = (view.grids(l).unwrap()[0].meta(), view.grids(l + 1).unwrap()[0].meta());
        assert_eq!(a.voxel_size.map(|s| (s / 2.0).to_bits()), b.voxel_size.map(f64::to_bits));
        // Powers of two alone move, so the corner is the same bits.
        let bits = |x: [f64; 3]| x.map(f64::to_bits);
        assert_eq!(bits(corner(a, [1.0, 2.0, -4.0])), bits(corner(b, [2.0, 4.0, -8.0])));
    }
}

#[test]
fn a_writer_refuses_a_brodo_key_and_a_field_of_another_topology() {
    let levels = levels();
    let f = pressure(levels.topology(1).unwrap());
    for key in [SDF_KEY, "brodo.levels.set"] {
        let mut m = meta("x");
        m.extra.insert(key.to_owned(), SDF_VERSION.to_owned());
        let e = levels.entry("s", 1, &m, &f);
        assert!(matches!(e, Err(LevelsError::ReservedKey(k)) if k == key));
    }
    assert!(matches!(levels.entry("s", 0, &meta("x"), &f), Err(LevelsError::Cache(_))));
    assert!(matches!(levels.entry("s", 3, &meta("x"), &f), Err(LevelsError::UnknownLevel(3))));
}

/// A grid or the masks of the golden set, taken apart to be broken.
struct Parts {
    /// Level, metadata without the format's keys halved, topology.
    grids: Vec<(GridMeta, Topology)>,
    masks: Vec<(BTreeMap<String, String>, Vec<u8>)>,
}

fn key(name: &str) -> String {
    format!("brodo.levels.{name}")
}

fn keys(own: &str, value: &str) -> BTreeMap<String, String> {
    [("version", "1"), ("set", "golden"), (own, value)].map(|(k, v)| (key(k), v.to_owned())).into()
}

impl Parts {
    /// The golden set's, one grid a level.
    fn golden() -> Parts {
        let levels = levels();
        let mut m = meta("pressure");
        let mut grids = Vec::new();
        for l in 0..levels.count() {
            m.extra = keys("level", &l.to_string());
            grids.push((m.clone(), levels.topology(l).unwrap().clone()));
            m.voxel_size = m.voxel_size.map(|s| s / 2.0);
            m.transform = m.transform.map(|r| [r[0] / 2.0, r[1] / 2.0, r[2] / 2.0, r[3]]);
        }
        Parts { grids, masks: vec![(keys("count", "3"), vec![0b1000_0110, 0, 1, 0])] }
    }

    fn write(&self) -> Vec<u8> {
        let grid = |(m, t): &(GridMeta, Topology)| {
            CacheEntry::with_reserved_keys(m, t, &pressure(t)).unwrap()
        };
        let mut out: Vec<CacheEntry> = self.grids.iter().map(grid).collect();
        for (extra, bytes) in &self.masks {
            out.push(CacheEntry::bytes_with_reserved_keys("m", extra.clone(), bytes.clone()));
        }
        written(&out)
    }
}

/// A break of the golden set's parts, the rule of docs/formats.md §11.2 it breaks, and
/// whether the error names it.
type Break = (&'static str, fn(&mut Parts), fn(&LevelsError) -> bool);

/// `t` with a lower tile added at `o`.
fn tiled(t: &Topology, o: Coord) -> Topology {
    let mut e = t.edit();
    e.add_tile(TileLevel::Lower, o).unwrap();
    e.commit().unwrap().0
}

const BREAKS: &[Break] = &[
    ("1: no masks", |p| p.masks.clear(), |e| matches!(e, LevelsError::Missing(_))),
    ("1: two masks", |p| p.masks.push(p.masks[0].clone()), |e| matches!(e, LevelsError::TwoMasks)),
    (
        "1: a grid's version",
        |p| drop(p.grids[1].0.extra.insert(key("version"), "2".into())),
        |e| matches!(e, LevelsError::UnsupportedVersion(v) if v == "2"),
    ),
    (
        "1: the masks' version",
        |p| drop(p.masks[0].0.remove(&key("version"))),
        |e| matches!(e, LevelsError::UnsupportedVersion(v) if v.is_empty()),
    ),
    (
        "1: a key too many on a grid",
        |p| drop(p.grids[0].0.extra.insert(key("count"), "3".into())),
        |e| matches!(e, LevelsError::BadKey(k) if *k == key("count")),
    ),
    (
        "1: a key too many on the masks",
        |p| drop(p.masks[0].0.insert(key("note"), String::new())),
        |e| matches!(e, LevelsError::BadKey(k) if *k == key("note")),
    ),
    (
        "1: no level",
        |p| drop(p.grids[2].0.extra.remove(&key("level"))),
        |e| matches!(e, LevelsError::BadKey(k) if *k == key("level")),
    ),
    (
        "1: a leading zero",
        |p| drop(p.grids[2].0.extra.insert(key("level"), "02".into())),
        |e| matches!(e, LevelsError::BadKey(k) if *k == key("level")),
    ),
    (
        "1: a sign",
        |p| drop(p.masks[0].0.insert(key("count"), "+3".into())),
        |e| matches!(e, LevelsError::BadKey(k) if *k == key("count")),
    ),
    (
        "1: a count of 0",
        |p| drop(p.masks[0].0.insert(key("count"), "0".into())),
        |e| matches!(e, LevelsError::NoLevels),
    ),
    (
        "1: a count past the grids",
        |p| drop(p.masks[0].0.insert(key("count"), "18446744073709551615".into())),
        |e| matches!(e, LevelsError::Missing(what) if what == "grid of level 3"),
    ),
    (
        "1: a level past the count",
        |p| drop(p.masks[0].0.insert(key("count"), "2".into())),
        |e| matches!(e, LevelsError::UnknownLevel(2)),
    ),
    (
        "1: a level without a grid",
        |p| drop(p.grids.remove(1)),
        |e| matches!(e, LevelsError::Missing(what) if what == "grid of level 1"),
    ),
    (
        "2: other leaves",
        |p| p.grids.push((p.grids[0].0.clone(), topology(&[[-8, 0, 0], [0, 8, 0]]))),
        |e| matches!(e, LevelsError::OtherTopology(0)),
    ),
    (
        "2: other tiles",
        |p| p.grids.push((p.grids[0].0.clone(), tiled(&p.grids[0].1, [8, 0, 0]))),
        |e| matches!(e, LevelsError::OtherTopology(0)),
    ),
    (
        "3: a level's grids of two units",
        |p| {
            p.grids.push(p.grids[1].clone());
            p.grids[3].0.unit = "inch".into();
        },
        |e| matches!(e, LevelsError::Spacing(1)),
    ),
    (
        "3: a voxel size not half",
        |p| p.grids[2].0.voxel_size[1] = p.grids[2].0.voxel_size[1].next_up(),
        |e| matches!(e, LevelsError::Spacing(2)),
    ),
    (
        "3: a corner moved",
        |p| p.grids[1].0.transform[2][3] = 0.8,
        |e| matches!(e, LevelsError::Spacing(1)),
    ),
    (
        "3: a transform not half, by a zero's sign",
        |p| p.grids[1].0.transform[0][0] = -0.0,
        |e| matches!(e, LevelsError::Spacing(1)),
    ),
    ("4: a mask short", |p| p.masks[0].1.truncate(3), |e| matches!(e, LevelsError::MaskCount)),
    ("4: a mask more", |p| p.masks[0].1.push(0), |e| matches!(e, LevelsError::MaskCount)),
    (
        "5: a tile on a finer level",
        |p| p.grids[1].1 = tiled(&p.grids[1].1, [8, 0, 0]),
        |e| matches!(e, LevelsError::Tile(1)),
    ),
    (
        "6: a leaf refined past the range",
        |p| {
            p.grids[0].1 = topology(&[[-8, 0, 0], [1 << 30, 0, 0]]);
            p.masks[0].1[1] = 1;
        },
        |e| matches!(e, LevelsError::OutOfRange { level: 0, leaf: [1_073_741_824, 0, 0] }),
    ),
    (
        "7: a leaf over nothing marked",
        |p| p.masks[0].1[0] = 0b1000_0100,
        |e| matches!(e, LevelsError::Unmarked { level: 1, leaf: [-8, 0, 0] }),
    ),
    (
        "7: a leaf past a lower side",
        |p| p.grids[2].1 = topology(&[[-24, 0, 0], [-16, 0, 0]]),
        |e| matches!(e, LevelsError::Unmarked { level: 2, leaf: [-24, 0, 0] }),
    ),
];

/// Runs the document's reader over the files and gives the first verdict line of each.
fn document_says(paths: &[String]) -> Vec<String> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/audit/formats.py");
    let run = std::process::Command::new("python3")
        .arg("-I")
        .arg(script)
        .arg("--brief")
        .args(paths)
        .output()
        .expect("python3 runs the document's reader");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let out = String::from_utf8(run.stdout).unwrap();
    out.lines().filter(|l| l.starts_with("levels ")).map(str::to_owned).collect()
}

#[test]
fn a_set_breaking_one_rule_is_refused_for_it_by_the_crate_and_by_the_document() {
    let dir = scratch::dir();
    let mut paths = Vec::new();
    let mut put = |bytes: &[u8]| {
        let path = dir.join(format!("{}.bin", paths.len()));
        std::fs::write(&path, bytes).unwrap();
        paths.push(path.display().to_string());
    };
    let whole = Parts::golden().write();
    assert!(LevelsView::find(&from_bytes(&whole).unwrap(), "golden").is_ok());
    put(&whole);
    for (what, break_it, names_it) in BREAKS {
        let mut parts = Parts::golden();
        break_it(&mut parts);
        let bytes = parts.write();
        let file = from_bytes(&bytes).unwrap();
        let e = LevelsView::find(&file, "golden").map(|_| what).unwrap_err();
        assert!(names_it(&e), "{what}: {e:?}");
        put(&bytes);
    }
    let said = document_says(&paths);
    assert_eq!(said.len(), BREAKS.len() + 1);
    assert_eq!(said[0], "levels 676f6c64656e ok 3");
    for ((what, ..), line) in BREAKS.iter().zip(&said[1..]) {
        assert!(line.starts_with("levels 676f6c64656e refused"), "{what}: {line}");
    }
}

#[test]
fn a_set_is_found_among_others_and_one_not_there_is_missing() {
    let mut parts = Parts::golden();
    let mut other = Parts::golden();
    for (m, _) in &mut other.grids {
        m.extra.insert(key("set"), "other".to_owned());
    }
    other.masks[0].0.insert(key("set"), "other".to_owned());
    // The other set broken does not touch the first.
    other.masks[0].1.clear();
    parts.grids.extend(other.grids);
    parts.masks.extend(other.masks);
    let bytes = parts.write();
    let file = from_bytes(&bytes).unwrap();
    assert_eq!(LevelsView::names(&file), ["golden", "other"]);
    let view = LevelsView::find(&file, "golden").unwrap();
    assert!(matches!(LevelsView::find(&file, "other"), Err(LevelsError::MaskCount)));
    assert!(matches!(LevelsView::find(&file, "none"), Err(LevelsError::Missing(_))));
    assert!(matches!(view.grids(3), Err(LevelsError::UnknownLevel(3))));
    assert!(matches!(view.refined(3, LeafNumber::new(0)), Err(LevelsError::UnknownLevel(3))));
    assert_eq!(view.refined(0, LeafNumber::new(9)).unwrap(), 0);
}
