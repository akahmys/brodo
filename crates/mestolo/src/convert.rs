//! `convert`: a file's grids written as `.vdb`, by brodo's writer, which takes grids of
//! `f32`, `f64`, `[f32; 3]` and `[f64; 3]`; as a cache file or an archive, a cache file's or
//! an archive's entries copied as they were, an archive's grids of a floating value type
//! stored in the encoding chosen, of the format version chosen; or one grid as an ASCII
//! `.vtu` (ARCHITECTURE.md §4.7, §6.1, §6.3). The file goes to a path, or to standard output
//! for `-o -`.

use std::ffi::OsStr;
use std::io::Write;

use brodo::archive::{Encoding, EntryOptions};
use brodo::cache::{CacheEntry, CacheFile, GridEntry, WriteOptions};
use brodo::field::{AnyField, Field, ValueType};
use brodo::topology::Topology;
use brodo::vdb::{VdbEntry, VdbFile};
use brodo::vtk::{VtkValue, to_bytes, write};

use crate::args::{Convert, Format, FormatVersion};
use crate::error::MestoloError;
use crate::load::{Grid, Loaded, Opened, load, named, open};
use crate::output::Target;

/// Writes `c.input`'s grids at `c.output`, or to `out` for `-o -`, in `c.format`, or with
/// none in the format the output's name ends in, `.vdb` or `.vtu`: every grid, or the one
/// `c.grid` names, as `.vdb`, a cache file or an archive of `c.format_version`, an
/// archive's grids of a floating value type in `c.encoding`; one grid as `.vtu`, its values
/// named as the grid is. Grids `.vdb` cannot hold, and a `.vdb` input's grids brodo does not
/// read where every grid is written, in any format, are refused, or, if
/// `c.skip_unsupported`, left out and each named in a line after the file is written, to
/// `out`, or to `err` when the file goes to `out`; none left is refused.
/// `c.skip_unsupported` for a `.vtu`, which holds one grid, is refused, as `SkipNotVdb`,
/// before the input is read.
pub fn convert(
    c: &Convert,
    out: &mut impl Write,
    err: &mut impl Write,
) -> Result<(), MestoloError> {
    let (input, grid, skip) = (&c.input, c.grid.as_deref(), c.skip_unsupported);
    let output = c.output.path.as_path();
    let by_name = || match output.extension().and_then(OsStr::to_str) {
        Some("vdb") => Ok(Format::Vdb),
        Some("vtu") => Ok(Format::Vtu),
        _ => Err(MestoloError::OutputKind(output.to_path_buf())),
    };
    let format = c.format.map_or_else(by_name, Ok)?;
    if skip && format == Format::Vtu {
        return Err(MestoloError::SkipNotVdb);
    }
    let standard = c.output.is_standard();
    let (to, names): (Target<'_>, &mut dyn Write) =
        if standard { (Target::Out(out), err) } else { (Target::Path(output), out) };
    match format {
        Format::Vdb => vdb(&load(input)?, grid, to, skip.then_some(names)),
        Format::Vtu => vtu(load(input)?.grid(grid)?, to),
        Format::Cache => profile(c, to, names, |entries, to| {
            let entries: Vec<_> = entries.into_iter().map(|(e, _)| e).collect();
            cache(&entries, c.format_version, to)
        }),
        Format::Archive => profile(c, to, names, |entries, to| {
            let chosen = |floating| if floating { c.encoding } else { Encoding::Exact };
            let pairs: Vec<_> =
                entries.iter().map(|(e, f)| (e, EntryOptions::new(chosen(*f)))).collect();
            archive(&pairs, c.format_version, to)
        }),
    }
}

/// `c`'s input written at `to` as a cache file or an archive, by `put`, which takes its
/// entries as `entries` gives them; the grids left out are named to `names` once the file
/// is written.
fn profile<'a>(
    c: &Convert,
    to: Target<'a>,
    names: &mut dyn Write,
    put: impl FnOnce(Vec<(CacheEntry, bool)>, Target<'a>) -> Result<(), MestoloError>,
) -> Result<(), MestoloError> {
    let (opened, grid) = (open(&c.input)?, c.grid.as_deref());
    let unread = match (&opened, grid) {
        (Opened::Vdb(file), None) => file.skipped.as_slice(),
        _ => &[],
    };
    if !unread.is_empty() && !c.skip_unsupported {
        return Err(MestoloError::NotRead(unread.to_vec()));
    }
    let entries = entries(&opened, grid)?;
    if c.skip_unsupported && entries.is_empty() {
        return Err(MestoloError::NoneLeft);
    }
    put(entries, to)?;
    name_unread(unread, names)
}

/// Names each of `unread`, the grids left out because brodo does not read them.
fn name_unread(unread: &[String], out: &mut dyn Write) -> Result<(), MestoloError> {
    for name in unread {
        writeln!(out, "skipped {name:?}: brodo does not read it")?;
    }
    Ok(())
}

/// `entries` as a cache file of `version`: at a path whole, or to a stream, one entry at a
/// time for version 3, whose directory comes last, and whole for version 2.
fn cache(
    entries: &[CacheEntry],
    version: FormatVersion,
    to: Target<'_>,
) -> Result<(), MestoloError> {
    let v = match version {
        FormatVersion::Two => brodo::cache::Version::Two,
        FormatVersion::Three => brodo::cache::Version::Three,
    };
    let options = WriteOptions::new().with_version(v);
    match to {
        Target::Out(out) if v == brodo::cache::Version::Three => {
            let mut w = brodo::cache::StreamWriter::new(out, &options)?;
            for e in entries {
                w.push(e)?;
            }
            w.finish()?.flush()?;
            Ok(())
        }
        to @ (Target::Path(_) | Target::Out(_)) => to.put(
            |path| brodo::cache::write(path, entries, &options),
            || brodo::cache::to_bytes(entries, &options),
        ),
    }
}

/// `pairs` as an archive of `version`, as `cache` writes a cache file.
fn archive(
    pairs: &[(&CacheEntry, EntryOptions)],
    version: FormatVersion,
    to: Target<'_>,
) -> Result<(), MestoloError> {
    let v = match version {
        FormatVersion::Two => brodo::archive::Version::Two,
        FormatVersion::Three => brodo::archive::Version::Three,
    };
    let options = brodo::archive::WriteOptions::new().with_version(v);
    match to {
        Target::Out(out) if v == brodo::archive::Version::Three => {
            let mut w = brodo::archive::StreamWriter::new(out, &options)?;
            for (e, o) in pairs {
                w.push(e, o)?;
            }
            w.finish()?.flush()?;
            Ok(())
        }
        to @ (Target::Path(_) | Target::Out(_)) => to.put(
            |path| brodo::archive::write(path, pairs, &options),
            || brodo::archive::to_bytes(pairs, &options),
        ),
    }
}

/// Every grid, or the one `grid` names, as `.vdb`, refused naming every grid of a type
/// `.vdb` does not hold, and then every grid of a `.vdb` input brodo does not read, which
/// writing every grid would lose; or, given `skipped`, each such grid left out and named
/// there once the file is written, none left refused.
fn vdb(
    loaded: &Loaded,
    grid: Option<&str>,
    to: Target<'_>,
    skipped: Option<&mut dyn Write>,
) -> Result<(), MestoloError> {
    let grids = match grid {
        Some(_) => vec![loaded.grid(grid)?],
        None => loaded.grids.iter().collect(),
    };
    let unread = if grid.is_none() { loaded.skipped.clone() } else { Vec::new() };
    let (grids, not_written): (Vec<_>, Vec<_>) =
        grids.into_iter().partition(|g| floating(g.field.value_type()));
    let not_written: Vec<_> =
        not_written.iter().map(|g| (g.meta.name.clone(), g.field.value_type())).collect();
    let skip = skipped.is_some();
    if !not_written.is_empty() && (!skip || grids.is_empty()) {
        return Err(MestoloError::NotWritten(not_written));
    }
    if !unread.is_empty() && (!skip || grids.is_empty()) {
        return Err(MestoloError::NotRead(unread));
    }
    if skip && grids.is_empty() {
        return Err(MestoloError::NoneLeft);
    }
    let entries = grids.into_iter().map(entry).collect::<Result<Vec<_>, _>>()?;
    to.put(|path| brodo::vdb::write(path, &entries), || brodo::vdb::to_bytes(&entries))?;
    // The names after the file, so that a reader closing their stream, as `head` does,
    // leaves the file written.
    if let Some(out) = skipped {
        for (name, value_type) in &not_written {
            writeln!(out, "skipped {name:?}: .vdb does not hold {value_type}")?;
        }
        name_unread(&unread, out)?;
    }
    Ok(())
}

fn entry(g: &Grid) -> Result<VdbEntry, MestoloError> {
    let (m, t) = (&g.meta, &g.topology);
    match &g.field {
        AnyField::F32(f) => Ok(VdbEntry::new(m, t, f)?),
        AnyField::F64(f) => Ok(VdbEntry::new(m, t, f)?),
        AnyField::F32x3(f) => Ok(VdbEntry::new(m, t, f)?),
        AnyField::F64x3(f) => Ok(VdbEntry::new(m, t, f)?),
        AnyField::U8(_) | AnyField::U32(_) | _ => {
            Err(MestoloError::ValueType(g.field.value_type()))
        }
    }
}

/// A file's entries for a cache file or an archive: a cache file's or an archive's copied
/// as they were, its grids and then its entries of bytes, or the one grid `grid` names; a
/// `.vdb`'s grids as read, or the one named. Each is paired with whether it is a grid of a
/// floating value type, the entries an encoding other than `Exact` is for.
fn entries(opened: &Opened, grid: Option<&str>) -> Result<Vec<(CacheEntry, bool)>, MestoloError> {
    match opened {
        Opened::Cache { file, .. } => copied(file, grid),
        Opened::Vdb(file) => from_vdb(file, grid),
    }
}

fn copied(file: &CacheFile, grid: Option<&str>) -> Result<Vec<(CacheEntry, bool)>, MestoloError> {
    let grids = file.grids();
    let copy = |g: GridEntry<'_>| {
        let f = floating(g.value_type());
        (CacheEntry::copy(g), f)
    };
    let Some(name) = grid else {
        let bytes = file.bytes_entries().into_iter().map(|b| (CacheEntry::copy_bytes(b), false));
        return Ok(grids.into_iter().map(copy).chain(bytes).collect());
    };
    Ok(vec![copy(named(grids, name, |g| &g.meta().name)?)])
}

/// Whether values of type `t` are floating: those `.vdb` holds and an archive may store
/// quantised.
fn floating(t: ValueType) -> bool {
    matches!(t, ValueType::F32 | ValueType::F64 | ValueType::F32x3 | ValueType::F64x3)
}

fn from_vdb(file: &VdbFile, grid: Option<&str>) -> Result<Vec<(CacheEntry, bool)>, MestoloError> {
    let chosen: Vec<_> = match grid {
        None => file.grids.iter().collect(),
        Some(name) => vec![named(&file.grids, name, |g| &g.meta.name)?],
    };
    chosen
        .into_iter()
        .map(|g| match &g.field {
            AnyField::F32(f) => Ok((CacheEntry::new(&g.meta, &g.topology, f)?, true)),
            AnyField::F64(f) => Ok((CacheEntry::new(&g.meta, &g.topology, f)?, true)),
            AnyField::F32x3(f) => Ok((CacheEntry::new(&g.meta, &g.topology, f)?, true)),
            AnyField::F64x3(f) => Ok((CacheEntry::new(&g.meta, &g.topology, f)?, true)),
            AnyField::U8(_) | AnyField::U32(_) | _ => {
                Err(MestoloError::ValueType(g.field.value_type()))
            }
        })
        .collect()
}

fn vtu(g: &Grid, to: Target<'_>) -> Result<(), MestoloError> {
    let (t, name) = (&g.topology, g.meta.name.as_str());
    match &g.field {
        AnyField::F32(f) => vtu_of(t, f, name, to),
        AnyField::F64(f) => vtu_of(t, f, name, to),
        AnyField::U8(f) => vtu_of(t, f, name, to),
        AnyField::U32(f) => vtu_of(t, f, name, to),
        AnyField::F32x3(f) => vtu_of(t, f, name, to),
        AnyField::F64x3(f) => vtu_of(t, f, name, to),
        _ => Err(MestoloError::ValueType(g.field.value_type())),
    }
}

fn vtu_of<T: VtkValue>(
    t: &Topology,
    f: &Field<T>,
    name: &str,
    to: Target<'_>,
) -> Result<(), MestoloError> {
    to.put(|path| write(path, t, f, name), || to_bytes(t, f, name))
}
