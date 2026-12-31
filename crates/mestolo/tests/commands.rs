//! Format tier (TESTING.md §1) for mestolo (ADR-0050): each command's output from brodo's
//! committed files held byte for byte to a committed golden file, and the program run for
//! its command line, its exit status and its refusal to replace a file.

#[path = "../../brodo/tests/support/scratch.rs"]
mod scratch;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command as Process;

use brodo::Limits;
use brodo::archive::Encoding;
use brodo::cache::{CacheEntry, CacheFile};
use brodo::error::CacheError;
use brodo::field::{Field, ValueType};
use brodo::kind::FileKind;
use brodo::meta::{GridMeta, SDF_KEY, SDF_VERSION};
use brodo::slice::Axis;
use brodo::topology::Topology;
use brodo::tree::TileLevel;
use mestolo::args::{Command, Convert, DEFAULT_LIMIT, Format, Info, Input, Output, parse};
use mestolo::error::MestoloError;
use mestolo::info::extremes;

const INFO_CACHE: &str = include_str!("data/info_cache.txt");
const INFO_VDB: &str = include_str!("data/info_vdb.txt");
const CONTROL: &str = include_str!("data/info_control.txt");
const SLICE: &[u8] = include_bytes!("data/slice_sdf_z12.png");
const VDB: &[u8] = include_bytes!("data/convert_density.vdb");
const VTU: &[u8] = include_bytes!("data/convert_density.vtu");

/// One of brodo's committed test files.
fn brodo_file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../brodo/tests/data").join(name)
}

/// A path for an output, none there.
fn fresh(name: &str) -> PathBuf {
    let path = scratch::dir().join(name);
    std::fs::remove_file(&path).unwrap_or(());
    path
}

fn args(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

fn info(name: &str) -> String {
    info_at(&brodo_file(name))
}

/// `info`'s text of the file at `path`.
fn info_at(path: &Path) -> String {
    let mut out = Vec::new();
    let command = Command::Info(Info::new(Input::new(path.to_path_buf())));
    mestolo::run(&command, &mut out, &mut std::io::sink()).unwrap();
    String::from_utf8(out).unwrap()
}

/// Runs `words` and gives the file written at `out`.
fn written(words: &[&str], out: &Path) -> Vec<u8> {
    let mut all = args(words);
    all.extend([OsString::from("-o"), out.as_os_str().to_owned()]);
    mestolo::run(&parse(all).unwrap(), &mut Vec::new(), &mut std::io::sink()).unwrap();
    std::fs::read(out).unwrap()
}

#[test]
fn info_writes_what_a_cache_file_an_archive_and_a_vdb_hold() {
    // The cache file holds an entry of bytes beside the grids, listed by its name and length.
    let cache = INFO_CACHE.replacen("grids: 2\n", "grids: 2\nbytes: \"readme\", 11 bytes\n", 1);
    assert_eq!(info("cache_v2.bin"), cache);
    // An archive's grids each name their encoding.
    let archive = INFO_CACHE
        .replacen("kind: cache file", "kind: archive", 1)
        .replace("  type: f32\n", "  type: f32\n  encoding: exact\n")
        .replace("  type: [f32; 3]\n", "  type: [f32; 3]\n  encoding: exact\n");
    assert_eq!(archive.matches("  encoding: exact\n").count(), 2);
    assert_eq!(info("archive_v2_grids.bin"), archive);
    assert_eq!(info("vdb_by14_v225.bin"), INFO_VDB);
}

/// A set of Hermite data is written by its name, its crossings and its groups; a set
/// refused, its entry of crossings missing, by its name and why.
#[test]
fn info_writes_each_set_of_hermite_data() {
    let text = info("hermite_v3.bin");
    assert!(
        text.contains("\nhermite: \"golden\", 96 crossings, groups \"\" \"a\" \"b\"\n"),
        "{text}"
    );
    let file = brodo::cache::read(&brodo_file("hermite_v3.bin"), &Limits::new(u64::MAX)).unwrap();
    let signs: Vec<CacheEntry> = file.grids().into_iter().map(CacheEntry::copy).collect();
    let path = fresh("signs_alone.cache");
    brodo::cache::write(&path, &signs, &brodo::cache::WriteOptions::new()).unwrap();
    let mut out = Vec::new();
    mestolo::run(&Command::Info(Info::new(Input::new(path))), &mut out, &mut std::io::sink())
        .unwrap();
    let text = String::from_utf8(out).unwrap();
    let line = text.lines().find(|l| l.starts_with("hermite: ")).unwrap_or_default();
    assert!(line.starts_with("hermite: \"golden\", refused: "), "{text}");
    assert!(!info("cache_v2.bin").contains("hermite: "));
}

#[test]
fn slice_draws_a_level_sets_plane_as_png() {
    let vdb = brodo_file("vdb_by14_v225.bin");
    let out = fresh("slice.png");
    let words = ["slice", vdb.to_str().unwrap(), "--grid", "sdf", "--axis", "z", "--at", "12"];
    assert_eq!(written(&words, &out), SLICE);
}

#[test]
fn convert_writes_a_grid_as_vdb_and_as_vtu() {
    let cache = brodo_file("cache_v2.bin");
    let path = cache.to_str().unwrap();
    assert_eq!(written(&["convert", path, "--grid", "density"], &fresh("c.vdb")), VDB);
    assert_eq!(written(&["convert", path, "--grid", "density"], &fresh("c.vtu")), VTU);
}

#[test]
fn what_a_format_does_not_hold_is_refused_by_name() {
    let cache = brodo_file("cache_v2.bin");
    let run = |words: &[&str], out: &str| {
        let mut all = args(words);
        all.extend([OsString::from("-o"), fresh(out).into_os_string()]);
        mestolo::run(&parse(all).unwrap(), &mut Vec::new(), &mut std::io::sink())
    };
    let p = cache.to_str().unwrap();
    let hermite = brodo_file("hermite_v3.bin");
    assert!(matches!(
        run(&["convert", hermite.to_str().unwrap()], "all.vdb"),
        Err(MestoloError::NotWritten(grids)) if grids == [("cube".to_owned(), ValueType::U8)]
    ));
    assert!(matches!(run(&["convert", p], "all.vtu"), Err(MestoloError::WhichGrid(2))));
    assert!(matches!(
        run(&["convert", p, "--grid", "density"], "c.png"),
        Err(MestoloError::OutputKind(_))
    ));
    assert!(matches!(
        run(&["slice", p, "--grid", "velocity", "--axis", "x", "--at", "0"], "v.png"),
        Err(MestoloError::NotScalar(ValueType::F32x3))
    ));
    assert!(matches!(
        run(&["slice", p, "--grid", "none", "--axis", "x", "--at", "0"], "n.png"),
        Err(MestoloError::NoGrid(n)) if n == "none"
    ));
}

/// A vector grid converted to `.vdb` reads back as it was (ADR-0046).
#[test]
fn convert_writes_a_vector_grid_as_vdb() {
    let cache = brodo_file("cache_v2.bin");
    let out = fresh("velocity.vdb");
    written(&["convert", cache.to_str().unwrap(), "--grid", "velocity"], &out);
    let file = brodo::cache::read(&cache, &Limits::new(DEFAULT_LIMIT)).unwrap();
    let (t, f) = file.grids_named("velocity").remove(0).thaw(&Limits::new(DEFAULT_LIMIT)).unwrap();
    let brodo::field::AnyField::F32x3(f) = f else { panic!("not [f32; 3]") };
    let vdb =
        brodo::vdb::read(&out, &brodo::vdb::Options::new("m", Limits::new(DEFAULT_LIMIT))).unwrap();
    let brodo::field::AnyField::F32x3(g) = &vdb.grids[0].field else { panic!("not [f32; 3]") };
    let u = &vdb.grids[0].topology;
    assert_eq!(u.leaf_count(), t.leaf_count());
    assert_eq!(g.background().map(f32::to_bits), f.background().map(f32::to_bits));
    for n in t.leaf_numbers() {
        let m = u.leaf_numbers().find(|m| u.leaf_origin(*m).unwrap() == t.leaf_origin(n).unwrap());
        assert_eq!(g.leaf(u, m.unwrap()).unwrap(), f.leaf(&t, n).unwrap());
    }
}

/// A cache file of `cache_v2.bin`'s grids and a grid of `u8`.
fn with_labels() -> PathBuf {
    let file =
        brodo::cache::read(&brodo_file("cache_v2.bin"), &Limits::new(DEFAULT_LIMIT)).unwrap();
    let mut entries: Vec<CacheEntry> = file.grids().into_iter().map(CacheEntry::copy).collect();
    let (t, _) = file.grids_named("density").remove(0).thaw(&Limits::new(DEFAULT_LIMIT)).unwrap();
    let labels = GridMeta::new("labels", [1.0; 3], "m").unwrap();
    entries.push(CacheEntry::new(&labels, &t, &Field::new(&t, 1_u8)).unwrap());
    let path = fresh("labels.cache");
    brodo::cache::write(&path, &entries, &brodo::cache::WriteOptions::new()).unwrap();
    path
}

/// `--skip-unsupported` writes as `.vdb` the grids it holds, as `--grid` writes the one, and
/// names each it leaves out; a conversion leaving none is refused as without it, and one to
/// `.vtu`, which holds one grid, refused.
#[test]
fn convert_skips_and_names_the_grids_vdb_does_not_hold_when_asked() {
    let cache = with_labels();
    let p = cache.to_str().unwrap();
    let run = |words: &[&str], out: &Path| {
        let mut all = args(words);
        all.extend([OsString::from("-o"), out.as_os_str().to_owned()]);
        let mut said = Vec::new();
        mestolo::run(&parse(all).unwrap(), &mut said, &mut std::io::sink())
            .map(|()| String::from_utf8(said).unwrap())
    };
    let out = fresh("skipped.vdb");
    let said = run(&["convert", p, "--skip-unsupported"], &out).map_err(|e| e.to_string());
    assert_eq!(said.as_deref(), Ok("skipped \"labels\": .vdb does not hold u8\n"));
    let whole = brodo_file("cache_v2.bin");
    let all = written(&["convert", whole.to_str().unwrap()], &fresh("whole.vdb"));
    assert_eq!(std::fs::read(&out).unwrap(), all);
    let only = run(&["convert", p, "--grid", "labels", "--skip-unsupported"], &fresh("l.vdb"));
    assert!(matches!(
        only,
        Err(MestoloError::NotWritten(grids)) if grids == [("labels".to_owned(), ValueType::U8)]
    ));
    let twice =
        parse(args(&["convert", p, "-o", "x.vdb", "--skip-unsupported", "--skip-unsupported"]));
    assert!(matches!(twice, Err(MestoloError::Repeated(o)) if o == "--skip-unsupported"));
    let info = parse(args(&["info", p, "--skip-unsupported"]));
    assert!(matches!(info, Err(MestoloError::UnknownOption(o)) if o == "--skip-unsupported"));
    // Another format, by `--as` or by the name, is refused as its command line, and by
    // `run` before the input is read or the output looked at (ADR-0050's amendments of
    // 2026-12-15 and 2026-12-16).
    let absent = fresh("absent.cache");
    let absent = absent.to_str().unwrap();
    for (format, out) in [("vtu", "o.vdb"), ("", "o.vtu")] {
        let mut words = vec!["convert", absent, "--skip-unsupported", "-o", out];
        if !format.is_empty() {
            words.extend(["--as", format]);
        }
        let e = parse(args(&words)).unwrap_err();
        assert!(matches!(e, MestoloError::SkipNotVdb) && e.is_usage(), "{format} {out}: {e:?}");
    }
    let Ok(Command::Convert(mut c)) = parse(args(&["convert", absent, "-o", p])) else {
        panic!("a conversion")
    };
    // The output is a file already there: `run` refuses the options before it.
    (c.skip_unsupported, c.format) = (true, Some(mestolo::args::Format::Vtu));
    let e = mestolo::run(&Command::Convert(c), &mut Vec::new(), &mut std::io::sink());
    assert!(matches!(e, Err(MestoloError::SkipNotVdb)), "{e:?}");
}

#[test]
fn a_file_of_no_kind_read_and_a_bare_grid_are_refused() {
    let run = |name: &str| {
        mestolo::run(
            &Command::Info(Info::new(Input::new(brodo_file(name)))),
            &mut Vec::new(),
            &mut std::io::sink(),
        )
    };
    assert!(matches!(run("frozen_v2_f32.bin"), Err(MestoloError::BareGrid(_))));
    assert!(matches!(run("slice_sphere.png"), Err(MestoloError::UnknownKind(_))));
}

#[test]
fn the_limit_bounds_each_kind_of_file() {
    for name in ["cache_v2.bin", "archive_v2_grids.bin", "vdb_by14_v225.bin"] {
        let words = ["info", "--limit", "1024"];
        let mut all = args(&words);
        all.push(brodo_file(name).into_os_string());
        let refused = mestolo::run(&parse(all).unwrap(), &mut Vec::new(), &mut std::io::sink());
        assert!(matches!(refused, Err(MestoloError::Cache(_) | MestoloError::Vdb(_))), "{name}");
    }
}

/// `help <command>`, `-h` or `--help` and a command's `-h` or `--help` before `--` write its
/// usage; of no command or help itself, the whole usage; `--version` and `-V` the version.
#[test]
fn help_writes_a_commands_usage_and_version_the_version() {
    let text = |words: &[&str]| {
        let mut out = Vec::new();
        mestolo::run(&parse(args(words)).unwrap(), &mut out, &mut std::io::sink()).unwrap();
        String::from_utf8(out).unwrap()
    };
    // Which options each usage names is tested against the options' table, in
    // `src/tests.rs`.
    for name in ["info", "slice", "convert"] {
        let usage = text(&["help", name]);
        assert!(usage.starts_with(&format!("usage: mestolo {name} <file>")), "{usage}");
        for words in [&[name, "f", "-h"][..], &[name, "--help", "f", "--limit", "x"]] {
            let on = Ok(Command::HelpOn(name.to_owned()));
            assert_eq!(parse(args(words)).map_err(|e| e.to_string()), on);
            assert_eq!(text(words), usage);
        }
    }
    for words in [&["help"][..], &["help", "help"], &["-h"], &["help", "-h"], &["--help", "--help"]]
    {
        assert_eq!(text(words), mestolo::USAGE);
    }
    assert_eq!(text(&["--help", "info"]), text(&["help", "info"]));
    let input = parse(args(&["info", "--", "--help"]));
    assert!(matches!(input, Ok(Command::Info(i)) if i.input.path == Path::new("--help")));
    let version = format!("mestolo {}\n", env!("CARGO_PKG_VERSION"));
    assert_eq!((text(&["--version"]), text(&["-V"])), (version.clone(), version));
}

/// `help` refuses an argument naming no command, as a command's place does, and a second;
/// `--version` and `-V` any argument.
#[test]
fn help_refuses_what_it_does_not_take() {
    let refused = |words: &[&str]| parse(args(words)).unwrap_err();
    for words in [&["help", "look"][..], &["-h", "look"], &["help", "--limit"]] {
        let unknown = refused(words);
        assert!(
            matches!(&unknown, MestoloError::UnknownCommand(c) if c == words[1]),
            "{unknown:?}"
        );
    }
    assert!(matches!(refused(&["help", "info", "g"]), MestoloError::Extra(e) if e == "g"));
    assert!(matches!(refused(&["--help", "look", "g"]), MestoloError::Extra(e) if e == "g"));
    // `--version` takes nothing after it either (ADR-0050's amendment of 2026-12-15).
    for words in [&["--version", "extra"][..], &["-V", "--bogus", "x"], &["-V", "-V"]] {
        let extra = refused(words);
        assert!(matches!(&extra, MestoloError::Extra(e) if e == words[1]), "{extra:?}");
    }
}

#[test]
fn the_command_line_is_parsed_and_what_it_does_not_take_named() {
    let slice = parse(args(&["slice", "f", "--axis", "y", "--at", "-3", "-o", "s.png", "--force"]));
    let Ok(Command::Slice(slice)) = slice else { panic!("{slice:?}") };
    assert_eq!((slice.grid, slice.axis, slice.at), (None, Axis::Y, -3));
    let (input, output) = (slice.input, slice.output);
    assert_eq!((input.path, input.limit), (PathBuf::from("f"), DEFAULT_LIMIT));
    assert_eq!((output.path, output.force), (PathBuf::from("s.png"), true));
    assert_eq!(parse(args(&["help"])).unwrap(), Command::Help);
    let refused = |words: &[&str]| parse(args(words)).unwrap_err();
    assert!(matches!(parse(args(&[])), Err(MestoloError::NoCommand)));
    for (word, format) in [
        ("vdb", Format::Vdb),
        ("vtu", Format::Vtu),
        ("cache", Format::Cache),
        ("archive", Format::Archive),
    ] {
        let convert = parse(args(&["convert", "f", "-o", "o", "--as", word]));
        assert!(
            matches!(&convert, Ok(Command::Convert(c)) if c.format == Some(format)),
            "{word}: {convert:?}"
        );
    }
    assert!(matches!(
        refused(&["convert", "f", "-o", "o", "--as", "png"]),
        MestoloError::BadValue { option: "--as", .. }
    ));
    assert!(
        matches!(refused(&["info", "f", "--as", "cache"]), MestoloError::UnknownOption(o) if o == "--as")
    );
    assert!(matches!(refused(&["look"]), MestoloError::UnknownCommand(c) if c == "look"));
    assert!(
        matches!(refused(&["info", "f", "-o", "x"]), MestoloError::UnknownOption(o) if o == "-o")
    );
    assert!(matches!(refused(&["info", "f", "g"]), MestoloError::Extra(e) if e == "g"));
    assert!(matches!(refused(&["info", "--limit"]), MestoloError::Missing("--limit")));
    assert!(matches!(
        refused(&["info", "f", "--limit", "1", "--limit", "2"]),
        MestoloError::Repeated(_)
    ));
    let twice = refused(&["convert", "f", "-o", "o", "--force", "--force"]);
    assert!(matches!(twice, MestoloError::Repeated(r) if r == "--force"));
    assert!(matches!(
        refused(&["slice", "f", "--axis", "w", "--at", "0", "-o", "o"]),
        MestoloError::BadValue { option: "--axis", .. }
    ));
    assert!(matches!(refused(&["convert", "f"]), MestoloError::Missing("-o")));
    let after = parse(args(&["info", "--", "-f"])).unwrap();
    assert_eq!(after, Command::Info(Info::new(Input::new(PathBuf::from("-f")))));
}

/// The program refuses a file at its output's path, writes it by `--force`, and exits 2
/// for a command line refused and 1 for a command failing, the error on standard error.
#[test]
fn the_program_refuses_to_replace_a_file_but_by_force() {
    let exe = env!("CARGO_BIN_EXE_mestolo");
    let cache = brodo_file("cache_v2.bin");
    let out = fresh("forced.vdb");
    std::fs::write(&out, b"kept").unwrap();
    let run = |extra: &[&str]| {
        Process::new(exe)
            .args(["convert", cache.to_str().unwrap(), "--grid", "density", "-o"])
            .arg(&out)
            .args(extra)
            .output()
            .unwrap()
    };
    let refused = run(&[]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("give --force"));
    assert_eq!(std::fs::read(&out).unwrap(), b"kept");
    assert_eq!(run(&["--force"]).status.code(), Some(0));
    assert_eq!(std::fs::read(&out).unwrap(), VDB);
    let usage = Process::new(exe).arg("look").output().unwrap();
    assert_eq!(usage.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&usage.stderr).contains("usage: mestolo"));
    let unknown = Process::new(exe).args(["help", "look"]).output().unwrap();
    assert_eq!((unknown.status.code(), unknown.stdout.as_slice()), (Some(2), &b""[..]));
    let help = Process::new(exe).arg("help").output().unwrap();
    assert_eq!((help.status.code(), help.stdout.as_slice()), (Some(0), mestolo::USAGE.as_bytes()));
    let none = Process::new(exe).output().unwrap();
    assert_eq!((none.status.code(), none.stdout.as_slice()), (Some(2), &b""[..]));
    let said = String::from_utf8_lossy(&none.stderr);
    assert!(said.starts_with("mestolo: no command is given") && said.contains(mestolo::USAGE));
}

#[test]
fn an_output_is_refused_before_its_input_is_read() {
    let out = fresh("there.png");
    std::fs::write(&out, b"kept").unwrap();
    let output = Output::new(out.clone(), false);
    let command =
        Command::Convert(Convert::new(Input::new(PathBuf::from("/no/such/file")), output));
    assert!(matches!(
        mestolo::run(&command, &mut Vec::new(), &mut std::io::sink()),
        Err(MestoloError::Exists(_))
    ));
}

/// A cache file of one grid, written to a fresh path.
fn cache_file(name: &str, meta: &GridMeta, t: &Topology, f: &Field<f32>) -> PathBuf {
    let path = fresh(name);
    brodo::cache::write(
        &path,
        &[CacheEntry::new(meta, t, f).unwrap()],
        &brodo::cache::WriteOptions::new(),
    )
    .unwrap();
    path
}

/// A file's strings, its control characters among them, are written escaped, so that none
/// moves the terminal or makes a line of its own.
#[test]
fn info_escapes_every_string_a_file_holds() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let f = Field::new(&t, 0.5_f32);
    let mut m = GridMeta::new("g\u{1b}[2J", [1.0; 3], "m\nkind: fake").unwrap();
    m.extra.insert("key\u{7}".to_owned(), "line\r\n  least: 0\u{202e}".to_owned());
    let path = cache_file("control.cache", &m, &t, &f);
    let mut out = Vec::new();
    mestolo::run(&Command::Info(Info::new(Input::new(path))), &mut out, &mut std::io::sink())
        .unwrap();
    let text = String::from_utf8(out).unwrap();
    assert_eq!(text, CONTROL);
    assert!(!text.chars().any(|c| c.is_control() && c != '\n'));
}

/// A grid of 4095 tiles of a lower node's size, each counted at 256 bytes to thaw, and one
/// of 64 leaves of `f32`, each its 2048 bytes of values and 1024 more: each read under a
/// limit of its count, and refused under one byte less.
#[test]
fn thawing_is_counted_against_the_limit() {
    let empty = Topology::new();
    let (mut tiles, mut leaves) = (empty.edit(), empty.edit());
    for p in 1..4096 {
        tiles.add_tile(TileLevel::Lower, [p % 16 * 8, p / 16 % 16 * 8, p / 256 * 8]).unwrap();
    }
    for p in 0..64 {
        leaves.activate([p % 4 * 8, p / 4 % 4 * 8, p / 16 * 8]).unwrap();
    }
    let meta = GridMeta::new("g", [1.0; 3], "m").unwrap();
    for (name, edit, need) in [("tiles", tiles, 4095 * 256), ("leaves", leaves, 64 * 3072)] {
        let t = edit.commit().unwrap().0;
        let path = cache_file(&format!("{name}.cache"), &meta, &t, &Field::new(&t, 1.0));
        assert!(std::fs::metadata(&path).unwrap().len() < need, "{name}");
        let run = |limit| {
            let mut input = Input::new(path.clone());
            input.limit = limit;
            mestolo::run(&Command::Info(Info::new(input)), &mut Vec::new(), &mut std::io::sink())
        };
        assert!(run(need).is_ok(), "{name}");
        assert!(
            matches!(
                run(need - 1),
                Err(MestoloError::TooMuchToThaw { counted, limit }) if counted == need && limit == need - 1
            ),
            "{name}"
        );
    }
}

/// Of equal values, 0 and −0 here, the least and the greatest are the first in leaf order.
#[test]
fn of_equal_extremes_the_first_is_written() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let n = t.leaf_numbers().next().unwrap();
    let mut f = Field::new(&t, 0.5_f32);
    let mut set = |values: [f32; 2], rest: f32| {
        let leaf = f.leaf_mut(&t, n).unwrap();
        leaf.fill(rest);
        leaf[..2].copy_from_slice(&values);
        extremes(&t, &f).unwrap()
    };
    let (least, _) = set([0.0, -0.0], 1.0);
    assert_eq!(least[0].map(f32::to_bits), Some(0.0_f32.to_bits()));
    let (least, _) = set([-0.0, 0.0], 1.0);
    assert_eq!(least[0].map(f32::to_bits), Some((-0.0_f32).to_bits()));
    let (_, most) = set([-0.0, 0.0], -1.0);
    assert_eq!(most[0].map(f32::to_bits), Some((-0.0_f32).to_bits()));
    let (_, most) = set([0.0, -0.0], -1.0);
    assert_eq!(most[0].map(f32::to_bits), Some(0.0_f32.to_bits()));
}

#[test]
fn a_grid_is_found_by_its_name() {
    let loaded = mestolo::load::load(&Input::new(brodo_file("cache_v2.bin"))).unwrap();
    for name in ["density", "velocity"] {
        assert_eq!(loaded.grid(Some(name)).unwrap().meta.name, name);
    }
}

/// The sdf grid of OpenVDB's file spans x from 8 to 23 and z from 0 to 23: a plane at
/// either end is drawn, and one a voxel beyond either is refused, naming the span.
#[test]
fn a_slice_beyond_the_grid_is_refused_and_one_at_its_edge_drawn() {
    let vdb = brodo_file("vdb_by14_v225.bin");
    let run = |axis: &str, at: i32| {
        let out = fresh("edge.png");
        let at = at.to_string();
        let words = ["slice", vdb.to_str().unwrap(), "--grid", "sdf", "--axis", axis, "--at", &at];
        let mut all = args(&words);
        all.extend([OsString::from("-o"), out.into_os_string()]);
        mestolo::run(&parse(all).unwrap(), &mut Vec::new(), &mut std::io::sink())
    };
    for (axis, a, min, max) in [("z", Axis::Z, 0, 23), ("x", Axis::X, 8, 23)] {
        assert!(run(axis, min).is_ok() && run(axis, max).is_ok(), "{axis}");
        for at in [min - 1, max + 1] {
            let refused = run(axis, at);
            assert!(
                matches!(&refused, Err(MestoloError::OutsideGrid { grid, axis: got, at: a2, min: m0, max: m1 })
                    if grid == "sdf" && *got == a && *a2 == at && *m0 == min && *m1 == max),
                "{axis} {at}: {refused:?}"
            );
            let said = refused.unwrap_err().to_string();
            assert!(said.contains(&format!(" along {axis}, ")), "{said}");
        }
    }
}

/// A cache file of three grids, two of types `.vdb` does not hold, `u8` and `u32`.
#[test]
fn every_grid_vdb_does_not_hold_is_named() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let t = e.commit().unwrap().0;
    let meta = |name: &str| GridMeta::new(name, [1.0; 3], "m").unwrap();
    let path = fresh("three.cache");
    let entries = [
        CacheEntry::new(&meta("labels"), &t, &Field::new(&t, 1_u8)).unwrap(),
        CacheEntry::new(&meta("density"), &t, &Field::new(&t, 0.5_f32)).unwrap(),
        CacheEntry::new(&meta("flow"), &t, &Field::new(&t, 0_u32)).unwrap(),
    ];
    brodo::cache::write(&path, &entries, &brodo::cache::WriteOptions::new()).unwrap();
    let mut all = args(&["convert", path.to_str().unwrap(), "-o"]);
    all.push(fresh("three.vdb").into_os_string());
    let refused = mestolo::run(&parse(all).unwrap(), &mut Vec::new(), &mut std::io::sink());
    let want = vec![("labels".to_owned(), ValueType::U8), ("flow".to_owned(), ValueType::U32)];
    assert!(
        matches!(&refused, Err(MestoloError::NotWritten(grids)) if *grids == want),
        "{refused:?}"
    );
    let said = refused.unwrap_err().to_string();
    assert!(said.contains("\"labels\"") && said.contains("\"flow\""), "{said}");
}

/// Each entry of a file as bytes: a grid's metadata, bounds, type and frozen buffer, or an
/// entry of bytes' name, pairs and bytes, the grids first.
fn entries_of(file: &CacheFile) -> Vec<Vec<u8>> {
    let copies: Vec<CacheEntry> = file
        .grids()
        .into_iter()
        .map(CacheEntry::copy)
        .chain(file.bytes_entries().into_iter().map(CacheEntry::copy_bytes))
        .collect();
    copies
        .iter()
        .map(|c| {
            brodo::cache::to_bytes(std::slice::from_ref(c), &brodo::cache::WriteOptions::new())
                .unwrap()
        })
        .collect()
}

/// Runs `convert` on `input` with `--as` and the extra words, giving the file written.
fn converted(input: &Path, extra: &[&str], out: &str) -> PathBuf {
    let out = fresh(out);
    let mut all = args(&["convert", input.to_str().unwrap()]);
    all.extend(args(extra));
    all.extend([OsString::from("-o"), out.clone().into_os_string()]);
    mestolo::run(&parse(all).unwrap(), &mut Vec::new(), &mut std::io::sink()).unwrap();
    out
}

#[test]
fn convert_writes_a_cache_file_and_an_archive_holding_the_entries_as_they_were() {
    let cache = brodo_file("cache_v2.bin");
    let archive = brodo_file("archive_v2_grids.bin");
    let original = entries_of(&brodo::cache::read(&cache, &Limits::new(u64::MAX)).unwrap());
    assert_eq!(original.len(), 3, "two grids and an entry of bytes");
    let in_archive = entries_of(&brodo::archive::read(&archive, &Limits::new(u64::MAX)).unwrap());
    assert_eq!(in_archive.len(), 2, "two grids");
    for (input, held) in [(&cache, &original), (&archive, &in_archive)] {
        let as_cache = converted(input, &["--as", "cache"], "as.cache");
        let as_archive = converted(input, &["--as", "archive"], "as.archive");
        let head = std::fs::read(&as_archive).unwrap();
        assert_eq!(FileKind::of(&head), Some(FileKind::Archive), "{input:?}");
        let from_archive = brodo::archive::read(&as_archive, &Limits::new(u64::MAX)).unwrap();
        assert_eq!(
            &entries_of(&brodo::cache::read(&as_cache, &Limits::new(u64::MAX)).unwrap()),
            held
        );
        assert_eq!(&entries_of(&from_archive), held);
    }
    // One grid by name; and --as names the format whatever the output's name.
    let one = brodo::cache::read(
        &converted(&cache, &["--as", "cache", "--grid", "velocity"], "v.vdb"),
        &Limits::new(u64::MAX),
    )
    .unwrap();
    assert_eq!(entries_of(&one), [original[1].clone()]);
    let head = std::fs::read(converted(&cache, &["--as", "archive"], "a.vtu")).unwrap();
    assert_eq!(FileKind::of(&head), Some(FileKind::Archive));
}

/// A `.vdb`'s grids are written to a cache file as read: `info` gives the same facts of
/// each, an SDF stating the convention and another level set keeping OpenVDB's `class`;
/// the grids brodo does not read are left out by `--skip-unsupported`.
#[test]
fn convert_writes_a_vdbs_grids_to_a_cache_file() {
    let vdb = brodo_file("vdb_by14_v225.bin");
    let path = converted(&vdb, &["--as", "cache", "--skip-unsupported"], "vdb.cache");
    let mut out = Vec::new();
    mestolo::run(&Command::Info(Info::new(Input::new(path))), &mut out, &mut std::io::sink())
        .unwrap();
    let want: String = INFO_VDB
        .replacen("kind: OpenVDB file", "kind: cache file\nversion: 3", 1)
        .lines()
        .filter(|l| !l.starts_with("skipped: "))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(String::from_utf8(out).unwrap(), want);
    assert!(want.contains(&format!("{SDF_KEY:?} = {SDF_VERSION:?}")));
    let vectors = brodo_file("vdb_vec_by14_v225.bin");
    let path = converted(&vectors, &["--as", "cache"], "vectors.cache");
    let mut out = Vec::new();
    mestolo::run(&Command::Info(Info::new(Input::new(path))), &mut out, &mut std::io::sink())
        .unwrap();
    let want = info("vdb_vec_by14_v225.bin").replacen(
        "kind: OpenVDB file",
        "kind: cache file\nversion: 3",
        1,
    );
    assert_eq!(String::from_utf8(out).unwrap(), want);
    assert!(want.contains("[f64; 3]") && want.contains("[f32; 3]"));
}

/// A topology of one leaf at the origin.
fn one_leaf() -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    e.commit().unwrap().0
}

/// A field of `t`'s one leaf, its values `value(i)` by place in the leaf.
fn filled<T: brodo::field::Stored + Copy>(
    t: &Topology,
    background: T,
    value: impl Fn(usize) -> T,
) -> Field<T> {
    let n = t.leaf_numbers().next().unwrap();
    let mut f = Field::new(t, background);
    for (i, v) in f.leaf_mut(t, n).unwrap().iter_mut().enumerate() {
        *v = value(i);
    }
    f
}

/// Runs `words` on `input`, writing at `out`, and gives the file written.
fn run_on(input: &Path, words: &[&str], out: &str) -> Vec<u8> {
    let out = fresh(out);
    let mut all = args(&words[..1]);
    all.push(input.as_os_str().to_owned());
    all.extend(args(&words[1..]));
    all.extend([OsString::from("-o"), out.clone().into_os_string()]);
    mestolo::run(&parse(all).unwrap(), &mut Vec::new(), &mut std::io::sink()).unwrap();
    std::fs::read(out).unwrap()
}

/// A grid of each value type is described, written as `.vtu` as brodo's writer writes it,
/// and, of a scalar type, drawn as the same values of `f32` are.
#[test]
fn a_grid_of_every_value_type_is_described_converted_and_drawn() {
    let meta = |name: &str| GridMeta::new(name, [1.0; 3], "m").unwrap();
    let value = |i: usize| u8::try_from(i % 8 + i / 8 % 8 + i / 64).unwrap();
    let t = one_leaf();
    let f32s = filled(&t, 0.0_f32, |i| f32::from(value(i)));
    let f64s = filled(&t, 0.0_f64, |i| f64::from(value(i)));
    let u8s = filled(&t, 0_u8, value);
    let u32s = filled(&t, 0_u32, |i| u32::from(value(i)));
    let f32x3 = filled(&t, [0.0_f32; 3], |i| [f32::from(value(i)), 1.0, 2.0]);
    let f64x3 = filled(&t, [0.0_f64; 3], |i| [f64::from(value(i)), 1.0, 2.0]);
    let path = fresh("types.cache");
    let entries = [
        CacheEntry::new(&meta("f32"), &t, &f32s).unwrap(),
        CacheEntry::new(&meta("f64"), &t, &f64s).unwrap(),
        CacheEntry::new(&meta("u8"), &t, &u8s).unwrap(),
        CacheEntry::new(&meta("u32"), &t, &u32s).unwrap(),
        CacheEntry::new(&meta("f32x3"), &t, &f32x3).unwrap(),
        CacheEntry::new(&meta("f64x3"), &t, &f64x3).unwrap(),
    ];
    brodo::cache::write(&path, &entries, &brodo::cache::WriteOptions::new()).unwrap();

    let text = info_at(&path);
    for (i, t) in ["f32", "f64", "u8", "u32", "[f32; 3]", "[f64; 3]"].iter().enumerate() {
        assert!(text.contains(&format!("\n  type: {t}\n")), "grid {i}: {text}");
    }

    let want = |name: &str, write: &dyn Fn(&Path)| {
        let expected = fresh(&format!("{name}.expected.vtu"));
        write(&expected);
        let got = run_on(&path, &["convert", "--grid", name], &format!("{name}.vtu"));
        assert!(got == std::fs::read(&expected).unwrap(), "{name}");
    };
    want("f32", &|p| brodo::vtk::write(p, &t, &f32s, "f32").unwrap());
    want("f64", &|p| brodo::vtk::write(p, &t, &f64s, "f64").unwrap());
    want("u8", &|p| brodo::vtk::write(p, &t, &u8s, "u8").unwrap());
    want("u32", &|p| brodo::vtk::write(p, &t, &u32s, "u32").unwrap());
    want("f32x3", &|p| brodo::vtk::write(p, &t, &f32x3, "f32x3").unwrap());
    want("f64x3", &|p| brodo::vtk::write(p, &t, &f64x3, "f64x3").unwrap());

    let draw = |name: &str| {
        run_on(
            &path,
            &["slice", "--grid", name, "--axis", "z", "--at", "3"],
            &format!("{name}.png"),
        )
    };
    let of_f32 = draw("f32");
    for name in ["f64", "u8", "u32"] {
        assert!(draw(name) == of_f32, "{name}");
    }
}

/// A grid whose `class` is not "level set" is drawn as one with none, and one whose `class`
/// is, as a level set (docs/formats.md §9).
#[test]
fn a_grid_is_drawn_as_a_level_set_by_its_class() {
    let t = one_leaf();
    let f = filled(&t, 4.0_f32, |i| f32::from(u8::try_from(i % 8 + i / 8 % 8).unwrap()) - 7.0);
    let drawn = |name: &str, class: Option<&str>| {
        let mut m = GridMeta::new("g", [1.0; 3], "m").unwrap();
        if let Some(c) = class {
            m.extra.insert("class".to_owned(), c.to_owned());
        }
        let path = cache_file(&format!("{name}.cache"), &m, &t, &f);
        run_on(&path, &["slice", "--axis", "z", "--at", "3"], &format!("{name}.png"))
    };
    let plain = drawn("plain", None);
    assert!(drawn("fog", Some("fog volume")) == plain);
    assert!(drawn("level", Some("level set")) != plain);
}

/// A cache file of `cache_v2.bin`'s grids, grids of `u8`, `f64` and `[f64; 3]`, and
/// `cache_v2.bin`'s entry of bytes.
fn with_labels_and_bytes() -> PathBuf {
    let file =
        brodo::cache::read(&brodo_file("cache_v2.bin"), &Limits::new(DEFAULT_LIMIT)).unwrap();
    let mut entries: Vec<CacheEntry> = file.grids().into_iter().map(CacheEntry::copy).collect();
    let (t, _) = file.grids_named("density").remove(0).thaw(&Limits::new(DEFAULT_LIMIT)).unwrap();
    let labels = GridMeta::new("labels", [1.0; 3], "m").unwrap();
    entries.push(CacheEntry::new(&labels, &t, &Field::new(&t, 1_u8)).unwrap());
    let wide = GridMeta::new("wide", [1.0; 3], "m").unwrap();
    entries.push(CacheEntry::new(&wide, &t, &Field::new(&t, 0.5_f64)).unwrap());
    let flow = GridMeta::new("flow", [1.0; 3], "m/s").unwrap();
    entries.push(CacheEntry::new(&flow, &t, &Field::new(&t, [0.5_f64; 3])).unwrap());
    entries.extend(file.bytes_entries().into_iter().map(CacheEntry::copy_bytes));
    let path = fresh("labels_bytes.cache");
    brodo::cache::write(&path, &entries, &brodo::cache::WriteOptions::new()).unwrap();
    path
}

/// `--encoding` stores an archive's grids of a floating value type in the encoding named,
/// and its other grids and its entries of bytes exact; `exact` writes what no `--encoding`
/// does.
#[test]
fn convert_stores_an_archives_floating_grids_in_the_encoding_named() {
    let input = with_labels_and_bytes();
    let held = entries_of(&brodo::cache::read(&input, &Limits::new(u64::MAX)).unwrap());
    let plain = std::fs::read(converted(&input, &["--as", "archive"], "plain.archive")).unwrap();
    for (word, encoding) in
        [("exact", Encoding::Exact), ("binary16", Encoding::Binary16), ("8bit", Encoding::EightBit)]
    {
        let words = ["--as", "archive", "--encoding", word];
        let path = converted(&input, &words, &format!("{word}.archive"));
        let file = brodo::archive::read(&path, &Limits::new(u64::MAX)).unwrap();
        let encodings: Vec<_> =
            file.grids().iter().map(|g| (g.meta().name.clone(), g.encoding())).collect();
        let want = [
            ("density".to_owned(), encoding),
            ("velocity".to_owned(), encoding),
            ("labels".to_owned(), Encoding::Exact),
            ("wide".to_owned(), encoding),
            ("flow".to_owned(), encoding),
        ];
        assert_eq!(encodings, want, "{word}");
        let mut out = Vec::new();
        mestolo::run(
            &Command::Info(Info::new(Input::new(path.clone()))),
            &mut out,
            &mut std::io::sink(),
        )
        .unwrap();
        let named: Vec<String> = String::from_utf8(out)
            .unwrap()
            .lines()
            .filter_map(|l| l.strip_prefix("  encoding: ").map(str::to_owned))
            .collect();
        let words: Vec<&str> =
            want.iter().map(|(_, e)| if *e == Encoding::Exact { "exact" } else { word }).collect();
        assert_eq!(named, words, "{word}");
        let read = entries_of(&file);
        assert_eq!((&read[2], &read[5]), (&held[2], &held[5]), "{word}: labels and bytes exact");
        if encoding == Encoding::Exact {
            assert_eq!(std::fs::read(&path).unwrap(), plain);
        }
    }
    let vdb = brodo_file("vdb_by14_v225.bin");
    let words = ["--as", "archive", "--encoding", "8bit", "--skip-unsupported"];
    let path = converted(&vdb, &words, "vdb.archive");
    let file = brodo::archive::read(&path, &Limits::new(u64::MAX)).unwrap();
    assert!(!file.grids().is_empty());
    for g in file.grids() {
        assert_eq!(g.encoding(), Encoding::EightBit, "{}", g.meta().name);
    }
}

/// A value an encoding cannot hold is refused naming the grid's place; `--encoding` is
/// refused, as a command line refused, but with `--as archive`.
#[test]
fn an_encoding_is_refused_where_it_cannot_be_kept() {
    let t = one_leaf();
    let meta = GridMeta::new("hot", [1.0; 3], "K").unwrap();
    let input = cache_file("hot.cache", &meta, &t, &filled(&t, 0.0_f32, |i| 1.0e6 * i as f32));
    let run = |word: &str| {
        let out = fresh("hot.archive");
        let mut all = args(&["convert", input.to_str().unwrap(), "--as", "archive"]);
        all.extend(args(&["--encoding", word, "-o", out.to_str().unwrap()]));
        mestolo::run(&parse(all).unwrap(), &mut Vec::new(), &mut std::io::sink())
    };
    let refused = run("binary16");
    assert!(
        matches!(refused, Err(MestoloError::Cache(CacheError::Unrepresentable(0)))),
        "{refused:?}"
    );
    assert!(run("8bit").is_ok());
    let refused = |words: &[&str]| parse(args(words)).unwrap_err();
    for others in [&["--as", "cache"][..], &["--as", "vdb"], &["--as", "vtu"], &[]] {
        let mut words = vec!["convert", "f", "-o", "o.vdb", "--encoding", "8bit"];
        words.extend(others);
        let e = refused(&words);
        assert!(matches!(e, MestoloError::EncodingNotArchive) && e.is_usage(), "{others:?}");
    }
    let bad = refused(&["convert", "f", "-o", "o", "--as", "archive", "--encoding", "f16"]);
    assert!(
        matches!(bad, MestoloError::BadValue { option: "--encoding", value } if value == "f16")
    );
    let twice = ["convert", "f", "-o", "o", "--as", "archive", "--encoding", "exact"];
    let twice = refused(&[&twice[..], &["--encoding", "exact"]].concat());
    assert!(matches!(twice, MestoloError::Repeated(r) if r == "--encoding"));
    let info = refused(&["info", "f", "--encoding", "exact"]);
    assert!(matches!(info, MestoloError::UnknownOption(o) if o == "--encoding"));
    let none = parse(args(&["convert", "f", "-o", "o", "--as", "archive"])).unwrap();
    assert!(matches!(&none, Command::Convert(c) if c.encoding == Encoding::Exact), "{none:?}");
    let exe = env!("CARGO_BIN_EXE_mestolo");
    let words = ["convert", "f", "-o", "o.vdb", "--encoding", "8bit"];
    let usage = Process::new(exe).args(words).output().unwrap();
    assert_eq!(usage.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&usage.stderr).contains("--encoding is taken only with"));
}

/// A topology of a leaf at the origin and a tile of a leaf's size beside it, in x.
fn leaf_and_tile() -> Topology {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    e.add_tile(TileLevel::Lower, [8, 0, 0]).unwrap();
    e.commit().unwrap().0
}

/// Each component of a vector grid, of `[f32; 3]` and of `[f64; 3]`, leaves, tile and
/// background, is drawn as a scalar grid of its values is; the vectors are multiples of
/// (3, 4, 12), whose magnitude, 13 times, is exact.
#[test]
fn a_component_of_a_vector_grid_is_drawn_as_a_grid_of_its_values() {
    let t = leaf_and_tile();
    let a = |i: usize| u8::try_from(i % 8 + i / 8 % 8).unwrap();
    let (tile, background) = (20_u8, 30_u8);
    let n = t.tile_numbers().next().unwrap();
    let meta = |name: &str| GridMeta::new(name, [1.0; 3], "m").unwrap();
    let k = [3_u8, 4, 12];
    let mut v32 = filled(&t, k.map(|k| f32::from(k) * f32::from(background)), |i| {
        k.map(|k| f32::from(k) * f32::from(a(i)))
    });
    v32.set_tile(&t, n, k.map(|k| f32::from(k) * f32::from(tile))).unwrap();
    let mut v64 = filled(&t, k.map(|k| f64::from(k) * f64::from(background)), |i| {
        k.map(|k| f64::from(k) * f64::from(a(i)))
    });
    v64.set_tile(&t, n, k.map(|k| f64::from(k) * f64::from(tile))).unwrap();
    let mut entries = vec![
        CacheEntry::new(&meta("v32"), &t, &v32).unwrap(),
        CacheEntry::new(&meta("v64"), &t, &v64).unwrap(),
    ];
    for (name, k) in [("x", 3.0), ("y", 4.0), ("z", 12.0), ("magnitude", 13.0)] {
        let mut f = filled(&t, k * f64::from(background), |i| k * f64::from(a(i)));
        f.set_tile(&t, n, k * f64::from(tile)).unwrap();
        entries.push(CacheEntry::new(&meta(name), &t, &f).unwrap());
    }
    let path = fresh("components.cache");
    brodo::cache::write(&path, &entries, &brodo::cache::WriteOptions::new()).unwrap();
    let draw = |grid: &str, extra: &[&str]| {
        let mut words = vec!["slice", "--grid", grid, "--axis", "z", "--at", "3"];
        words.extend(extra);
        run_on(&path, &words, &format!("component_{grid}.png"))
    };
    // The components are proportional, so drawn over their own ranges they look alike:
    // one range for all tells them apart.
    let range = ["--range", "0,400"];
    let mut drawn = Vec::new();
    for component in ["x", "y", "z", "magnitude"] {
        let want = draw(component, &range);
        for grid in ["v32", "v64"] {
            let got = draw(grid, &[&range[..], &["--component", component]].concat());
            assert!(got == want, "{grid} {component}");
        }
        assert!(!drawn.contains(&want), "{component} drawn as another");
        drawn.push(want);
    }
    assert!(draw("v64", &["--component", "z"]) == draw("z", &[]));
}

/// `--range` draws the sequential map over it and `--region` the part of the plane named,
/// beyond the grid's bounds included, both as brodo's slice draws them, a level set's
/// diverging map kept where no range is given; a region of more pixels than drawn is
/// refused.
#[test]
fn a_range_and_a_region_are_drawn_as_brodos_slice_draws_them() {
    use brodo::slice::{ColorMap, Slice, render, to_bytes};
    let t = one_leaf();
    let f = filled(&t, 4.0_f32, |i| f32::from(u8::try_from(i % 8 + i / 8 % 8).unwrap()) - 7.0);
    let mut m = GridMeta::new("sdf", [1.0; 3], "m").unwrap();
    m.extra.insert(SDF_KEY.to_owned(), SDF_VERSION.to_owned());
    let path = cache_file("ranged.cache", &m, &t, &f);
    let draw = |extra: &[&str]| {
        let mut words = vec!["slice", "--axis", "z", "--at", "3"];
        words.extend(extra);
        run_on(&path, &words, "ranged.png")
    };
    let brodo = |min, max, map| {
        to_bytes(&render(&t, &f, Slice::new(Axis::Z, 3, min, max), map).unwrap()).unwrap()
    };
    let sequential = ColorMap::Sequential { min: -1.0, max: 2.5 };
    let diverging = ColorMap::Diverging { limit: 4.0 };
    assert!(draw(&[]) == brodo([0, 0], [7, 7], diverging));
    assert!(draw(&["--range", "-1,2.5"]) == brodo([0, 0], [7, 7], sequential));
    assert!(draw(&["--region", "-4,-2,11,9"]) == brodo([-4, -2], [11, 9], diverging));
    let both = draw(&["--region", "2,3,2,9", "--range", "-1,2.5"]);
    assert!(both == brodo([2, 3], [2, 9], sequential));
    let mut all = args(&["slice", path.to_str().unwrap(), "--axis", "z", "--at", "3"]);
    all.extend(args(&["--region", "0,0,8191,8192", "-o"]));
    all.push(fresh("huge.png").into_os_string());
    let refused = mestolo::run(&parse(all).unwrap(), &mut Vec::new(), &mut std::io::sink());
    assert!(
        matches!(refused, Err(MestoloError::ImageTooLarge { width: 8192, height: 8193, .. })),
        "{refused:?}"
    );
}

/// A component of a scalar grid is refused, and a vector grid with none names the option;
/// a value the options do not take is refused naming the option.
#[test]
fn what_a_slice_does_not_draw_is_refused() {
    let t = one_leaf();
    let meta = GridMeta::new("s", [1.0; 3], "m").unwrap();
    let path = cache_file("one_scalar.cache", &meta, &t, &Field::new(&t, 1.0_f32));
    let mut all = args(&["slice", path.to_str().unwrap(), "--axis", "z", "--at", "0"]);
    all.extend(args(&["--component", "x", "-o"]));
    all.push(fresh("component.png").into_os_string());
    let refused =
        mestolo::run(&parse(all).unwrap(), &mut Vec::new(), &mut std::io::sink()).unwrap_err();
    assert!(matches!(refused, MestoloError::ComponentOfScalar(ValueType::F32)), "{refused:?}");
    assert!(!refused.is_usage());
    let not_scalar = MestoloError::NotScalar(ValueType::F32x3).to_string();
    assert!(not_scalar.contains("--component"), "{not_scalar}");
    let slice = ["slice", "f", "--axis", "z", "--at", "0", "-o", "o.png"];
    for (option, value) in [
        ("--component", "w"),
        ("--range", "2,1"),
        ("--range", "1,1"),
        ("--range", "NaN,1"),
        ("--range", "1,inf"),
        ("--range", "1"),
        ("--range", "1,2,3"),
        ("--range", ""),
        ("--region", "1,0,0,0"),
        ("--region", "0,1,0,0"),
        ("--region", "0,0,1"),
        ("--region", "a,0,0,0"),
        ("--region", "0,0,0,0,0"),
    ] {
        let refused = parse(args(&[&slice[..], &[option, value]].concat()));
        assert!(
            matches!(&refused, Err(MestoloError::BadValue { option: o, value: v }) if *o == option && v == value),
            "{option} {value}: {refused:?}"
        );
    }
    let one = parse(args(&[&slice[..], &["--region", "0,0,0,0"]].concat()));
    assert!(matches!(&one, Ok(Command::Slice(s)) if s.region == Some([[0, 0], [0, 0]])), "{one:?}");
}

/// The program ends with 0, writing nothing to standard error, when standard output is
/// closed by its reader before it writes (ARCHITECTURE.md §6.3).
#[test]
fn the_program_ends_quietly_when_its_reader_has_closed() {
    let exe = env!("CARGO_BIN_EXE_mestolo");
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let run = Process::new(exe)
        .args(["info", brodo_file("cache_v2.bin").to_str().unwrap()])
        .stdout(writer)
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", String::from_utf8_lossy(&run.stderr));
    assert!(run.stderr.is_empty());
}

/// Runs the program on `words` with `input` on its standard input, giving its status, its
/// standard output and its standard error.
fn piped(words: &[&str], input: &[u8]) -> (Option<i32>, Vec<u8>, String) {
    use std::io::Write;
    let mut child = Process::new(env!("CARGO_BIN_EXE_mestolo"))
        .args(words)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let bytes = input.to_vec();
    let feeder = std::thread::spawn(move || stdin.write_all(&bytes).unwrap_or(()));
    let run = child.wait_with_output().unwrap();
    feeder.join().unwrap();
    (run.status.code(), run.stdout, String::from_utf8(run.stderr).unwrap())
}

/// A pipe, as `-` and, on a system that has one, as `/dev/stdin`, is read as the file is:
/// each kind's `info` is the same, and the limit bounds it as it does the file (ADR-0050's
/// amendment of 2026-12-14); a bare grid is refused as one. A file named `-` is read as
/// `./-`.
#[test]
fn a_pipe_and_standard_input_are_read_as_a_file_is() {
    for name in ["cache_v2.bin", "archive_v2_grids.bin", "vdb_by14_v225.bin", "hermite_v3.bin"] {
        let bytes = std::fs::read(brodo_file(name)).unwrap();
        let want = info(name);
        let inputs: &[&str] = if cfg!(unix) { &["-", "/dev/stdin"] } else { &["-"] };
        for &input in inputs {
            let (status, out, err) = piped(&["info", input], &bytes);
            assert_eq!((status, err.as_str()), (Some(0), ""), "{name} as {input}");
            assert_eq!(String::from_utf8(out).unwrap(), want, "{name} as {input}");
        }
        // The limit bounds a pipe as it does the file, below the bytes that name its kind.
        let path = brodo_file(name);
        for limit in ["1024", "4", "0"] {
            let (status, _, err) = piped(&["info", "-", "--limit", limit], &bytes);
            assert_eq!(status, Some(1), "{name}");
            let want = format!("more than the limit of {limit}");
            assert!(err.contains(&want), "{name}, {limit}: {err}");
            let (status, _, err) = piped(&["info", path.to_str().unwrap(), "--limit", limit], b"");
            assert_eq!(status, Some(1), "{name}");
            assert!(err.contains(&want), "{name}, {limit}: {err}");
        }
    }
    // A pipe of exactly the limit is read, of a kind that makes no more than it holds.
    for name in ["cache_v2.bin", "hermite_v3.bin", "vdb_by14_none.bin"] {
        let bytes = std::fs::read(brodo_file(name)).unwrap();
        let exactly = bytes.len().to_string();
        let (status, out, err) = piped(&["info", "-", "--limit", &exactly], &bytes);
        assert_eq!((status, err.as_str()), (Some(0), ""), "{name} of {exactly}");
        assert_eq!(String::from_utf8(out).unwrap(), info(name), "{name} of {exactly}");
    }
    let (status, _, err) = piped(&["info", "-"], b"not a file brodo reads");
    assert_eq!(status, Some(1));
    assert!(err.contains("\"-\" is not a cache file"), "{err}");
    let (status, _, err) =
        piped(&["info", "-"], &std::fs::read(brodo_file("frozen_v2_f32.bin")).unwrap());
    assert_eq!(status, Some(1));
    assert!(err.contains("\"-\" is a bare frozen grid"), "{err}");
    let dir = scratch::dir().join("dash");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(brodo_file("cache_v2.bin"), dir.join("-")).unwrap();
    let run = Process::new(env!("CARGO_BIN_EXE_mestolo"))
        .args(["info", "./-"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(run.stdout).unwrap(), info("cache_v2.bin"));
}

/// Runs `words` in the library, giving what it writes to its output and to its other writer.
fn ran(words: &[&str]) -> Result<(Vec<u8>, Vec<u8>), MestoloError> {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    mestolo::run(&parse(args(words))?, &mut out, &mut err)?;
    Ok((out, err))
}

/// `-o -` writes to standard output the bytes `-o <path>` writes at the path, of every
/// format and of a slice, of each version of brodo's profiles, and names a grid left out on
/// the other writer (ADR-0050's amendment of 2026-12-14).
#[test]
fn a_file_is_written_to_standard_output_as_at_a_path() {
    let cache = with_labels();
    let p = cache.to_str().unwrap();
    let cases: [&[&str]; 8] = [
        &["convert", p, "--as", "cache"],
        &["convert", p, "--as", "cache", "--format-version", "2"],
        &["convert", p, "--as", "archive", "--encoding", "binary16"],
        &["convert", p, "--as", "archive", "--format-version", "2"],
        &["convert", p, "--as", "vdb", "--skip-unsupported"],
        &["convert", p, "--as", "vtu", "--grid", "density"],
        &["slice", p, "--grid", "density", "--axis", "z", "--at", "0", "--region", "0,0,7,7"],
        &["convert", p, "--as", "cache", "--grid", "labels"],
    ];
    for (i, words) in cases.into_iter().enumerate() {
        let at = written(words, &fresh(&format!("at_{i}")));
        let (out, err) = ran(&[words, &["-o", "-"]].concat()).unwrap();
        assert!(out == at, "{words:?}");
        let skipped = words.contains(&"--skip-unsupported");
        let said = if skipped { "skipped \"labels\": .vdb does not hold u8\n" } else { "" };
        assert_eq!(String::from_utf8(err).unwrap(), said, "{words:?}");
    }
    // What standard output gives is read again from standard input.
    let (archive, _) = ran(&["convert", p, "--as", "archive", "-o", "-"]).unwrap();
    let (status, out, err) = piped(&["convert", "-", "--as", "cache", "-o", "-"], &archive);
    assert_eq!((status, err.as_str()), (Some(0), ""));
    assert!(out == written(&["convert", p, "--as", "cache"], &fresh("again.cache")));
}

/// `--format-version` writes the version named, 3 unless given, of a cache file and an
/// archive, whatever the input's; `info` writes the version a file states (ADR-0050's and
/// ADR-0067's amendments of 2026-12-14).
#[test]
fn the_format_version_is_written_as_chosen_and_told() {
    let cache = brodo_file("cache_v2.bin");
    let line = |path: &Path| {
        let text = info_at(path);
        text.lines().nth(1).unwrap_or_default().to_owned()
    };
    assert_eq!(line(&cache), "version: 2");
    assert_eq!(line(&brodo_file("archive_v2_grids.bin")), "version: 2");
    assert!(!info("vdb_by14_v225.bin").contains("version: "));
    for (extra, version) in
        [(&[][..], 3), (&["--format-version", "3"][..], 3), (&["--format-version", "2"][..], 2)]
    {
        let as_cache = converted(&cache, &[&["--as", "cache"][..], extra].concat(), "v.cache");
        let as_archive =
            converted(&cache, &[&["--as", "archive"][..], extra].concat(), "v.archive");
        let read = brodo::cache::read(&as_cache, &Limits::new(u64::MAX)).unwrap();
        assert_eq!(read.version().map(brodo::cache::Version::number), Some(version), "{extra:?}");
        let read = brodo::archive::read(&as_archive, &Limits::new(u64::MAX)).unwrap();
        let archive = read.archive_version().map(brodo::archive::Version::number);
        assert_eq!(archive, Some(version), "{extra:?}");
        assert_eq!(line(&as_cache), format!("version: {version}"));
        assert_eq!(line(&as_archive), format!("version: {version}"));
    }
}

/// `-o -` with `--force`, `convert` to it without `--as`, `--format-version` without `--as
/// cache` or `--as archive`, and a version not written are command lines refused.
#[test]
fn what_standard_output_and_the_format_version_do_not_take_is_refused() {
    let p = brodo_file("cache_v2.bin");
    let p = p.to_str().unwrap();
    let refused = |words: &[&str]| parse(args(words)).unwrap_err();
    let e = refused(&["convert", p, "-o", "-"]);
    assert!(matches!(e, MestoloError::StandardOutputFormat) && e.is_usage(), "{e:?}");
    let e = refused(&["convert", p, "-o", "-", "--as", "vdb", "--force"]);
    assert!(matches!(e, MestoloError::ForceStandardOutput) && e.is_usage(), "{e:?}");
    let e = refused(&["slice", p, "--axis", "z", "--at", "0", "-o", "-", "--force"]);
    assert!(matches!(e, MestoloError::ForceStandardOutput), "{e:?}");
    for words in
        [&["-o", "x.vdb"][..], &["-o", "x.vdb", "--as", "vdb"], &["-o", "-", "--as", "vtu"]]
    {
        let e = refused(&[&["convert", p, "--format-version", "2"][..], words].concat());
        assert!(matches!(e, MestoloError::VersionNotProfile) && e.is_usage(), "{e:?}");
    }
    for v in ["1", "4", "three"] {
        let e = refused(&["convert", p, "--as", "cache", "-o", "x", "--format-version", v]);
        assert!(matches!(e, MestoloError::BadValue { option: "--format-version", .. }), "{e:?}");
    }
    let e = refused(&["info", p, "--format-version", "2"]);
    assert!(matches!(e, MestoloError::UnknownOption(_)), "{e:?}");
}

/// A file written to standard output that its reader closes is cut short, and fails with
/// status 1, where `info`'s text ends quietly (ADR-0050's amendment of 2026-12-14).
#[test]
fn a_file_cut_short_on_standard_output_fails() {
    let exe = env!("CARGO_BIN_EXE_mestolo");
    let p = brodo_file("cache_v2.bin");
    for words in [
        &["convert", "--as", "cache"][..],
        &["convert", "--as", "vdb"],
        &["slice", "--grid", "density", "--axis", "z", "--at", "0", "--region", "0,0,7,7"],
    ] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let run = Process::new(exe)
            .args(words)
            .args([p.as_os_str(), "-o".as_ref(), "-".as_ref()])
            .stdout(writer)
            .output()
            .unwrap();
        assert_eq!(run.status.code(), Some(1), "{words:?}");
        assert!(String::from_utf8_lossy(&run.stderr).contains("pipe"), "{words:?}");
    }
}

/// A command a library caller makes is refused by `run` as its command line is by
/// `parse`, before its input is read: options that do not go together, and help on no
/// command (ADR-0050's amendment of 2026-12-15).
#[test]
fn run_refuses_a_command_whose_options_do_not_go_together() {
    use brodo::archive::Encoding;
    use mestolo::args::{FormatVersion, Slice};
    let absent = fresh("absent.cache");
    let input = || Input::new(absent.clone());
    let to = |name: &str, force: bool| Output::new(PathBuf::from(name), force);
    let convert = |format: Option<Format>, output: Output| {
        let mut c = Convert::new(input(), output);
        c.format = format;
        c
    };
    let mut encoded = convert(Some(Format::Vdb), to(fresh("o.vdb").to_str().unwrap(), false));
    encoded.encoding = Encoding::EightBit;
    let mut versioned = convert(None, to(fresh("o.vtu").to_str().unwrap(), false));
    versioned.format_version = FormatVersion::Two;
    let forced = convert(Some(Format::Cache), to("-", true));
    let unnamed = convert(None, to("-", false));
    let slice = Slice::new(input(), brodo::slice::Axis::Z, 0, to("-", true));
    let cases = [
        (Command::Convert(encoded), "EncodingNotArchive"),
        (Command::Convert(versioned), "VersionNotProfile"),
        (Command::Convert(forced), "ForceStandardOutput"),
        (Command::Convert(unnamed), "StandardOutputFormat"),
        (Command::Slice(slice), "ForceStandardOutput"),
        (Command::HelpOn("look".to_owned()), "UnknownCommand"),
    ];
    for (command, want) in cases {
        let e = mestolo::run(&command, &mut Vec::new(), &mut std::io::sink()).unwrap_err();
        assert!(format!("{e:?}").starts_with(want) && e.is_usage(), "{want}: {e:?}");
    }
}

/// Converting every grid of a `.vdb` holding grids brodo does not read, to a `.vdb`, a cache
/// file or an archive, refuses, naming them, as a grid of a type `.vdb` does not hold is
/// refused; with `--skip-unsupported` the file is written and each is named after it; a
/// grid named by `--grid` is written alone (ADR-0050's amendment of 2026-12-16).
#[test]
fn convert_names_a_vdbs_grids_brodo_does_not_read() {
    let input = brodo_file("vdb_by14_v225.bin");
    let unread = brodo::vdb::read(&input, &brodo::vdb::Options::new("m", Limits::new(1 << 30)))
        .unwrap()
        .skipped;
    assert_eq!(unread.len(), 2);
    let p = input.to_str().unwrap();
    let run = |words: &[&str], out: &Path| {
        let mut all = args(words);
        all.extend([OsString::from("-o"), out.as_os_str().to_owned()]);
        let mut said = Vec::new();
        mestolo::run(&parse(all).unwrap(), &mut said, &mut std::io::sink())
            .map(|()| String::from_utf8(said).unwrap())
    };
    let refused = run(&["convert", p], &fresh("unread.vdb"));
    assert!(
        matches!(&refused, Err(MestoloError::NotRead(names)) if *names == unread),
        "{refused:?}"
    );
    let names: Vec<String> = unread.iter().map(|n| format!("{n:?}")).collect();
    let message = refused.unwrap_err().to_string();
    assert!(message.contains(&names.join(", ")), "{message}");
    assert!(!fresh("unread.vdb").exists());
    let out = fresh("read.vdb");
    let said = run(&["convert", p, "--skip-unsupported"], &out).unwrap();
    let want: String =
        unread.iter().map(|n| format!("skipped {n:?}: brodo does not read it\n")).collect();
    assert_eq!(said, want);
    assert!(out.exists());
    let named = mestolo::load::load(&Input::new(input.clone())).unwrap().grids[0].meta.name.clone();
    let one = run(&["convert", p, "--grid", &named], &fresh("one.vdb"));
    assert!(one.as_deref().is_ok_and(str::is_empty), "{one:?}");
    // A cache file and an archive lose them alike, and are refused or name them alike.
    for format in ["cache", "archive"] {
        let at = fresh(&format!("unread.{format}"));
        let refused = run(&["convert", p, "--as", format], &at);
        assert!(matches!(&refused, Err(MestoloError::NotRead(n)) if *n == unread), "{refused:?}");
        let said = run(&["convert", p, "--as", format, "--skip-unsupported"], &at).unwrap();
        assert_eq!(said, want, "{format}");
        let one = run(&["convert", p, "--as", format, "--grid", &named], &fresh("one.cache"));
        assert!(one.as_deref().is_ok_and(str::is_empty), "{one:?}");
    }
}

/// `--skip-unsupported` leaving no grid, of a file holding none, is refused, as one leaving
/// none of its grids is.
#[test]
fn convert_refuses_to_leave_no_grid() {
    let path = fresh("none.cache");
    brodo::cache::write(&path, &[], &brodo::cache::WriteOptions::new()).unwrap();
    let mut all = args(&["convert", path.to_str().unwrap(), "--skip-unsupported", "-o"]);
    all.push(fresh("none.vdb").into_os_string());
    let e = mestolo::run(&parse(all).unwrap(), &mut Vec::new(), &mut std::io::sink());
    assert!(matches!(e, Err(MestoloError::NoneLeft)), "{e:?}");
}

/// The file is written before the grids left out are named, so that standard output closed
/// by its reader, as by `head`, loses the names and not the file; the program ends with 0.
#[test]
fn a_reader_closing_before_the_names_leaves_the_file_written() {
    let cache = with_labels();
    let out = fresh("before_names.vdb");
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let run = Process::new(env!("CARGO_BIN_EXE_mestolo"))
        .args(["convert", cache.to_str().unwrap(), "--skip-unsupported", "-o"])
        .arg(&out)
        .stdout(writer)
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(0), "{}", String::from_utf8_lossy(&run.stderr));
    assert!(out.exists());
}

/// Standard error closed by its reader loses the error's message, not its status: a command
/// line refused ends with 2 and a failure with 1, where writing the message panicked.
#[test]
fn a_closed_standard_error_keeps_the_status() {
    for (words, status) in [(vec!["nothing"], 2), (vec!["info", "/no/such/file"], 1)] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let run = Process::new(env!("CARGO_BIN_EXE_mestolo"))
            .args(&words)
            .stderr(writer)
            .output()
            .unwrap();
        assert_eq!(run.status.code(), Some(status), "{words:?}");
    }
}

/// `-h` or `--help` asks for the command's usage only as an option: as an option's value,
/// it is the value (ADR-0050's amendment of 2026-12-16).
#[test]
fn a_help_flag_as_an_options_value_is_the_value() {
    let c = parse(args(&["convert", "in.cache", "-o", "-h", "--as", "vdb"]));
    assert!(matches!(&c, Ok(Command::Convert(c)) if c.output.path == Path::new("-h")), "{c:?}");
    let g = parse(args(&["convert", "in.cache", "--grid", "--help", "-o", "o.vdb"]));
    assert!(matches!(&g, Ok(Command::Convert(c)) if c.grid.as_deref() == Some("--help")), "{g:?}");
    let h = parse(args(&["convert", "in.cache", "-o", "o.vdb", "-h"]));
    assert!(matches!(&h, Ok(Command::HelpOn(n)) if n == "convert"), "{h:?}");
    let ended = parse(args(&["convert", "-o", "o.vdb", "--", "-h"]));
    assert!(matches!(&ended, Ok(Command::Convert(c)) if c.input.path == Path::new("-h")));
}

/// A slice made by its caller with a range or a region `parse` refuses is refused by `run`
/// as its command line is, before the input is read.
#[test]
fn run_refuses_a_slices_range_and_region_as_parse_does() {
    let absent = fresh("absent_slice.cache");
    let words = ["slice", absent.to_str().unwrap(), "--axis", "z", "--at", "0", "-o", "s.png"];
    let Ok(Command::Slice(s)) = parse(args(&words)) else { panic!("a slice") };
    let with = |range: Option<[f64; 2]>, region: Option<[[i32; 2]; 2]>| {
        let mut b = s.clone();
        (b.range, b.region) = (range, region);
        b
    };
    let bad = [
        with(Some([1.0, 1.0]), None),
        with(Some([0.0, f64::INFINITY]), None),
        with(Some([f64::NAN, 1.0]), None),
        with(None, Some([[1, 0], [0, 0]])),
    ];
    for b in bad {
        let e = mestolo::run(&Command::Slice(b.clone()), &mut Vec::new(), &mut std::io::sink());
        assert!(matches!(&e, Err(MestoloError::BadValue { .. })), "{b:?}: {e:?}");
    }
}

/// A device or a pipe whose first bytes name no kind is refused once they are read, not
/// read on to the limit: `/dev/zero`, which never ends, is refused within a minute.
#[cfg(unix)]
#[test]
fn a_source_of_no_kind_is_refused_after_its_first_bytes() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let input = Input::new(PathBuf::from("/dev/zero"));
        let e =
            mestolo::run(&Command::Info(Info::new(input)), &mut Vec::new(), &mut std::io::sink());
        tx.send(e).unwrap_or(());
    });
    let e = rx.recv_timeout(std::time::Duration::from_secs(60));
    assert!(matches!(e, Ok(Err(MestoloError::UnknownKind(_)))), "{e:?}");
}
