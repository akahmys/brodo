//! The command line (ADR-0050): a command, its input file and its options, parsed with
//! `std` alone. An option or argument a command does not take is an error naming it, never
//! ignored (CODING.md Rule 21).

use std::ffi::OsString;
use std::path::PathBuf;

use brodo::archive::Encoding;
use brodo::slice::Axis;

use crate::error::MestoloError;

/// The most a file may hold, and make when read, where `--limit` is not given: 4 GiB.
pub const DEFAULT_LIMIT: u64 = 4 << 30;

/// The file read, and the limit it is read under.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Input {
    /// Its path.
    pub path: PathBuf,
    /// The most it may hold, and the most reading it may make, in bytes.
    pub limit: u64,
}

impl Input {
    /// The file at `path`, read under the default limit.
    pub fn new(path: PathBuf) -> Self {
        Self { path, limit: DEFAULT_LIMIT }
    }
}

/// The file written, and whether one already there is replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Output {
    /// Its path.
    pub path: PathBuf,
    /// Whether a file already at `path` is replaced rather than refused.
    pub force: bool,
}

/// `info`: what a file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Info {
    /// The file read.
    pub input: Input,
}

impl Info {
    /// What `input` holds.
    pub fn new(input: Input) -> Self {
        Self { input }
    }
}

/// `slice`: a plane of a grid drawn as PNG, and what is drawn into it beyond the plane: a
/// component of a vector grid, a range of the sequential colour map, and a region of the
/// plane; each, where not given, as `slice` draws without it.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Slice {
    /// The file read.
    pub input: Input,
    /// The grid's name, where the file holds more than one.
    pub grid: Option<String>,
    /// The axis the slice is perpendicular to.
    pub axis: Axis,
    /// The slice's voxel coordinate along it.
    pub at: i32,
    /// The PNG written.
    pub output: Output,
    /// The component of a vector grid drawn, by `--component`; a scalar grid takes none.
    pub component: Option<Component>,
    /// The values drawn darkest and lightest by the sequential map, whatever the grid, a
    /// level set's included, by `--range`: finite, the first below the second.
    pub range: Option<[f64; 2]>,
    /// The least and greatest of the plane's two other coordinates drawn, u and v as
    /// `brodo::slice::Slice` names them, inclusive, by `--region`; with none, the grid's
    /// bounds.
    pub region: Option<[[i32; 2]; 2]>,
}

impl Slice {
    /// The plane perpendicular to `axis` at `at` of `input`'s only grid, drawn at `output`
    /// with no option.
    pub fn new(input: Input, axis: Axis, at: i32, output: Output) -> Self {
        Self { input, grid: None, axis, at, output, component: None, range: None, region: None }
    }
}

/// Equal where each part is, a range's values compared bit for bit, so that equality is
/// an equivalence.
impl PartialEq for Slice {
    fn eq(&self, other: &Self) -> bool {
        let bits = |r: Option<[f64; 2]>| r.map(|r| r.map(f64::to_bits));
        self.input == other.input
            && self.grid == other.grid
            && self.axis == other.axis
            && self.at == other.at
            && self.output == other.output
            && self.component == other.component
            && bits(self.range) == bits(other.range)
            && self.region == other.region
    }
}

impl Eq for Slice {}

/// `convert`: a file's grids written in another format.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Convert {
    /// The file read.
    pub input: Input,
    /// The grid's name: the one grid converted.
    pub grid: Option<String>,
    /// The format written, by `--as`; with none, by the output's name, `.vdb` or `.vtu`.
    pub format: Option<Format>,
    /// The file written.
    pub output: Output,
    /// Whether the grids the format cannot hold are left out, and named, rather than all
    /// refused; given by `--skip-unsupported`.
    pub skip_unsupported: bool,
    /// How an archive written stores the leaf values of its grids of a floating value
    /// type, given by `--encoding`; a grid of another type, and an entry of bytes, is
    /// stored exact whatever it is. `Exact` where `--encoding` is not given.
    pub encoding: Encoding,
}

impl Convert {
    /// Every grid of `input` written at `output`, in the format its name ends in, no grid
    /// left out, an archive's values stored exact.
    pub fn new(input: Input, output: Output) -> Self {
        Self {
            input,
            grid: None,
            format: None,
            output,
            skip_unsupported: false,
            encoding: Encoding::Exact,
        }
    }
}

/// The component of a vector grid `slice` draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Component {
    /// The first.
    X,
    /// The second.
    Y,
    /// The third.
    Z,
    /// The vector's length.
    Magnitude,
}

impl Output {
    /// The file at `path`, one already there replaced if `force`.
    pub fn new(path: PathBuf, force: bool) -> Self {
        Self { path, force }
    }
}

/// The format `convert` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Format {
    /// An OpenVDB file, of every grid or the one named.
    Vdb,
    /// An ASCII `.vtu` of one grid.
    Vtu,
    /// brodo's cache profile.
    Cache,
    /// brodo's archive profile.
    Archive,
}

/// What to do.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Command {
    /// Write the usage.
    Help,
    /// Write the usage of the command named, one `parse` knows: given by `help <command>`,
    /// or by `-h` or `--help` among a command's arguments before `--`.
    HelpOn(String),
    /// Write mestolo's version, given by `--version` or `-V`.
    Version,
    /// Write what a file holds.
    Info(Info),
    /// Draw a slice of a grid as PNG.
    Slice(Slice),
    /// Write a file's grids as `.vdb`, a cache file or an archive, or one as `.vtu`.
    Convert(Convert),
}

/// The commands that take a file, each its usage in `help <command>`.
pub(crate) const COMMANDS: [&str; 3] = ["info", "slice", "convert"];

/// An option: its name, a value it takes, none for a flag, and the commands that take it.
pub(crate) struct Opt {
    /// Its name, as given.
    pub(crate) name: &'static str,
    /// A value it takes, for its tests; none for a flag, which takes no value.
    pub(crate) example: Option<&'static str>,
    /// The commands that take it.
    pub(crate) commands: &'static [&'static str],
}

/// Every option, the one list `parse` takes them from and the usage is tested against.
pub(crate) const OPTIONS: [Opt; 12] = [
    Opt { name: "--limit", example: Some("1"), commands: &["info", "slice", "convert"] },
    Opt { name: "--grid", example: Some("g"), commands: &["slice", "convert"] },
    Opt { name: "--axis", example: Some("x"), commands: &["slice"] },
    Opt { name: "--at", example: Some("-3"), commands: &["slice"] },
    Opt { name: "-o", example: Some("o"), commands: &["slice", "convert"] },
    Opt { name: "--force", example: None, commands: &["slice", "convert"] },
    Opt { name: "--as", example: Some("archive"), commands: &["convert"] },
    Opt { name: "--skip-unsupported", example: None, commands: &["convert"] },
    Opt { name: "--encoding", example: Some("8bit"), commands: &["convert"] },
    Opt { name: "--component", example: Some("magnitude"), commands: &["slice"] },
    Opt { name: "--range", example: Some("-1,2.5"), commands: &["slice"] },
    Opt { name: "--region", example: Some("-8,0,7,7"), commands: &["slice"] },
];

/// The options given, each at most once.
#[derive(Default)]
struct Given {
    input: Option<PathBuf>,
    grid: Option<String>,
    axis: Option<Axis>,
    at: Option<i32>,
    output: Option<PathBuf>,
    force: bool,
    skip_unsupported: bool,
    limit: Option<u64>,
    format: Option<Format>,
    encoding: Option<Encoding>,
    component: Option<Component>,
    range: Option<[f64; 2]>,
    region: Option<[[i32; 2]; 2]>,
}

/// The command the arguments after the program's name give; none is refused, as
/// `NoCommand`.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command, MestoloError> {
    let mut args = args.into_iter();
    let Some(name) = args.next() else {
        return Err(MestoloError::NoCommand);
    };
    let name = text(name, "the command")?;
    let args: Vec<OsString> = args.collect();
    match name.as_str() {
        "help" | "-h" | "--help" => return Ok(help(&args)),
        "--version" | "-V" => return Ok(Command::Version),
        n if COMMANDS.contains(&n) => {}
        _ => return Err(MestoloError::UnknownCommand(name)),
    }
    let mut before_end = args.iter().take_while(|a| *a != "--");
    if before_end.any(|a| a == "-h" || a == "--help") {
        return Ok(Command::HelpOn(name));
    }
    let given = options(args.into_iter(), &name)?;
    command(&name, given)
}

/// The command `name` of the options `given`, refusing what it needs and was not given and
/// options that do not go together.
fn command(name: &str, given: Given) -> Result<Command, MestoloError> {
    let input = Input {
        path: given.input.ok_or(MestoloError::Missing("the input file"))?,
        limit: given.limit.unwrap_or(DEFAULT_LIMIT),
    };
    if given.encoding.is_some() && given.format != Some(Format::Archive) {
        return Err(MestoloError::EncodingNotArchive);
    }
    let force = given.force;
    let output = given.output.map(|path| Output { path, force });
    if name == "info" {
        return Ok(Command::Info(Info { input }));
    }
    let output = output.ok_or(MestoloError::Missing("-o"))?;
    if name == "convert" {
        return Ok(Command::Convert(Convert {
            input,
            grid: given.grid,
            format: given.format,
            output,
            skip_unsupported: given.skip_unsupported,
            encoding: given.encoding.unwrap_or_default(),
        }));
    }
    Ok(Command::Slice(Slice {
        input,
        grid: given.grid,
        axis: given.axis.ok_or(MestoloError::Missing("--axis"))?,
        at: given.at.ok_or(MestoloError::Missing("--at"))?,
        output,
        component: given.component,
        range: given.range,
        region: given.region,
    }))
}

/// The command of `help`, `-h` or `--help`: the usage of the command its first argument names, or the whole usage
/// for none or another.
fn help(args: &[OsString]) -> Command {
    match args.first().and_then(|a| a.to_str()) {
        Some(name) if COMMANDS.contains(&name) => Command::HelpOn(name.to_owned()),
        _ => Command::Help,
    }
}

/// The options and input file of `command`, of the options `OPTIONS` gives it; after `--`,
/// every argument is the input.
fn options(mut args: impl Iterator<Item = OsString>, command: &str) -> Result<Given, MestoloError> {
    let mut given = Given::default();
    let mut ended = false;
    while let Some(arg) = args.next() {
        let flag = arg.to_str().filter(|a| !ended && a.starts_with('-') && *a != "-");
        let Some(flag) = flag.map(str::to_owned) else {
            if given.input.is_some() {
                return Err(MestoloError::Extra(arg.to_string_lossy().into_owned()));
            }
            given.input = Some(PathBuf::from(arg));
            continue;
        };
        if flag == "--" {
            ended = true;
            continue;
        }
        let opt = OPTIONS.iter().find(|o| o.name == flag && o.commands.contains(&command));
        let Some(opt) = opt else {
            return Err(MestoloError::UnknownOption(flag));
        };
        let value = match opt.example {
            Some(_) => Some(args.next().ok_or(MestoloError::Missing(opt.name))?),
            None => None,
        };
        set(&mut given, opt.name, value)?;
    }
    Ok(given)
}

/// Sets option `name` to `value`, none for a flag, refusing it twice; a name no arm takes
/// is refused as not an option.
fn set(given: &mut Given, name: &'static str, value: Option<OsString>) -> Result<(), MestoloError> {
    let twice = || MestoloError::Repeated(name.to_owned());
    let v = value.unwrap_or_default();
    match name {
        "--force" => flag(&mut given.force, twice),
        "--skip-unsupported" => flag(&mut given.skip_unsupported, twice),
        "-o" => once(&mut given.output, PathBuf::from(v), twice),
        "--grid" => once(&mut given.grid, text(v, name)?, twice),
        "--axis" => once(&mut given.axis, axis(&text(v, name)?)?, twice),
        "--at" => once(&mut given.at, number(v, name)?, twice),
        "--as" => once(&mut given.format, format(&text(v, name)?)?, twice),
        "--encoding" => once(&mut given.encoding, encoding(&text(v, name)?)?, twice),
        "--limit" => once(&mut given.limit, number(v, name)?, twice),
        "--component" => once(&mut given.component, component(&text(v, name)?)?, twice),
        "--range" => once(&mut given.range, range(&text(v, name)?)?, twice),
        "--region" => once(&mut given.region, region(&text(v, name)?)?, twice),
        _ => Err(MestoloError::UnknownOption(name.to_owned())),
    }
}

fn flag(slot: &mut bool, twice: impl Fn() -> MestoloError) -> Result<(), MestoloError> {
    if std::mem::replace(slot, true) { Err(twice()) } else { Ok(()) }
}

fn once<T>(
    slot: &mut Option<T>,
    v: T,
    twice: impl Fn() -> MestoloError,
) -> Result<(), MestoloError> {
    if slot.replace(v).is_some() { Err(twice()) } else { Ok(()) }
}

fn text(arg: OsString, what: &'static str) -> Result<String, MestoloError> {
    arg.into_string().map_err(|_| MestoloError::NotText(what))
}

fn number<T: std::str::FromStr>(arg: OsString, option: &'static str) -> Result<T, MestoloError> {
    let s = text(arg, option)?;
    s.parse().map_err(|_| MestoloError::BadValue { option, value: s })
}

fn format(s: &str) -> Result<Format, MestoloError> {
    match s {
        "vdb" => Ok(Format::Vdb),
        "vtu" => Ok(Format::Vtu),
        "cache" => Ok(Format::Cache),
        "archive" => Ok(Format::Archive),
        _ => Err(MestoloError::BadValue { option: "--as", value: s.to_owned() }),
    }
}

fn encoding(s: &str) -> Result<Encoding, MestoloError> {
    match s {
        "exact" => Ok(Encoding::Exact),
        "binary16" => Ok(Encoding::Binary16),
        "8bit" => Ok(Encoding::EightBit),
        _ => Err(MestoloError::BadValue { option: "--encoding", value: s.to_owned() }),
    }
}

fn component(s: &str) -> Result<Component, MestoloError> {
    match s {
        "x" => Ok(Component::X),
        "y" => Ok(Component::Y),
        "z" => Ok(Component::Z),
        "magnitude" => Ok(Component::Magnitude),
        _ => Err(MestoloError::BadValue { option: "--component", value: s.to_owned() }),
    }
}

/// `N` numbers separated by commas, none else.
fn numbers<T: std::str::FromStr, const N: usize>(s: &str) -> Option<[T; N]> {
    let parts: Vec<T> = s.split(',').map(str::parse).collect::<Result<_, _>>().ok()?;
    parts.try_into().ok()
}

/// `MIN,MAX`: finite, the first below the second.
fn range(s: &str) -> Result<[f64; 2], MestoloError> {
    match numbers::<f64, 2>(s) {
        Some([lo, hi]) if lo.is_finite() && hi.is_finite() && lo < hi => Ok([lo, hi]),
        _ => Err(MestoloError::BadValue { option: "--range", value: s.to_owned() }),
    }
}

/// `U0,V0,U1,V1`: the first corner no greater than the second in either coordinate.
fn region(s: &str) -> Result<[[i32; 2]; 2], MestoloError> {
    match numbers::<i32, 4>(s) {
        Some([u0, v0, u1, v1]) if u0 <= u1 && v0 <= v1 => Ok([[u0, v0], [u1, v1]]),
        _ => Err(MestoloError::BadValue { option: "--region", value: s.to_owned() }),
    }
}

fn axis(s: &str) -> Result<Axis, MestoloError> {
    match s {
        "x" => Ok(Axis::X),
        "y" => Ok(Axis::Y),
        "z" => Ok(Axis::Z),
        _ => Err(MestoloError::BadValue { option: "--axis", value: s.to_owned() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two slices are equal where each part is, a range's values bit for bit.
    #[test]
    fn a_slice_equals_one_of_the_same_parts() {
        let output = Output::new(PathBuf::from("o.png"), false);
        let d = Slice {
            component: Some(Component::Z),
            range: Some([0.0, 1.0]),
            region: Some([[0, 0], [1, 1]]),
            ..Slice::new(Input::new(PathBuf::from("f")), Axis::Z, 3, output.clone())
        };
        assert_eq!(d, d.clone());
        for other in [
            Slice { input: Input::new(PathBuf::from("g")), ..d.clone() },
            Slice { grid: Some("g".to_owned()), ..d.clone() },
            Slice { axis: Axis::X, ..d.clone() },
            Slice { at: 4, ..d.clone() },
            Slice { output: Output::new(PathBuf::from("o.png"), true), ..d.clone() },
            Slice { component: Some(Component::X), ..d.clone() },
            Slice { range: Some([-0.0, 1.0]), ..d.clone() },
            Slice { range: None, ..d.clone() },
            Slice { region: Some([[0, 0], [1, 2]]), ..d.clone() },
        ] {
            assert_ne!(d, other);
        }
    }

    /// Each option of `OPTIONS` is taken by the commands it names, its value read, and
    /// refused given twice; by another command it is refused as not an option. An option a
    /// table names and `set` does not would be refused as not an option.
    #[test]
    fn every_option_is_taken_by_its_commands_and_no_other() {
        for command in COMMANDS {
            for opt in &OPTIONS {
                let once: Vec<&str> = [opt.name].into_iter().chain(opt.example).collect();
                let words = |times: usize| {
                    let mut words = vec!["f"];
                    (0..times).for_each(|_| words.extend(&once));
                    words.into_iter().map(OsString::from).collect::<Vec<_>>()
                };
                let given = options(words(1).into_iter(), command);
                let twice = options(words(2).into_iter(), command);
                let name = opt.name.to_owned();
                if opt.commands.contains(&command) {
                    assert!(given.is_ok(), "{command} {}: {:?}", opt.name, given.err());
                    assert!(
                        matches!(&twice, Err(MestoloError::Repeated(n)) if *n == name),
                        "{command} {}: {:?}",
                        opt.name,
                        twice.err()
                    );
                } else {
                    assert!(
                        matches!(&given, Err(MestoloError::UnknownOption(n)) if *n == name),
                        "{command} {}: {:?}",
                        opt.name,
                        given.err()
                    );
                }
            }
        }
    }
}
