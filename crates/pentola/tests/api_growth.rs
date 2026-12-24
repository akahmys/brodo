//! API growth acceptance (ADR-0035, ADR-0063, ADR-0064), `pentola`'s part: every enum that
//! may grow requires a wildcard arm in a `match` outside the crate, and each struct a user
//! reads is read by its fields, which a field added later leaves working.

use colino::convert::{Options, convert};
use colino::mesh::Mesh;
use pentola::analysis::Connectivity;
use pentola::error::{AnalysisError, EntryError, ReportError, SdfError};
use pentola::morphology::Morphology;
use pentola::report::{Check, Place, Reference, ThinKind, report};
use pentola::surface::Surface;

fn analysis_error(e: &AnalysisError) -> &'static str {
    match e {
        AnalysisError::Field(..) => "Field",
        AnalysisError::Tree(..) => "Tree",
        AnalysisError::TooLarge => "TooLarge",
        AnalysisError::Unlabelled(..) => "Unlabelled",
        AnalysisError::Unbounded => "Unbounded",
        _ => "later",
    }
}

fn entry_error(e: &EntryError) -> &'static str {
    match e {
        EntryError::Cache(..) => "Cache",
        EntryError::ValueType(..) => "ValueType",
        EntryError::Sdf(..) => "Sdf",
        _ => "later",
    }
}

fn connectivity(e: Connectivity) -> &'static str {
    match e {
        Connectivity::Six => "Six",
        Connectivity::TwentySix => "TwentySix",
        _ => "later",
    }
}

fn sdf_error(e: &SdfError) -> &'static str {
    match e {
        SdfError::NotSdf => "NotSdf",
        SdfError::Transform => "Transform",
        SdfError::Band => "Band",
        SdfError::Values => "Values",
        SdfError::MeshTooLarge => "MeshTooLarge",
        SdfError::Apart => "Apart",
        SdfError::UnsupportedTile(..) => "UnsupportedTile",
        SdfError::BadOption(..) => "BadOption",
        SdfError::NarrowBand => "NarrowBand",
        SdfError::OverBudget { .. } => "OverBudget",
        SdfError::Rebuilt => "Rebuilt",
        SdfError::Hermite => "Hermite",
        SdfError::Empty => "Empty",
        SdfError::Analysis(..) => "Analysis",
        SdfError::Grid(..) => "Grid",
        SdfError::Mesh(..) => "Mesh",
        SdfError::Meta(..) => "Meta",
        SdfError::Field(..) => "Field",
        SdfError::Tree(..) => "Tree",
        _ => "later",
    }
}

fn report_error(e: &ReportError) -> &'static str {
    match e {
        ReportError::Mesh(..) => "Mesh",
        ReportError::Analysis(..) => "Analysis",
        ReportError::Transform => "Transform",
        ReportError::TooFar => "TooFar",
        ReportError::Region(..) => "Region",
        _ => "later",
    }
}
fn reference(e: &Reference) -> &'static str {
    match e {
        Reference::Closed { .. } => "Closed",
        Reference::None { .. } => "None",
        _ => "later",
    }
}
fn place(e: &Place) -> &'static str {
    match e {
        Place::Solid => "Solid",
        Place::Complement { .. } => "Complement",
        _ => "later",
    }
}
fn thin_kind(e: &ThinKind) -> &'static str {
    match e {
        ThinKind::Wall => "Wall",
        ThinKind::Gap => "Gap",
        _ => "later",
    }
}
fn check(e: &Check) -> &'static str {
    match e {
        Check::Same(i) => {
            assert!(i.euler <= i.solid + i.complement);
            "Same"
        }
        Check::Changed { coarse, fine } => {
            assert_ne!(
                (coarse.euler, coarse.solid, coarse.complement),
                (fine.euler, fine.solid, fine.complement)
            );
            "Changed"
        }
        Check::Unchecked => "Unchecked",
        _ => "later",
    }
}
/// A tetrahedron, its triangles facing out.
fn tetrahedron() -> Mesh {
    let vertices = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    Mesh::new(vertices, vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]])
}

#[test]
fn every_pentola_enum_that_may_grow_is_matched_with_a_wildcard() {
    assert_eq!(analysis_error(&AnalysisError::TooLarge), "TooLarge");
    assert_eq!(connectivity(Connectivity::Six), "Six");
    assert_eq!(report_error(&ReportError::Transform), "Transform");
    assert_eq!(sdf_error(&SdfError::Band), "Band");
    assert_eq!(sdf_error(&SdfError::Values), "Values");
    assert_eq!(entry_error(&EntryError::Sdf(SdfError::Band)), "Sdf");
    assert_eq!(thin_kind(&ThinKind::Gap), "Gap");
    assert_eq!(check(&Check::Unchecked), "Unchecked");
    let mesh = tetrahedron().with_unit(Some("mm".to_owned()));
    let c = convert(&mesh, &Options::new(0.25)).unwrap();
    let r = report(&mesh, &c, &[("inside".to_owned(), [0.2, 0.2, 0.2])]).unwrap();
    assert_eq!(reference(&r.reference), "Closed");
    assert_eq!(place(&r.regions[0].place), "Solid");
}

#[test]
fn every_report_struct_is_read_by_its_fields() {
    let mesh = tetrahedron().with_unit(Some("mm".to_owned()));
    let c = convert(&mesh, &Options::new(0.25)).unwrap();
    let r = report(&mesh, &c, &[("inside".to_owned(), [0.2, 0.2, 0.2])]).unwrap();
    assert_eq!((r.solid.components, r.euler, r.regions[0].name.as_str()), (1, 1, "inside"));
    assert!(r.located);
    for t in &r.thin {
        assert!(t.least < 0.5 && t.points > 0 && t.lo[0] <= t.hi[0], "{:?}", t.kind);
        assert_ne!(check(&t.check), "later");
    }
    let surface = Surface::of(&mesh).unwrap();
    assert_eq!((surface.vertices, surface.edges, surface.faces, surface.open_edges), (4, 6, 4, 0));
}

#[test]
fn every_struct_a_user_builds_is_built_by_its_constructor_and_set_by_assignment() {
    let mut m = Morphology::new(Connectivity::Six, 2);
    m.steps = 3;
    m.connectivity = Connectivity::TwentySix;
    assert_eq!((m.connectivity, m.steps), (Connectivity::TwentySix, 3));
    let changed = m.with_connectivity(Connectivity::Six).with_steps(1);
    assert_eq!((changed.connectivity, changed.steps), (Connectivity::Six, 1));
}
