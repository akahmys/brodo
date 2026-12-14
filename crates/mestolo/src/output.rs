//! A command's file: refused where one is already there but by `--force`, or where `-o`
//! names no file, before the input is read. brodo's writers write it whole, to a hidden file
//! beside it renamed over it, so that a reader sees the old file or the new one; `-o -`
//! writes it to standard output instead (ADR-0050).

use std::io::Write;
use std::path::Path;

use crate::args::Output;
use crate::error::MestoloError;

/// Refuses `output` if its path names no file, or a file is at its path and `--force` was
/// not given; standard output is neither.
pub fn check(output: &Output) -> Result<(), MestoloError> {
    if output.is_standard() {
        return Ok(());
    }
    if output.path.file_name().is_none() {
        return Err(MestoloError::Missing("a file name in -o"));
    }
    if !output.force && std::fs::symlink_metadata(&output.path).is_ok() {
        return Err(MestoloError::Exists(output.path.clone()));
    }
    Ok(())
}

/// Where a command's file goes: a path, written whole by brodo's writer, or standard
/// output.
pub enum Target<'a> {
    /// The file at a path.
    Path(&'a Path),
    /// Standard output, or what stands for it.
    Out(&'a mut dyn Write),
}

impl<'a> Target<'a> {
    /// The target of `output`, standard output being `out`.
    pub fn of(output: &'a Output, out: &'a mut dyn Write) -> Target<'a> {
        if output.is_standard() { Target::Out(out) } else { Target::Path(&output.path) }
    }

    /// Writes the file: at a path by `at`, or to the stream the bytes `bytes` makes.
    pub fn put<E>(
        self,
        at: impl FnOnce(&Path) -> Result<(), E>,
        bytes: impl FnOnce() -> Result<Vec<u8>, E>,
    ) -> Result<(), MestoloError>
    where
        MestoloError: From<E>,
    {
        match self {
            Target::Path(p) => Ok(at(p)?),
            Target::Out(out) => Ok(out.write_all(&bytes()?)?),
        }
    }
}
