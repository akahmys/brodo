//! The command line (ADR-0050): a command, its input file and its options, parsed with
//! `std` alone. An option or argument a command does not take is an error naming it, never
//! ignored (CODING.md Rule 21).

use std::ffi::OsString;

use crate::error::MestoloError;

mod check;
mod options;
mod request;
mod values;

pub use request::{
    Command, Component, Convert, DEFAULT_LIMIT, Format, FormatVersion, Info, Input, Output, Slice,
};

pub(crate) use check::check;
#[cfg(test)]
pub(crate) use options::OPTIONS;
use options::{Given, asks_help, options};
use values::text;

/// The commands that take a file, each its usage in `help <command>`.
pub(crate) const COMMANDS: [&str; 3] = ["info", "slice", "convert"];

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
        "help" | "-h" | "--help" => return help(&args),
        "--version" | "-V" => {
            return match args.first() {
                Some(extra) => Err(MestoloError::Extra(extra.to_string_lossy().into_owned())),
                None => Ok(Command::Version),
            };
        }
        n if COMMANDS.contains(&n) => {}
        _ => return Err(MestoloError::UnknownCommand(name)),
    }
    if asks_help(&args, &name) {
        return Ok(Command::HelpOn(name));
    }
    let given = options(args.into_iter(), &name)?;
    let command = command(&name, given)?;
    check(&command)?;
    Ok(command)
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
    let profile = matches!(given.format, Some(Format::Cache | Format::Archive));
    if given.format_version.is_some() && !profile {
        return Err(MestoloError::VersionNotProfile);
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
            format_version: given.format_version.unwrap_or_default(),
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

/// The command of `help`, `-h` or `--help`: the whole usage for no argument or one naming
/// help itself, the usage of the command one names, and any other refused, as `UnknownCommand`,
/// or `Extra` for a second.
fn help(args: &[OsString]) -> Result<Command, MestoloError> {
    let Some((first, rest)) = args.split_first() else {
        return Ok(Command::Help);
    };
    if let Some(extra) = rest.first() {
        return Err(MestoloError::Extra(extra.to_string_lossy().into_owned()));
    }
    let name = text(first.clone(), "the command")?;
    match name.as_str() {
        "help" | "-h" | "--help" => Ok(Command::Help),
        n if COMMANDS.contains(&n) => Ok(Command::HelpOn(name)),
        _ => Err(MestoloError::UnknownCommand(name)),
    }
}

#[cfg(test)]
mod tests;
