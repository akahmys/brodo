//! 3MF (ARCHITECTURE.md §5.1, ADR-0026), after the 3MF Core Specification 1.4.0. This
//! module parses untrusted bytes: it is listed in `UNTRUSTED_INPUT`, indexes nothing
//! (CODING.md Rule 3), and is fuzzed (TESTING.md T6).
//!
//! A 3MF document is a ZIP package. Its relationships part, `_rels/.rels`, names the 3D
//! model part by the StartPart relationship. Parts are read stored or deflated, each
//! expanded to no more than `Limits::bytes` and checked against its size and CRC.
//!
//! The model part is XML, read as a stream. Refused: a document type declaration, an
//! entity other than XML's predefined ones and character references, an undeclared prefix,
//! an element in no namespace, a second root, an element left open, and text outside the
//! root. Elements of the core namespace must stand where the format puts them; elements
//! of other namespaces, extensions not required, are skipped with all they hold, as are
//! attributes with a prefix.
//!
//! What is read: the unit, millimetres when none is given; each object's mesh or
//! components; the build's items. A model that requires an extension is refused. The mesh
//! returned holds every item of the build, each object placed by its item's transform and
//! its components' transforms, the vertex a row vector on the left of each 3 × 4 matrix,
//! components' first. Under a transform that turns space inside out, triangles are turned
//! over, so that their orientation keeps to the outside. Support objects are skipped;
//! a surface or an object of type `other` in the build is refused, as it bounds no solid.
//! Objects no item reaches are not returned. Overlapping items are kept as they are.
//!
//! Groups (ADR-0030): each object holding a mesh is a group, named by its `name`, or by
//! its `id` as written when it has none; every placement of it shares the group.
//! Per-triangle properties are not read.

use std::collections::BTreeMap;
use std::path::Path;

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::ResolveResult;
use quick_xml::reader::NsReader;
use rawzip::{CompressionMethod, ZipArchive, ZipArchiveEntryWayfinder, ZipSliceArchive};

use crate::error::ReadError;
use crate::mesh::{Grouping, Limits, Mesh};

mod model;

use model::Reading;

const CORE: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const START_PART: &str = "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel";
const UNITS: [&str; 6] = ["micron", "millimeter", "centimeter", "inch", "foot", "meter"];

/// Reads a 3MF document at `path`, of no more than `limits.bytes`, as `from_bytes` reads its
/// bytes: a longer file is refused by its length before any of it is read, and no more
/// than the limit and one byte are read.
pub fn read(path: &Path, limits: &Limits) -> Result<Mesh, ReadError> {
    from_bytes(&limits.read_file(path)?, limits)
}

/// Reads a 3MF document's bytes, of no more than `limits.bytes`, each part it reads no more
/// once expanded.
pub fn from_bytes(bytes: &[u8], limits: &Limits) -> Result<Mesh, ReadError> {
    limits.check_bytes(u64::try_from(bytes.len()).unwrap_or(u64::MAX))?;
    let archive =
        ZipArchive::from_slice(bytes).map_err(|_| ReadError::Package("not a ZIP archive"))?;
    let parts = index(&archive)?;
    let rels = part(&archive, &parts, "_rels/.rels", limits)?;
    let target = start_part(&rels)?;
    let model = part(&archive, &parts, &target, limits)?;
    let text = std::str::from_utf8(&model).map_err(|_| ReadError::NotText)?;
    let mut reading = Reading::new(limits);
    walk(text, CORE, |node| reading.visit(node))?;
    reading.build()
}

/// The package's parts by name, without the leading `/` and compared without case, as the
/// Open Packaging Conventions name them, with how each is compressed.
fn index<T: AsRef<[u8]>>(
    archive: &ZipSliceArchive<T>,
) -> Result<BTreeMap<String, (ZipArchiveEntryWayfinder, CompressionMethod)>, ReadError> {
    let mut parts = BTreeMap::new();
    let mut entries = archive.entries();
    while let Some(entry) =
        entries.next_entry().map_err(|_| ReadError::Package("a damaged central directory"))?
    {
        if entry.is_dir() {
            continue;
        }
        let name = std::str::from_utf8(entry.file_path().as_bytes())
            .map_err(|_| ReadError::Package("a part name that is not UTF-8"))?
            .trim_start_matches('/')
            .to_ascii_lowercase();
        let place = (entry.wayfinder(), entry.compression_method());
        if parts.insert(name, place).is_some() {
            return Err(ReadError::Package("two parts of one name"));
        }
    }
    Ok(parts)
}

/// A part's bytes, expanded, of no more than `limits.bytes`, checked against its size and
/// CRC.
fn part<T: AsRef<[u8]>>(
    archive: &ZipSliceArchive<T>,
    parts: &BTreeMap<String, (ZipArchiveEntryWayfinder, CompressionMethod)>,
    name: &str,
    limits: &Limits,
) -> Result<Vec<u8>, ReadError> {
    let (wayfinder, method) =
        parts.get(name).ok_or(ReadError::Package("a part the package names is missing"))?;
    let entry = archive.get_entry(*wayfinder).map_err(|_| ReadError::Package("a damaged part"))?;
    let claim = entry.claim_verifier();
    limits.check_bytes(claim.uncompressed_size)?;
    let size = usize::try_from(claim.uncompressed_size)
        .map_err(|_| ReadError::Package("a part too large to hold"))?;
    let data = entry.data();
    let out = if *method == CompressionMethod::STORE {
        data.get(..size).ok_or(ReadError::Package("a stored part shorter than its size"))?.to_vec()
    } else if *method == CompressionMethod::DEFLATE {
        miniz_oxide::inflate::decompress_to_vec_with_limit(data, size)
            .map_err(|_| ReadError::Package("deflated data that does not expand to its size"))?
    } else {
        return Err(ReadError::Compression(method.to_string()));
    };
    if out.len() != size {
        return Err(ReadError::Package("a part that does not expand to its size"));
    }
    if rawzip::crc32(&out) != claim.crc {
        return Err(ReadError::Package("a part whose CRC does not match"));
    }
    Ok(out)
}

/// The model part's name, from the StartPart relationship.
fn start_part(rels: &[u8]) -> Result<String, ReadError> {
    let text = std::str::from_utf8(rels).map_err(|_| ReadError::NotText)?;
    let mut target = None;
    let mut path: Vec<String> = Vec::new();
    walk(text, RELATIONSHIPS, |node| {
        match node {
            Node::Open { name, attrs, .. } => {
                if name == "Relationship"
                    && path.last().is_some_and(|p| p == "Relationships")
                    && attr(attrs, "Type") == Some(START_PART)
                {
                    if target.is_some() {
                        return Err(ReadError::Package("two start parts"));
                    }
                    target = attr(attrs, "Target").map(str::to_owned);
                }
                path.push(name.to_owned());
            }
            Node::Close { .. } => {
                path.pop();
            }
        }
        Ok(())
    })?;
    let target = target.ok_or(ReadError::Package("no start part"))?;
    let name = target.trim_start_matches('/');
    let unsafe_path =
        name.is_empty() || name.split('/').any(|s| s.is_empty() || s == "." || s == "..");
    if unsafe_path || name.contains('\\') {
        return Err(ReadError::Package("a start part's name that is not a plain path"));
    }
    Ok(name.to_ascii_lowercase())
}

/// An element of the namespace a walk reads, as it is met.
enum Node<'a> {
    Open { name: &'a str, attrs: &'a [(String, String)], at: u64 },
    Close { at: u64 },
}

fn attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// Whether an entity reference is one XML predefines, or a character reference.
fn predefined(name: &str) -> bool {
    matches!(name, "lt" | "gt" | "amp" | "apos" | "quot") || name.starts_with('#')
}

/// An element's attributes that have no prefix, values normalised, into `out`.
fn attributes(
    e: &BytesStart<'_>,
    at: u64,
    out: &mut Vec<(String, String)>,
) -> Result<(), ReadError> {
    out.clear();
    for a in e.attributes() {
        let a = a.map_err(|x| ReadError::Xml { at, reason: x.to_string() })?;
        if a.key.as_namespace_binding().is_some() || a.key.prefix().is_some() {
            continue;
        }
        let value = a
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|x| ReadError::Xml { at, reason: x.to_string() })?;
        out.push((a.key.local_name().as_ref().to_owned(), value.into_owned()));
    }
    Ok(())
}

/// Where a walk stands: elements open, of them those inside a skipped one, and whether
/// the root was met.
#[derive(Default)]
struct Walk {
    depth: usize,
    foreign: usize,
    rooted: bool,
    attrs: Vec<(String, String)>,
}

impl Walk {
    /// A start or empty tag: `ours` is whether its namespace is the one read, none when it
    /// has no namespace.
    fn element(
        &mut self,
        e: &BytesStart<'_>,
        open: bool,
        ours: Option<bool>,
        at: u64,
        visit: &mut impl FnMut(Node<'_>) -> Result<(), ReadError>,
    ) -> Result<(), ReadError> {
        if self.depth == 0 {
            if self.rooted {
                return Err(ReadError::Model { at, reason: "a second root element" });
            }
            if ours == Some(false) {
                // Skipping a root of another namespace would leave nothing read, and a part
                // not of the format would read as an empty one.
                return Err(ReadError::Model { at, reason: "a root element of another namespace" });
            }
            self.rooted = true;
        }
        self.depth += usize::from(open);
        if self.foreign > 0 {
            self.foreign += usize::from(open);
            return Ok(());
        }
        match ours {
            None => Err(ReadError::Model { at, reason: "an element in no namespace" }),
            Some(false) => {
                self.foreign = usize::from(open);
                Ok(())
            }
            Some(true) => {
                attributes(e, at, &mut self.attrs)?;
                let name = e.local_name();
                visit(Node::Open { name: name.as_ref(), attrs: &self.attrs, at })?;
                if open { Ok(()) } else { visit(Node::Close { at }) }
            }
        }
    }

    fn end(
        &mut self,
        at: u64,
        visit: &mut impl FnMut(Node<'_>) -> Result<(), ReadError>,
    ) -> Result<(), ReadError> {
        self.depth = self
            .depth
            .checked_sub(1)
            .ok_or(ReadError::Model { at, reason: "an end tag with no start" })?;
        if self.foreign > 0 {
            self.foreign -= 1;
            Ok(())
        } else {
            visit(Node::Close { at })
        }
    }
}

/// Refuses an attribute of `e` whose prefix no element in scope declares, as an element's
/// is refused: one is skipped only once its namespace is known to be another.
fn declared(r: &NsReader<&[u8]>, e: &BytesStart<'_>, at: u64) -> Result<(), ReadError> {
    for a in e.attributes() {
        let a = a.map_err(|x| ReadError::Xml { at, reason: x.to_string() })?;
        if a.key.as_namespace_binding().is_none()
            && a.key.prefix().is_some()
            && matches!(r.resolver().resolve_attribute(a.key).0, ResolveResult::Unknown(_))
        {
            return Err(ReadError::Model { at, reason: "an undeclared namespace prefix" });
        }
    }
    Ok(())
}

/// Walks a well-formed document, giving `visit` the elements of namespace `home` with
/// their attributes that have no prefix; elements of other namespaces are skipped with all
/// they hold.
fn walk(
    text: &str,
    home: &str,
    mut visit: impl FnMut(Node<'_>) -> Result<(), ReadError>,
) -> Result<(), ReadError> {
    let mut r = NsReader::from_str(text);
    let mut w = Walk::default();
    let model = |at, reason| ReadError::Model { at, reason };
    loop {
        let at = r.buffer_position();
        let (ns, event) =
            r.read_resolved_event().map_err(|e| ReadError::Xml { at, reason: e.to_string() })?;
        let ours = match ns {
            ResolveResult::Bound(n) => Some(n.as_ref() == home),
            ResolveResult::Unbound => None,
            ResolveResult::Unknown(_) => return Err(model(at, "an undeclared namespace prefix")),
        };
        let outside = w.depth == 0;
        if let Event::Start(e) | Event::Empty(e) = &event {
            declared(&r, e, at)?;
        }
        match event {
            Event::Start(e) => w.element(&e, true, ours, at, &mut visit)?,
            Event::Empty(e) => w.element(&e, false, ours, at, &mut visit)?,
            Event::End(_) => w.end(at, &mut visit)?,
            Event::Text(t) if outside && !t.bytes().all(|b| b.is_ascii_whitespace()) => {
                return Err(model(at, "text outside the root element"));
            }
            Event::CData(_) if outside => return Err(model(at, "text outside the root element")),
            Event::GeneralRef(e) if outside || !predefined(&e) => {
                return Err(model(at, "an entity other than XML's predefined ones"));
            }
            Event::DocType(_) => return Err(model(at, "a document type declaration")),
            Event::Eof if !w.rooted => return Err(model(at, "no root element")),
            Event::Eof if w.depth > 0 => return Err(model(at, "an element left open")),
            Event::Eof => return Ok(()),
            Event::Text(_)
            | Event::CData(_)
            | Event::GeneralRef(_)
            | Event::Comment(_)
            | Event::Decl(_)
            | Event::PI(_) => {}
        }
    }
}
