//! Format tier (TESTING.md §1) for Hermite data on levels (ADR-0068): a set written to a
//! cache file or an archive reads back as it was; the committed file keeps its bytes; each
//! rule of docs/formats.md §12.2, broken alone, is refused for that rule, and by the
//! document's reader too; and a reader of sets alone does not find the set.

#[path = "support/hermite_levels.rs"]
mod hermite_levels;
#[path = "support/scratch.rs"]
mod scratch;

use std::collections::BTreeMap;
use std::path::Path;

use brodo::cache::{CacheEntry, CacheFile, Version, WriteOptions, from_bytes, to_bytes};
use brodo::error::{HermiteError, LevelsError, Rule};
use brodo::field::Field;
use brodo::hermite::{Crossing, HermiteLevels, HermiteLevelsView, HermiteView};
use brodo::levels::LevelsView;
use brodo::meta::{GridMeta, SDF_KEY};
use brodo::topology::{LeafNumber, Topology};
use brodo::tree::{Axis, Coord};
use hermite_levels::{Ball, Stage, crossing, point};

const GOLDEN: &[u8] = include_bytes!("data/hermite_levels_v1.bin");

/// A small ball in one leaf of level 0, its octant 0 refined, which the ball passes out of,
/// and of the next level's leaf octant 1; every seventh crossing of a leaf in group 1.
fn stage() -> Stage {
    let ball = Ball { centre: [3.3, 2.2, 2.1], radius: 1.4 };
    let coarse = |_: Coord| 1;
    let fine = |o: Coord| if o == [0; 3] { 2 } else { 0 };
    let mut s = Stage::of(ball, &[[0; 3]], None, &[&coarse, &fine], &|_| false);
    for leaf in s.levels.iter_mut().flat_map(|l| l.values_mut()) {
        for c in leaf.crossings.values_mut().step_by(7) {
            *c = Crossing::new(c.fraction, c.normal, 1);
        }
    }
    s
}

fn names() -> Vec<String> {
    vec![String::new(), "skin".to_owned()]
}

fn set() -> HermiteLevels {
    let s = stage();
    s.make(s.levels().unwrap(), names()).unwrap()
}

/// Metadata of an oblong voxel, turned and off the origin.
fn meta() -> GridMeta {
    let mut m = GridMeta::new("ball", [0.1, 0.2, 0.3], "millimeter").unwrap();
    m.transform = [[0.0, -0.2, 0.0, 5.0], [0.1, 0.0, 0.0, -7.0], [0.0, 0.0, 0.3, 0.7]];
    m.extra.insert("made".to_owned(), "by hand".to_owned());
    m
}

fn written(entries: &[CacheEntry]) -> Vec<u8> {
    to_bytes(entries, &WriteOptions::new()).unwrap()
}

/// The set named `golden` in `file` is the golden one, in place and copied.
fn assert_golden(file: &CacheFile) {
    let s = stage();
    assert_eq!(HermiteLevelsView::names(file), ["golden"]);
    let view = HermiteLevelsView::find(file, "golden").unwrap();
    let copy = view.to_hermite_levels().unwrap();
    assert_eq!((view.group_names(), copy.group_names()), (&names()[..], &names()[..]));
    assert_eq!((view.levels().count(), copy.levels().count()), (3, 3));
    for l in 0..3 {
        let t = copy.levels().topology(l).unwrap();
        assert_eq!(t.leaf_count(), s.levels[l].len());
        for n in t.leaf_numbers() {
            let leaf = &s.levels[l][&t.leaf_origin(n).unwrap()];
            assert_eq!(copy.levels().refined(l, n).unwrap(), leaf.mask);
            assert_eq!(copy.signs(l).unwrap().leaf(t, n).unwrap(), &leaf.signs);
            assert_eq!(view.signs(l).unwrap().leaf(n).unwrap(), &leaf.signs);
            for (a, axis) in Axis::ALL.into_iter().enumerate() {
                for place in 0..512 {
                    let c = leaf.crossings.get(&(a, place)).copied();
                    assert_eq!(copy.crossings(l).unwrap().get(n, axis, place), c);
                    assert_eq!(view.crossing(l, n, axis, place).unwrap(), c);
                }
            }
        }
        let none = LeafNumber::new(u32::try_from(t.leaf_count()).unwrap());
        assert_eq!(view.crossing(l, none, Axis::X, 0).unwrap(), None);
        assert_eq!(view.crossing(l, LeafNumber::new(0), Axis::X, 512).unwrap(), None);
    }
    for e in [view.signs(3).map(drop), view.crossing(3, LeafNumber::new(0), Axis::X, 0).map(drop)] {
        assert!(matches!(e, Err(HermiteError::Levels(LevelsError::UnknownLevel(3)))));
    }
}

#[test]
fn format_version_1_keeps_its_bytes() {
    // What the golden set is to have: leaves past the regions' upper sides, and two groups.
    let s = stage();
    let past = |l: usize| s.levels[l].keys().filter(|o| !s.blocks(l).contains(o)).count();
    assert!(past(1) > 0 && past(2) > 0, "{} and {} leaves", past(1), past(2));
    let bytes = written(&set().entries("golden", &meta()).unwrap());
    if bytes != GOLDEN {
        let path = scratch::dir().join("hermite_levels_v1.bin");
        std::fs::write(&path, &bytes).unwrap();
        panic!("the bytes of version 1 changed; they are at {}", path.display());
    }
    assert_golden(&from_bytes(GOLDEN).unwrap());
}

#[test]
fn a_set_reads_back_from_a_cache_file_of_version_2_in_any_order() {
    let mut entries = set().entries("golden", &meta()).unwrap();
    entries.reverse();
    let two = WriteOptions::new().with_version(Version::Two);
    assert_golden(&from_bytes(&to_bytes(&entries, &two).unwrap()).unwrap());
}

#[cfg(feature = "archive")]
#[test]
fn a_set_reads_back_from_an_archive() {
    let entries = set().entries("golden", &meta()).unwrap();
    let exact: Vec<_> =
        entries.iter().map(|e| (e, brodo::archive::EntryOptions::default())).collect();
    let options = brodo::archive::WriteOptions::new();
    let bytes = brodo::archive::to_bytes(&exact, &options).unwrap();
    assert_golden(&brodo::archive::from_bytes(&bytes, &brodo::Limits::new(1 << 20)).unwrap());
}

/// The set is levels to any reader of levels, which may hold other fields, and no set alone.
#[test]
fn a_set_is_levels_with_other_fields_and_no_set_alone() {
    let set = set();
    let mut entries = set.entries("golden", &meta()).unwrap();
    let heat = Field::new(set.levels().topology(1).unwrap(), 1.5_f32);
    entries.push(set.levels().entry("golden", 1, &meta(), &heat).unwrap());
    let file = from_bytes(&written(&entries)).unwrap();
    assert_golden(&file);
    assert_eq!(LevelsView::find(&file, "golden").unwrap().grids(1).unwrap().len(), 2);
    assert!(HermiteView::names(&file).is_empty());
    assert!(matches!(HermiteView::find(&file, "golden"), Err(HermiteError::Missing("sign"))));
    assert!(matches!(
        HermiteLevelsView::find(&file, "other"),
        Err(HermiteError::Levels(LevelsError::Missing(_)))
    ));
}

#[test]
fn a_writer_refuses_a_brodo_key() {
    for key in [SDF_KEY, "brodo.hermite_levels.set"] {
        let mut m = meta();
        m.extra.insert(key.to_owned(), "1".to_owned());
        let e = set().entries("s", &m);
        assert!(matches!(e, Err(HermiteError::Levels(LevelsError::ReservedKey(k))) if k == key));
    }
}

impl Stage {
    /// The bytes of level `l`'s entry of crossings (docs/formats.md §4.1), on its topology `t`.
    pub fn crossing_bytes(&self, l: usize, t: &Topology) -> Vec<u8> {
        let leaves = || t.leaf_numbers().map(|n| &self.levels[l][&t.leaf_origin(n).unwrap()]);
        let mut out = Vec::new();
        for leaf in leaves() {
            let mut bits = [0_u8; 192];
            for (axis, place) in leaf.crossings.keys() {
                bits[64 * axis + place / 8] |= 1 << (place % 8);
            }
            out.extend(bits);
        }
        for c in leaves().flat_map(|leaf| leaf.crossings.values()) {
            out.extend(c.fraction.to_le_bytes());
            out.extend(c.normal.iter().flat_map(|x| x.to_le_bytes()));
            out.extend(c.group.to_le_bytes());
        }
        out
    }
}

type Pairs = BTreeMap<String, String>;

/// The golden set's file taken apart, each part as the format writes it, to be broken.
struct Parts {
    stage: Stage,
    /// Each sign grid's level and metadata.
    signs: Vec<(usize, GridMeta)>,
    /// Each entry of crossings' level and pairs.
    crossings: Vec<(usize, Pairs)>,
    masks: Vec<u8>,
    /// Bytes to cut from the end of level 1's crossings.
    cut: usize,
    background: u8,
    /// A grid of level 1 beside its sign grid.
    beside: bool,
    /// Level 1's sign grid written as `f32`.
    as_f32: bool,
}

fn key(name: &str) -> String {
    format!("brodo.hermite_levels.{name}")
}

fn level_key(name: &str) -> String {
    format!("brodo.levels.{name}")
}

fn pairs(field: &str) -> Pairs {
    [("version", "1"), ("set", "golden"), ("field", field)]
        .map(|(k, v)| (key(k), v.to_owned()))
        .into()
}

fn on_level(l: usize) -> Pairs {
    [("version", "1".to_owned()), ("set", "golden".to_owned()), ("level", l.to_string())]
        .map(|(k, v)| (level_key(k), v))
        .into()
}

impl Parts {
    fn golden() -> Parts {
        let stage = stage();
        let mut m = meta();
        let mut signs = Vec::new();
        let mut crossings = Vec::new();
        for l in 0..3 {
            m.extra = pairs("sign");
            m.extra.extend(on_level(l));
            m.extra.insert("made".to_owned(), "by hand".to_owned());
            if l == 0 {
                m.extra.insert(key("group.1"), "skin".to_owned());
            }
            signs.push((l, m.clone()));
            m.voxel_size = m.voxel_size.map(|s| s / 2.0);
            m.transform = m.transform.map(|r| [r[0] / 2.0, r[1] / 2.0, r[2] / 2.0, r[3]]);
            let mut p = pairs("crossings");
            p.insert(key("level"), l.to_string());
            crossings.push((l, p));
        }
        let masks = Parts::masks(&stage);
        let (cut, background, beside, as_f32) = (0, 0, false, false);
        Parts { stage, signs, crossings, masks, cut, background, beside, as_f32 }
    }

    /// Each level's sign grid and crossings, then the masks, as `HermiteLevels::entries` puts
    /// them.
    fn entries(&self) -> Vec<CacheEntry> {
        let topologies: Vec<_> = (0..3).map(|l| self.stage.topology(l)).collect();
        let mut grids = Vec::new();
        for (l, m) in &self.signs {
            let t = &topologies[*l];
            let mut signs = self.stage.part(*l, t).0;
            if *l == 1 && self.background != 0 {
                let was = signs;
                signs = Field::new(t, self.background);
                for n in t.leaf_numbers() {
                    *signs.leaf_mut(t, n).unwrap() = *was.leaf(t, n).unwrap();
                }
            }
            grids.push(if *l == 1 && self.as_f32 {
                CacheEntry::with_reserved_keys(m, t, &Field::new(t, 0.0_f32)).unwrap()
            } else {
                CacheEntry::with_reserved_keys(m, t, &signs).unwrap()
            });
            if *l == 1 && self.beside {
                let mut m = m.clone();
                m.extra = on_level(1);
                let heat = Field::new(t, 1.5_f32);
                grids.push(CacheEntry::with_reserved_keys(&m, t, &heat).unwrap());
            }
        }
        let mut bytes = Vec::new();
        for (l, p) in &self.crossings {
            let mut b = self.stage.crossing_bytes(*l, &topologies[*l]);
            b.truncate(b.len() - if *l == 1 { self.cut } else { 0 });
            bytes.push(CacheEntry::bytes_with_reserved_keys("ball", p.clone(), b));
        }
        let mut out = Vec::new();
        let mut bytes = bytes.into_iter();
        for g in grids {
            out.push(g);
            out.extend(bytes.next());
        }
        out.extend(bytes);
        let count = [("version", "1"), ("set", "golden"), ("count", "3")]
            .map(|(k, v)| (level_key(k), v.to_owned()));
        out.push(CacheEntry::bytes_with_reserved_keys("ball", count.into(), self.masks.clone()));
        out
    }

    fn grid(&mut self, l: usize) -> &mut Pairs {
        &mut self.signs[l].1.extra
    }

    fn bytes(&mut self, l: usize) -> &mut Pairs {
        &mut self.crossings[l].1
    }

    /// The first crossing of level `l`, and its leaf's origin, axis and place.
    fn first(&mut self, l: usize) -> &mut Crossing {
        self.stage.levels[l].values_mut().flat_map(|l| l.crossings.values_mut()).next().unwrap()
    }
}

/// Whether the error is level `l`'s break of `rule`.
fn broke(e: &HermiteError, l: usize, rule: Rule) -> bool {
    matches!(e, HermiteError::OnLevel { level, source } if *level == l
        && matches!(**source, HermiteError::Violation { rule: r, .. } if r == rule))
}

/// A break of the golden set's parts, the rule of docs/formats.md §12.2 it breaks, and
/// whether the error names it.
type Break = (&'static str, fn(&mut Parts), fn(&HermiteError) -> bool);

const BREAKS: &[Break] = &[
    (
        "1: the levels' masks short",
        |p| p.masks.truncate(p.masks.len() - 1),
        |e| matches!(e, HermiteError::Levels(LevelsError::MaskCount)),
    ),
    (
        "2: no sign grid on a level",
        |p| {
            p.beside = true;
            drop(p.signs[1].1.extra.remove(&key("set")));
        },
        |e| matches!(e, HermiteError::Missing("sign")),
    ),
    (
        "2: two sign grids on a level",
        |p| p.signs.push(p.signs[1].clone()),
        |e| matches!(e, HermiteError::Twice("sign")),
    ),
    (
        "2: a sign grid not among the levels' grids",
        |p| {
            p.beside = true;
            drop(p.grid(1).remove(&level_key("set")));
        },
        |e| matches!(e, HermiteError::Levels(LevelsError::BadKey(k)) if *k == level_key("set")),
    ),
    (
        "2: a sign grid of another type",
        |p| p.as_f32 = true,
        |e| matches!(e, HermiteError::Format(_) | HermiteError::Cache(_)),
    ),
    (
        "2: no crossings on a level",
        |p| drop(p.crossings.remove(2)),
        |e| matches!(e, HermiteError::Missing("crossings")),
    ),
    (
        "2: two entries of crossings on a level",
        |p| p.crossings.push(p.crossings[2].clone()),
        |e| matches!(e, HermiteError::Twice("crossings")),
    ),
    (
        "2: crossings of a level past the count",
        |p| drop(p.bytes(2).insert(key("level"), "3".into())),
        |e| matches!(e, HermiteError::Levels(LevelsError::UnknownLevel(3))),
    ),
    (
        "2: crossings of no level",
        |p| drop(p.bytes(2).remove(&key("level"))),
        |e| matches!(e, HermiteError::Levels(LevelsError::BadKey(k)) if *k == key("level")),
    ),
    (
        "2: a level with a leading zero",
        |p| drop(p.bytes(2).insert(key("level"), "02".into())),
        |e| matches!(e, HermiteError::Levels(LevelsError::BadKey(k)) if *k == key("level")),
    ),
    (
        "2: a sign grid's version",
        |p| drop(p.grid(2).insert(key("version"), "2".into())),
        |e| matches!(e, HermiteError::UnsupportedVersion(v) if v == "2"),
    ),
    (
        "2: crossings of no version",
        |p| drop(p.bytes(0).remove(&key("version"))),
        |e| matches!(e, HermiteError::UnsupportedVersion(v) if v.is_empty()),
    ),
    (
        "2: a sign grid's field",
        |p| drop(p.grid(2).insert(key("field"), "crossings".into())),
        |e| matches!(e, HermiteError::UnknownField(f) if f == "crossings"),
    ),
    (
        "2: crossings of no field",
        |p| drop(p.bytes(1).remove(&key("field"))),
        |e| matches!(e, HermiteError::UnknownField(f) if f.is_empty()),
    ),
    (
        "2: a key too many on a sign grid",
        |p| drop(p.grid(1).insert(key("level"), "1".into())),
        |e| matches!(e, HermiteError::ReservedKey(k) if *k == key("level")),
    ),
    (
        "2: a key too many on the crossings",
        |p| drop(p.bytes(1).insert(key("levels"), "1".into())),
        |e| matches!(e, HermiteError::ReservedKey(k) if *k == key("levels")),
    ),
    (
        "2: a group on a finer level",
        |p| drop(p.grid(1).insert(key("group.1"), "skin".into())),
        |e| matches!(e, HermiteError::BadGroupKey(k) if *k == key("group.1")),
    ),
    (
        "3: a gap in the groups",
        |p| drop(p.grid(0).insert(key("group.3"), "core".into())),
        |e| matches!(e, HermiteError::BadGroupName(2)),
    ),
    (
        "3: a group's name twice",
        |p| drop(p.grid(0).insert(key("group.2"), "skin".into())),
        |e| {
            matches!(e, HermiteError::OnLevel { level: 0, source }
                if matches!(**source, HermiteError::BadGroupName(2)))
        },
    ),
    (
        "4: crossings cut short",
        |p| p.cut = 20,
        |e| matches!(e, HermiteError::OtherTopology("crossings")),
    ),
    ("4: a background of 1", |p| p.background = 1, |e| broke(e, 1, Rule::Sign)),
    (
        "4: a sign of 2",
        |p| p.stage.levels[2].values_mut().next().unwrap().signs[0] = 2,
        |e| broke(e, 2, Rule::Sign),
    ),
    (
        "4: a crossing gone on level 0",
        |p| assert!(p.stage.levels[0].get_mut(&[0; 3]).unwrap().crossings.pop_first().is_some()),
        |e| broke(e, 0, Rule::NoCrossing),
    ),
    (
        "5: a leaf refined past the region",
        |p| {
            let blocks = p.stage.blocks(1);
            let past = p.stage.levels[1].iter_mut().find(|(o, _)| !blocks.contains(o));
            past.unwrap().1.mask = 0b1000_0000;
            p.masks = Parts::masks(&p.stage);
        },
        |e| broke(e, 1, Rule::Refined),
    ),
    (
        "6: a crossing gone",
        |p| {
            let l = p.stage.levels[1].get_mut(&[0; 3]).unwrap();
            assert!(l.crossings.pop_first().is_some());
        },
        |e| broke(e, 1, Rule::NoCrossing),
    ),
    (
        "6: a crossing where signs agree",
        |p| {
            let l = p.stage.levels[2].values_mut().next().unwrap();
            assert_eq!(l.signs[..2], [0, 0]);
            l.crossings.insert((0, 0), crossing(0, 0));
        },
        |e| broke(e, 2, Rule::NoCrossing),
    ),
    ("6: a fraction past 1", |p| p.first(1).fraction = 1.5, |e| broke(e, 1, Rule::Fraction)),
    (
        "6: a normal not of length 1",
        |p| p.first(1).normal = [0.0; 3],
        |e| broke(e, 1, Rule::NormalLength),
    ),
    (
        "6: a normal turned inward",
        |p| {
            let c = p.first(1);
            c.normal = c.normal.map(|x| -x);
        },
        |e| broke(e, 1, Rule::NormalInward),
    ),
    ("6: a group not named", |p| p.first(2).group = 2, |e| broke(e, 2, Rule::UnnamedGroup)),
    (
        "6: a value on an edge not judged",
        |p| p.unjudged().fraction = -0.5,
        |e| broke(e, 1, Rule::Fraction),
    ),
    (
        "7: a leaf left out",
        |p| {
            let (o, _) = p.stage.levels[2].iter().find(|(_, l)| !l.crossings.is_empty()).unwrap();
            let o = *o;
            p.stage.levels[2].remove(&o);
        },
        |e| broke(e, 2, Rule::Owner) || broke(e, 2, Rule::NoCrossing),
    ),
    (
        "7: every leaf of a level left out",
        |p| p.stage.levels[2].clear(),
        |e| broke(e, 2, Rule::Owner),
    ),
    (
        "8: a point of two signs",
        |p| {
            p.stage.levels[1].get_mut(&[0; 3]).unwrap().signs[0] = 1;
            p.stage.cross_again(1);
        },
        |e| broke(e, 1, Rule::Shared),
    ),
];

impl Parts {
    /// The masks of each level but the finest, in leaf order.
    fn masks(stage: &Stage) -> Vec<u8> {
        let of = |l: usize| {
            let t = stage.topology(l);
            let mask = |n| stage.levels[l][&t.leaf_origin(n).unwrap()].mask;
            t.leaf_numbers().map(mask).collect::<Vec<u8>>()
        };
        [of(0), of(1)].concat()
    }

    /// Level 1's crossing on an edge in no block, its upper end in no leaf: put there, where
    /// the ball has none, on a leaf's last point along x.
    fn unjudged(&mut self) -> &mut Crossing {
        let blocks = self.stage.blocks(1);
        let levels = &mut self.stage.levels[1];
        let last = *levels.keys().max().unwrap();
        assert!(!blocks.contains(&last) && point(last, 7)[0] == last[0] + 7);
        let leaf = levels.get_mut(&last).unwrap();
        let sign = leaf.signs[7];
        leaf.crossings.entry((0, 7)).or_insert(crossing(0, sign))
    }
}

/// The document's reader's verdict on the set of each file.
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
    out.lines().filter(|l| l.starts_with("hermite_levels ")).map(str::to_owned).collect()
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
    let whole = written(&Parts::golden().entries());
    assert_eq!(whole, written(&set().entries("golden", &meta()).unwrap()), "the parts' bytes");
    put(&whole);
    // A sound crossing on an edge not judged is taken: only its value is held to a rule.
    let mut parts = Parts::golden();
    parts.unjudged();
    let sound = written(&parts.entries());
    let found = from_bytes(&sound).unwrap();
    assert!(HermiteLevelsView::find(&found, "golden").is_ok());
    put(&sound);
    for (what, break_it, names_it) in BREAKS {
        let mut parts = Parts::golden();
        break_it(&mut parts);
        let bytes = written(&parts.entries());
        let file = from_bytes(&bytes).unwrap();
        let e = HermiteLevelsView::find(&file, "golden").map(|_| what).unwrap_err();
        assert!(names_it(&e), "{what}: {e:?}");
        put(&bytes);
    }
    let said = document_says(&paths);
    assert_eq!(said.len(), BREAKS.len() + 2);
    for line in &said[..2] {
        assert_eq!(line, "hermite_levels 676f6c64656e ok - 736b696e");
    }
    for ((what, ..), line) in BREAKS.iter().zip(&said[2..]) {
        assert!(line.starts_with("hermite_levels 676f6c64656e refused"), "{what}: {line}");
    }
}
