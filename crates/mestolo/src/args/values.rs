//! The values the command line's options take, each parsed or refused naming its option.

use std::ffi::OsString;

use brodo::archive::Encoding;
use brodo::slice::Axis;

use super::{Component, Format, FormatVersion};
use crate::error::MestoloError;

pub(super) fn text(arg: OsString, what: &'static str) -> Result<String, MestoloError> {
    arg.into_string().map_err(|_| MestoloError::NotText(what))
}

pub(super) fn number<T: std::str::FromStr>(
    arg: OsString,
    option: &'static str,
) -> Result<T, MestoloError> {
    let s = text(arg, option)?;
    s.parse().map_err(|_| MestoloError::BadValue { option, value: s })
}

pub(super) fn format(s: &str) -> Result<Format, MestoloError> {
    match s {
        "vdb" => Ok(Format::Vdb),
        "vtu" => Ok(Format::Vtu),
        "cache" => Ok(Format::Cache),
        "archive" => Ok(Format::Archive),
        _ => Err(MestoloError::BadValue { option: "--as", value: s.to_owned() }),
    }
}

pub(super) fn encoding(s: &str) -> Result<Encoding, MestoloError> {
    match s {
        "exact" => Ok(Encoding::Exact),
        "binary16" => Ok(Encoding::Binary16),
        "8bit" => Ok(Encoding::EightBit),
        _ => Err(MestoloError::BadValue { option: "--encoding", value: s.to_owned() }),
    }
}

pub(super) fn format_version(s: &str) -> Result<FormatVersion, MestoloError> {
    match s {
        "2" => Ok(FormatVersion::Two),
        "3" => Ok(FormatVersion::Three),
        _ => Err(MestoloError::BadValue { option: "--format-version", value: s.to_owned() }),
    }
}

pub(super) fn component(s: &str) -> Result<Component, MestoloError> {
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
pub(super) fn range(s: &str) -> Result<[f64; 2], MestoloError> {
    match numbers::<f64, 2>(s) {
        Some([lo, hi]) if lo.is_finite() && hi.is_finite() && lo < hi => Ok([lo, hi]),
        _ => Err(MestoloError::BadValue { option: "--range", value: s.to_owned() }),
    }
}

/// `U0,V0,U1,V1`: the first corner no greater than the second in either coordinate.
pub(super) fn region(s: &str) -> Result<[[i32; 2]; 2], MestoloError> {
    match numbers::<i32, 4>(s) {
        Some([u0, v0, u1, v1]) if u0 <= u1 && v0 <= v1 => Ok([[u0, v0], [u1, v1]]),
        _ => Err(MestoloError::BadValue { option: "--region", value: s.to_owned() }),
    }
}

pub(super) fn axis(s: &str) -> Result<Axis, MestoloError> {
    match s {
        "x" => Ok(Axis::X),
        "y" => Ok(Axis::Y),
        "z" => Ok(Axis::Z),
        _ => Err(MestoloError::BadValue { option: "--axis", value: s.to_owned() }),
    }
}
