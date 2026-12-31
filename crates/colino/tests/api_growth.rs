//! Growth of the API (ADR-0035), colino's part: code written as a user outside the crate
//! writes it, against every type that may grow. Each `match` names every variant there is
//! and ends in a wildcard arm: a `#[non_exhaustive]` enum requires that arm, and an enum
//! without the attribute makes it unreachable, which the gate's lints deny, so a type
//! losing the attribute fails the gate. Each struct a user builds is built by its
//! constructor and set by assignment, and each one a user reads is read by its fields,
//! which a field added later leaves working.

use colino::any::{Format, format_of};
use colino::convert::Accuracy;
use colino::convert::{Options, Sign, convert};
use colino::error::{ConvertError, HermiteError, MeshError, ReadError, WriteError};
use colino::hermite::hermite;
use colino::mesh::{Limits, Mesh};
use colino::region::Source;

fn read_error(e: &ReadError) -> &'static str {
    match e {
        ReadError::NotStl(..) => "NotStl",
        ReadError::NotText => "NotText",
        ReadError::Unexpected { .. } => "Unexpected",
        ReadError::BadNumber { .. } => "BadNumber",
        ReadError::NotATriangle { .. } => "NotATriangle",
        ReadError::NotFinite(..) => "NotFinite",
        ReadError::Unsupported { .. } => "Unsupported",
        ReadError::UnknownStatement { .. } => "UnknownStatement",
        ReadError::BadNumberOnLine { .. } => "BadNumberOnLine",
        ReadError::BadVertex { .. } => "BadVertex",
        ReadError::BadFace { .. } => "BadFace",
        ReadError::NoVertex { .. } => "NoVertex",
        ReadError::Package(..) => "Package",
        ReadError::Compression(..) => "Compression",
        ReadError::Xml { .. } => "Xml",
        ReadError::Model { .. } => "Model",
        ReadError::UnknownElement { .. } => "UnknownElement",
        ReadError::RequiredExtension(..) => "RequiredExtension",
        ReadError::NoObject { .. } => "NoObject",
        ReadError::TooLarge { .. } => "TooLarge",
        ReadError::Io(..) => "Io",
        ReadError::NotBuilt(..) => "NotBuilt",
        _ => "later",
    }
}

fn format(f: &Format) -> &'static str {
    match f {
        Format::Stl => "Stl",
        Format::Obj => "Obj",
        Format::ThreeMf => "ThreeMf",
        _ => "later",
    }
}

fn mesh_error(e: &MeshError) -> &'static str {
    match e {
        MeshError::BadIndex { .. } => "BadIndex",
        MeshError::TooManyVertices => "TooManyVertices",
        MeshError::GroupCount { .. } => "GroupCount",
        MeshError::UnnamedGroup { .. } => "UnnamedGroup",
        MeshError::GroupZeroNamed => "GroupZeroNamed",
        MeshError::BadGroupName(..) => "BadGroupName",
        MeshError::NotFinite { .. } => "NotFinite",
        _ => "later",
    }
}

fn write_error(e: &WriteError) -> &'static str {
    match e {
        WriteError::Mesh(..) => "Mesh",
        WriteError::TooManyTriangles => "TooManyTriangles",
        WriteError::NotFinite { .. } => "NotFinite",
        WriteError::Io(..) => "Io",
        _ => "later",
    }
}

fn convert_error(e: &ConvertError) -> &'static str {
    match e {
        ConvertError::Mesh(..) => "Mesh",
        ConvertError::Tree(..) => "Tree",
        ConvertError::Field(..) => "Field",
        ConvertError::Meta(..) => "Meta",
        ConvertError::BadOption(..) => "BadOption",
        ConvertError::NoUnit => "NoUnit",
        ConvertError::OutOfRange => "OutOfRange",
        ConvertError::NotSdf => "NotSdf",
        _ => "later",
    }
}

fn hermite_error(e: &HermiteError) -> &'static str {
    match e {
        HermiteError::Mesh(..) => "Mesh",
        HermiteError::Field(..) => "Field",
        HermiteError::Format(..) => "Format",
        HermiteError::Transform => "Transform",
        HermiteError::SignOutsideBand(..) => "SignOutsideBand",
        _ => "later",
    }
}

fn accuracy(e: &Accuracy) -> &'static str {
    match e {
        Accuracy::Exact => "Exact",
        Accuracy::Approximate { .. } => "Approximate",
        _ => "later",
    }
}

fn sign(e: &Sign) -> &'static str {
    match e {
        Sign::Winding => "Winding",
        Sign::Parity => "Parity",
        _ => "later",
    }
}

/// A tetrahedron, its triangles facing out.
fn tetrahedron() -> Mesh {
    let vertices = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    Mesh::new(vertices, vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]])
}

#[test]
fn every_enum_that_may_grow_is_matched_with_a_wildcard() {
    assert_eq!(read_error(&ReadError::NotText), "NotText");
    assert_eq!(format(&format_of(b"v 0 0 0\n")), "Obj");
    assert_eq!(mesh_error(&MeshError::TooManyVertices), "TooManyVertices");
    assert_eq!(write_error(&WriteError::TooManyTriangles), "TooManyTriangles");
    let no_unit = convert(&tetrahedron(), &Options::new(0.25)).unwrap_err();
    assert_eq!(convert_error(&no_unit), "NoUnit");
    assert_eq!(hermite_error(&HermiteError::Transform), "Transform");
    assert_eq!(accuracy(&Accuracy::Exact), "Exact");
    assert_eq!(sign(&Sign::Parity), "Parity");
}

#[test]
fn every_struct_is_built_by_its_constructor_set_by_assignment_and_read_by_its_fields() {
    let mut mesh = tetrahedron();
    mesh.unit = Some("mm".to_owned());
    let mut options = Options::new(0.25);
    options.band = 2;
    options.accuracy = Accuracy::Exact;
    options.sign = Sign::Parity;
    let mut limits = Limits::new(10, 10, 1000);
    limits.bytes = 2000;
    assert_eq!((limits.triangles, limits.bytes), (10, 2000));
    let c = convert(&mesh, &options).unwrap();
    assert_eq!((c.meta.unit.as_str(), c.topology.leaf_count() > 0), ("mm", true));
    assert_eq!(c.sign, Sign::Parity);
    assert!(c.field.value_at(&c.topology, [0, 0, 0]).unwrap() < 0.0);
    assert_eq!(c.accuracy, options.accuracy);
    let produced = hermite(&mesh, &c).unwrap();
    assert_eq!((produced.unhit, produced.set.group_names().len()), (0, 0));
    let source = Source::new(&mesh).unwrap();
    let r = source.convert_region(&options, &[[0, 0, 0]]).unwrap();
    assert_eq!((r.meta.unit.as_str(), r.topology.leaf_count() > 0), ("mm", true));
    assert_eq!((r.sign, r.accuracy), (options.sign, options.accuracy));
    assert!(r.field.value_at(&r.topology, [0, 0, 0]).unwrap() < 0.0);
    let h = source.hermite_region(&r).unwrap();
    assert_eq!((h.unhit, h.signs.value_at(&r.topology, [0, 0, 0]).unwrap()), (0, 1));
    assert!(!h.crossings.is_empty());
}
