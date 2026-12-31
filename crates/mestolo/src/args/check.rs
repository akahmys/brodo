//! The options that do not go together, refused.

use brodo::archive::Encoding;

use super::{COMMANDS, Command, Format, FormatVersion, values};
use crate::error::MestoloError;

/// Refuses a command whose options do not go together, as its command line is refused,
/// whether `parse` made it or a caller of `run` did (ADR-0050's amendment of 2026-12-15).
pub(crate) fn check(command: &Command) -> Result<(), MestoloError> {
    let output = match command {
        Command::HelpOn(name) if !COMMANDS.contains(&name.as_str()) => {
            return Err(MestoloError::UnknownCommand(name.clone()));
        }
        Command::Slice(s) => {
            if let Some(r) = s.range {
                values::range(&format!("{},{}", r[0], r[1]))?;
            }
            if let Some([[u0, v0], [u1, v1]]) = s.region {
                values::region(&format!("{u0},{v0},{u1},{v1}"))?;
            }
            &s.output
        }
        Command::Convert(c) => {
            // The format, given or named by the output's ending, `.vtu` the one other than
            // `.vdb` an ending names.
            let vtu = c.output.path.extension().is_some_and(|e| e == "vtu");
            let format = c.format.or(vtu.then_some(Format::Vtu));
            if c.skip_unsupported && format == Some(Format::Vtu) {
                return Err(MestoloError::SkipNotVdb);
            }
            if c.encoding != Encoding::Exact && c.format != Some(Format::Archive) {
                return Err(MestoloError::EncodingNotArchive);
            }
            let profile = matches!(c.format, Some(Format::Cache | Format::Archive));
            if c.format_version != FormatVersion::default() && !profile {
                return Err(MestoloError::VersionNotProfile);
            }
            if c.output.is_standard() && c.format.is_none() {
                return Err(MestoloError::StandardOutputFormat);
            }
            &c.output
        }
        Command::Help | Command::HelpOn(_) | Command::Version | Command::Info(_) => {
            return Ok(());
        }
    };
    if output.is_standard() && output.force {
        return Err(MestoloError::ForceStandardOutput);
    }
    Ok(())
}
