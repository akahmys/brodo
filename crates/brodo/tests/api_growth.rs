//! The types that may grow (ADR-0035), brodo's: code written as a user outside the crate
//! writes it, against every type that may grow. Each `match` names every variant there is
//! and ends in a wildcard arm: a `#[non_exhaustive]` enum requires that arm, and an enum
//! without the attribute makes it unreachable, which the gate's lints deny, so a type
//! losing the attribute fails the gate. Each struct a user builds is built by its
//! constructor and set by assignment, which a field added later leaves working.

#[cfg(feature = "archive")]
use brodo::archive::Encoding;
use brodo::error::GridError;
#[cfg(feature = "slice-png")]
use brodo::error::SliceError;
#[cfg(feature = "vdb")]
use brodo::error::VdbError;
#[cfg(feature = "vtk")]
use brodo::error::VtkError;
use brodo::error::{
    CacheError, FieldError, FormatError, FreezeError, HermiteError, LevelsError, MetaError, Rule,
    TreeError,
};
use brodo::field::{AnyField, ValueType};
use brodo::gather::GhostWidth;
use brodo::kind::FileKind;
use brodo::meta::GridMeta;
#[cfg(feature = "slice-png")]
use brodo::slice::{Axis, ColorMap, Image, Slice};

fn tree_error(e: &TreeError) -> &'static str {
    match e {
        TreeError::NotATile(..) => "NotATile",
        TreeError::InTile { .. } => "InTile",
        TreeError::Occupied { .. } => "Occupied",
        TreeError::ArenaFull(..) => "ArenaFull",
        TreeError::UnknownLeaf(..) => "UnknownLeaf",
        TreeError::UnknownTile(..) => "UnknownTile",
        TreeError::TooManyTiles => "TooManyTiles",
        TreeError::TooManyParts => "TooManyParts",
        TreeError::NotMergeable { .. } => "NotMergeable",
        TreeError::HoldsEmpty { .. } => "HoldsEmpty",
        TreeError::MergeUnsupported(..) => "MergeUnsupported",
        _ => "later",
    }
}

fn field_error(e: &FieldError) -> &'static str {
    match e {
        FieldError::StaleField => "StaleField",
        FieldError::UnknownLeaf(..) => "UnknownLeaf",
        FieldError::UnknownTile(..) => "UnknownTile",
        FieldError::MergeRefused(..) => "MergeRefused",
        FieldError::NotALeaf { .. } => "NotALeaf",
        _ => "later",
    }
}

fn freeze_error(e: &FreezeError) -> &'static str {
    match e {
        FreezeError::Field(..) => "Field",
        FreezeError::Tree(..) => "Tree",
        FreezeError::TooLarge => "TooLarge",
        _ => "later",
    }
}

fn format_error(e: &FormatError) -> &'static str {
    match e {
        FormatError::Misaligned => "Misaligned",
        FormatError::Truncated(..) => "Truncated",
        FormatError::BadMagic(..) => "BadMagic",
        FormatError::UnsupportedVersion(..) => "UnsupportedVersion",
        FormatError::UnknownValueType(..) => "UnknownValueType",
        FormatError::WrongValueType { .. } => "WrongValueType",
        FormatError::Inconsistent(..) => "Inconsistent",
        FormatError::OtherTopology => "OtherTopology",
        FormatError::OutsideRegion => "OutsideRegion",
        _ => "later",
    }
}

fn meta_error(e: &MetaError) -> &'static str {
    match e {
        MetaError::EmptyUnit => "EmptyUnit",
        MetaError::BadVoxelSize => "BadVoxelSize",
        MetaError::BadTransform => "BadTransform",
        _ => "later",
    }
}

fn cache_error(e: &CacheError) -> &'static str {
    match e {
        CacheError::Io(..) => "Io",
        CacheError::Freeze(..) => "Freeze",
        CacheError::Meta(..) => "Meta",
        CacheError::Tree(..) => "Tree",
        CacheError::BadMagic(..) => "BadMagic",
        CacheError::UnsupportedVersion(..) => "UnsupportedVersion",
        CacheError::Truncated(..) => "Truncated",
        CacheError::Inconsistent(..) => "Inconsistent",
        CacheError::BadText(..) => "BadText",
        CacheError::Grid { .. } => "Grid",
        CacheError::NoGrid(..) => "NoGrid",
        CacheError::TooLarge => "TooLarge",
        CacheError::ThawTooLarge { .. } => "ThawTooLarge",
        CacheError::ReservedKey(..) => "ReservedKey",
        CacheError::FileTooLarge { .. } => "FileTooLarge",
        #[cfg(feature = "archive")]
        CacheError::Decompress { .. } => "Decompress",
        #[cfg(feature = "archive")]
        CacheError::Chunks(..) => "Chunks",
        #[cfg(feature = "archive")]
        CacheError::BytesDecompress { .. } => "BytesDecompress",
        #[cfg(feature = "archive")]
        CacheError::BytesChunks(..) => "BytesChunks",
        #[cfg(feature = "archive")]
        CacheError::UnknownEncoding(..) => "UnknownEncoding",
        #[cfg(feature = "archive")]
        CacheError::NotQuantised { .. } => "NotQuantised",
        #[cfg(feature = "archive")]
        CacheError::Unrepresentable(..) => "Unrepresentable",
        _ => "later",
    }
}

fn rule(e: &Rule) -> &'static str {
    match e {
        Rule::Sign => "Sign",
        Rule::NoCrossing => "NoCrossing",
        Rule::Fraction => "Fraction",
        Rule::NormalLength => "NormalLength",
        Rule::NormalInward => "NormalInward",
        Rule::UnnamedGroup => "UnnamedGroup",
        Rule::Owner => "Owner",
        Rule::Shared => "Shared",
        Rule::Refined => "Refined",
        _ => "later",
    }
}

fn hermite_error(e: &HermiteError) -> &'static str {
    match e {
        HermiteError::Field(..) => "Field",
        HermiteError::Tree(..) => "Tree",
        HermiteError::Cache(..) => "Cache",
        HermiteError::Format(..) => "Format",
        HermiteError::Violation { .. } => "Violation",
        HermiteError::OtherTopology(..) => "OtherTopology",
        HermiteError::Missing(..) => "Missing",
        HermiteError::Twice(..) => "Twice",
        HermiteError::UnknownField(..) => "UnknownField",
        HermiteError::UnsupportedVersion(..) => "UnsupportedVersion",
        HermiteError::BadGroupName(..) => "BadGroupName",
        HermiteError::BadGroupKey(..) => "BadGroupKey",
        HermiteError::ReservedKey(..) => "ReservedKey",
        HermiteError::ClaimsSdf => "ClaimsSdf",
        HermiteError::Levels(..) => "Levels",
        HermiteError::OnLevel { .. } => "OnLevel",
        HermiteError::Build(..) => "Build",
        _ => "later",
    }
}

fn levels_error(e: &LevelsError) -> &'static str {
    match e {
        LevelsError::Tree(..) => "Tree",
        LevelsError::Cache(..) => "Cache",
        LevelsError::Format(..) => "Format",
        LevelsError::Field(..) => "Field",
        LevelsError::FieldCount { .. } => "FieldCount",
        LevelsError::NoLevels => "NoLevels",
        LevelsError::UnknownLevel(..) => "UnknownLevel",
        LevelsError::UnknownOctant(..) => "UnknownOctant",
        LevelsError::MaskCount => "MaskCount",
        LevelsError::Tile(..) => "Tile",
        LevelsError::Unmarked { .. } => "Unmarked",
        LevelsError::OutOfRange { .. } => "OutOfRange",
        LevelsError::NotFull { .. } => "NotFull",
        LevelsError::NotALeaf { .. } => "NotALeaf",
        LevelsError::StillRefined { .. } => "StillRefined",
        LevelsError::Missing(..) => "Missing",
        LevelsError::TwoMasks => "TwoMasks",
        LevelsError::UnsupportedVersion(..) => "UnsupportedVersion",
        LevelsError::BadKey(..) => "BadKey",
        LevelsError::ReservedKey(..) => "ReservedKey",
        LevelsError::OtherTopology(..) => "OtherTopology",
        LevelsError::Spacing(..) => "Spacing",
        _ => "later",
    }
}

#[cfg(feature = "slice-png")]
fn slice_error(e: &SliceError) -> &'static str {
    match e {
        SliceError::Field(..) => "Field",
        SliceError::EmptyRange => "EmptyRange",
        SliceError::TooLarge => "TooLarge",
        SliceError::BadColorMap(..) => "BadColorMap",
        SliceError::Encode(..) => "Encode",
        SliceError::Io(..) => "Io",
        _ => "later",
    }
}

#[cfg(feature = "vtk")]
fn vtk_error(e: &VtkError) -> &'static str {
    match e {
        VtkError::Field(..) => "Field",
        VtkError::Tree(..) => "Tree",
        VtkError::Name(..) => "Name",
        VtkError::Infinite { .. } => "Infinite",
        VtkError::Inconsistent => "Inconsistent",
        VtkError::Io(..) => "Io",
        _ => "later",
    }
}

fn ghost_width(e: &GhostWidth) -> &'static str {
    match e {
        GhostWidth::One => "One",
        GhostWidth::Two => "Two",
        GhostWidth::Three => "Three",
        _ => "later",
    }
}

fn grid_error(e: &GridError) -> &'static str {
    match e {
        GridError::Tree(..) => "Tree",
        GridError::Field(..) => "Field",
        _ => "later",
    }
}

#[cfg(feature = "archive")]
fn encoding(e: Encoding) -> &'static str {
    match e {
        Encoding::Exact => "Exact",
        Encoding::Binary16 => "Binary16",
        Encoding::EightBit => "EightBit",
        _ => "later",
    }
}

#[cfg(feature = "vdb")]
fn vdb_error(e: &VdbError) -> &'static str {
    match e {
        VdbError::Io(..) => "Io",
        VdbError::Meta(..) => "Meta",
        VdbError::Field(..) => "Field",
        VdbError::Tree(..) => "Tree",
        VdbError::DuplicateName(..) => "DuplicateName",
        VdbError::TooLarge(..) => "TooLarge",
        VdbError::UnsupportedVersion(..) => "UnsupportedVersion",
        VdbError::Unsupported(..) => "Unsupported",
        VdbError::Map(..) => "Map",
        VdbError::Malformed(..) => "Malformed",
        VdbError::FileTooLarge { .. } => "FileTooLarge",
        _ => "later",
    }
}

fn any_field(e: &AnyField) -> &'static str {
    match e {
        AnyField::F32(..) => "F32",
        AnyField::F64(..) => "F64",
        AnyField::U8(..) => "U8",
        AnyField::U32(..) => "U32",
        AnyField::F32x3(..) => "F32x3",
        AnyField::F64x3(..) => "F64x3",
        _ => "later",
    }
}

fn value_type(v: ValueType) -> &'static str {
    match v {
        ValueType::F32 => "F32",
        ValueType::F64 => "F64",
        ValueType::U8 => "U8",
        ValueType::U32 => "U32",
        ValueType::F32x3 => "F32x3",
        ValueType::F64x3 => "F64x3",
        _ => "later",
    }
}

fn file_kind(k: FileKind) -> &'static str {
    match k {
        FileKind::Grid => "Grid",
        FileKind::Cache => "Cache",
        FileKind::Archive => "Archive",
        FileKind::Vdb => "Vdb",
        _ => "later",
    }
}

#[cfg(feature = "slice-png")]
fn color_map(e: &ColorMap) -> &'static str {
    match e {
        ColorMap::Diverging { .. } => "Diverging",
        ColorMap::Sequential { .. } => "Sequential",
        _ => "later",
    }
}

#[test]
fn every_enum_that_may_grow_is_matched_with_a_wildcard() {
    assert_eq!(tree_error(&TreeError::TooManyTiles), "TooManyTiles");
    assert_eq!(field_error(&FieldError::StaleField), "StaleField");
    assert_eq!(freeze_error(&FreezeError::TooLarge), "TooLarge");
    assert_eq!(format_error(&FormatError::Misaligned), "Misaligned");
    let empty_unit = GridMeta::new("g", [1.0; 3], "").unwrap_err();
    assert_eq!(meta_error(&empty_unit), "EmptyUnit");
    let not_a_file = brodo::cache::from_bytes(&[0; 32]).unwrap_err();
    assert_eq!(cache_error(&not_a_file), "BadMagic");
    assert_eq!(rule(&Rule::Owner), "Owner");
    assert_eq!(hermite_error(&HermiteError::Missing("sign")), "Missing");
    assert_eq!(levels_error(&LevelsError::NoLevels), "NoLevels");
    #[cfg(feature = "slice-png")]
    assert_eq!(slice_error(&SliceError::EmptyRange), "EmptyRange");
    #[cfg(feature = "vtk")]
    assert_eq!(vtk_error(&VtkError::Inconsistent), "Inconsistent");
    assert_eq!(ghost_width(&GhostWidth::Two), "Two");
    assert_eq!(grid_error(&GridError::Tree(TreeError::TooManyTiles)), "Tree");
    #[cfg(feature = "slice-png")]
    assert_eq!(color_map(&ColorMap::Diverging { limit: 1.0 }), "Diverging");
    #[cfg(feature = "archive")]
    assert_eq!(encoding(Encoding::default()), "Exact");
    #[cfg(feature = "vdb")]
    assert_eq!(vdb_error(&VdbError::UnsupportedVersion(1)), "UnsupportedVersion");
    let t = brodo::topology::Topology::new();
    assert_eq!(any_field(&AnyField::F32(brodo::field::Field::new(&t, 0.0))), "F32");
    assert_eq!(value_type(ValueType::F64x3), "F64x3");
    assert_eq!(file_kind(FileKind::Vdb), "Vdb");
}

#[test]
fn every_struct_a_user_builds_is_built_by_its_constructor_and_set_by_assignment() {
    let mut meta = GridMeta::new("density", [0.5; 3], "mm").unwrap();
    meta.name = "pressure".to_owned();
    meta.transform[0][3] = 2.0;
    meta.extra.insert("source".to_owned(), "test".to_owned());
    assert!(meta.check().is_ok());
    assert_eq!((meta.name.as_str(), meta.voxel_size[1]), ("pressure", 0.5));
    #[cfg(feature = "slice-png")]
    {
        let mut slice = Slice::new(Axis::Z, 0, [0, 0], [7, 7]);
        slice.position = 3;
        assert_eq!((slice.position, slice.max), (3, [7, 7]));
        let image = Image::new(1, 1, vec![0, 0, 0, 255]);
        assert_eq!((image.width, image.height, image.rgba.len()), (1, 1, 4));
    }
    let mut limits = brodo::Limits::new(1 << 20);
    limits.bytes = 1 << 21;
    assert_eq!((limits.bytes, limits.clone().with_bytes(7).bytes), (1 << 21, 7));
    assert_eq!(brodo::cache::WriteOptions::new(), brodo::cache::WriteOptions::default());
    let mut crossing = brodo::hermite::Crossing::new(0.25, [1.0, 0.0, 0.0], 0);
    crossing.fraction = 0.5;
    crossing.group = 2;
    assert_eq!((crossing.fraction, crossing.normal[0], crossing.group), (0.5, 1.0, 2));
    #[cfg(feature = "archive")]
    {
        let mut entry = brodo::archive::EntryOptions::new(Encoding::Binary16);
        entry.encoding = Encoding::Exact;
        assert_eq!(entry, brodo::archive::EntryOptions::default());
        assert_eq!(entry.with_encoding(Encoding::EightBit).encoding, Encoding::EightBit);
        assert_eq!(brodo::archive::WriteOptions::new(), brodo::archive::WriteOptions::default());
    }
    #[cfg(feature = "vdb")]
    {
        let mut options = brodo::vdb::Options::new("mm", limits);
        options.unit = "m".to_owned();
        options.name = Some("density".to_owned());
        let named = options.clone().with_name("pressure").with_unit("cm");
        assert_eq!((named.name.as_deref(), named.unit.as_str()), (Some("pressure"), "cm"));
        assert_eq!(options.with_limits(brodo::Limits::new(1)).limits.bytes, 1);
    }
}

/// A value type of a user's own, two `u16`, as `spikes/value/` used one: it derives nothing
/// of zerocopy's, which brodo's API does not name (ADR-0029's amendment of 2026-12-14).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Material {
    id: u16,
    flags: u16,
}

impl brodo::field::Value for Material {
    fn same_bits(&self, other: &Self) -> bool {
        self == other
    }
}

#[test]
fn a_value_type_of_a_users_own_serves_in_memory() {
    // `Value` is open: a field of it is made, updated in parallel and labelled; only a
    // `Stored` type, brodo's, goes into a frozen grid or a file (ADR-0029).
    let empty = brodo::topology::Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    e.activate([16, 0, 0]).unwrap();
    let (t, _) = e.commit().unwrap();
    let mut f = brodo::field::Field::new(&t, Material { id: 0, flags: 0 });
    brodo::parallel::par_update(&t, &mut f, |n, values| {
        let id = u16::try_from(n.get()).unwrap() + 1;
        values.fill(Material { id, flags: 1 });
        Ok::<(), FieldError>(())
    })
    .unwrap();
    assert_eq!(f.value_at(&t, [17, 1, 1]).unwrap(), Material { id: 2, flags: 1 });
}
