//! The options the commands take, in one list, and a command's arguments read by it.

use std::ffi::OsString;
use std::path::PathBuf;

use brodo::archive::Encoding;
use brodo::slice::Axis;

use super::values::{
    axis, component, encoding, format, format_version, number, range, region, text,
};
use super::{Component, Format, FormatVersion};
use crate::error::MestoloError;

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
pub(crate) const OPTIONS: [Opt; 13] = [
    Opt { name: "--limit", example: Some("1"), commands: &["info", "slice", "convert"] },
    Opt { name: "--grid", example: Some("g"), commands: &["slice", "convert"] },
    Opt { name: "--axis", example: Some("x"), commands: &["slice"] },
    Opt { name: "--at", example: Some("-3"), commands: &["slice"] },
    Opt { name: "-o", example: Some("o"), commands: &["slice", "convert"] },
    Opt { name: "--force", example: None, commands: &["slice", "convert"] },
    Opt { name: "--as", example: Some("archive"), commands: &["convert"] },
    Opt { name: "--skip-unsupported", example: None, commands: &["convert"] },
    Opt { name: "--encoding", example: Some("8bit"), commands: &["convert"] },
    Opt { name: "--format-version", example: Some("2"), commands: &["convert"] },
    Opt { name: "--component", example: Some("magnitude"), commands: &["slice"] },
    Opt { name: "--range", example: Some("-1,2.5"), commands: &["slice"] },
    Opt { name: "--region", example: Some("-8,0,7,7"), commands: &["slice"] },
];

/// The options given, each at most once.
#[derive(Default)]
pub(super) struct Given {
    pub(super) input: Option<PathBuf>,
    pub(super) grid: Option<String>,
    pub(super) axis: Option<Axis>,
    pub(super) at: Option<i32>,
    pub(super) output: Option<PathBuf>,
    pub(super) force: bool,
    pub(super) skip_unsupported: bool,
    pub(super) limit: Option<u64>,
    pub(super) format: Option<Format>,
    pub(super) encoding: Option<Encoding>,
    pub(super) format_version: Option<FormatVersion>,
    pub(super) component: Option<Component>,
    pub(super) range: Option<[f64; 2]>,
    pub(super) region: Option<[[i32; 2]; 2]>,
}

/// Whether `-h` or `--help` stands among `command`'s arguments before `--` as an option,
/// not as the value of one, as in `-o -h`.
pub(super) fn asks_help(args: &[OsString], command: &str) -> bool {
    let mut args = args.iter();
    while let Some(a) = args.next() {
        if a == "--" {
            return false;
        }
        if a == "-h" || a == "--help" {
            return true;
        }
        let takes_value = OPTIONS
            .iter()
            .any(|o| *a == o.name && o.example.is_some() && o.commands.contains(&command));
        if takes_value {
            args.next();
        }
    }
    false
}

/// The options and input file of `command`, of the options `OPTIONS` gives it; after `--`,
/// every argument is the input.
pub(super) fn options(
    mut args: impl Iterator<Item = OsString>,
    command: &str,
) -> Result<Given, MestoloError> {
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
        "--format-version" => {
            once(&mut given.format_version, format_version(&text(v, name)?)?, twice)
        }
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
