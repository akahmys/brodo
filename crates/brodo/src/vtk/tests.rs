use super::*;

#[test]
fn a_field_of_another_topology_is_refused_on_an_empty_one() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let other = e.commit().unwrap().0;
    let f = Field::new(&other, 0.0_f32);
    let got = to_bytes(&empty, &f, "f");
    assert!(matches!(got, Err(VtkError::Field(crate::error::FieldError::StaleField))), "{got:?}");
}
use crate::tree::TileLevel;

/// One tile of edge 8 at the given origin, holding `value`, on a background of zero.
fn one_tile<T: VtkValue + Default>(origin: Coord, value: T) -> (Topology, Field<T>) {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.add_tile(TileLevel::Lower, origin).unwrap();
    let (t, _) = e.commit().unwrap();
    let mut f = Field::new(&t, T::default());
    let n = t.tile_numbers().next().unwrap();
    f.set_tile(&t, n, value).unwrap();
    (t, f)
}

fn text<T: VtkValue>(t: &Topology, f: &Field<T>) -> String {
    String::from_utf8(to_bytes(t, f, "d").unwrap()).unwrap()
}

#[test]
fn a_tile_is_one_voxel_cell_of_its_size() {
    let (t, f) = one_tile([8, -16, 0], 2.5_f32);
    let want = r#"<?xml version="1.0"?>
<VTKFile type="UnstructuredGrid" version="0.1" byte_order="LittleEndian">
<UnstructuredGrid>
<Piece NumberOfPoints="8" NumberOfCells="1">
<CellData Scalars="d">
<DataArray type="Float32" Name="d" format="ascii">
2.5
</DataArray>
</CellData>
<Points>
<DataArray type="Float64" NumberOfComponents="3" format="ascii">
8 -16 0
16 -16 0
8 -8 0
16 -8 0
8 -16 8
16 -16 8
8 -8 8
16 -8 8
</DataArray>
</Points>
<Cells>
<DataArray type="Int64" Name="connectivity" format="ascii">
0 1 2 3 4 5 6 7
</DataArray>
<DataArray type="Int64" Name="offsets" format="ascii">
8
</DataArray>
<DataArray type="UInt8" Name="types" format="ascii">
11
</DataArray>
</Cells>
</Piece>
</UnstructuredGrid>
</VTKFile>
"#;
    assert_eq!(text(&t, &f), want);
}

#[test]
fn a_vector_is_three_components_named_as_vectors() {
    let (t, f) = one_tile([8, -16, 0], [0.5_f64, -0.0025, f64::NAN]);
    let s = text(&t, &f);
    let want = r#"<CellData Vectors="d">
<DataArray type="Float64" Name="d" NumberOfComponents="3" format="ascii">
0.5 -0.0025 NaN
</DataArray>
</CellData>"#;
    assert!(s.contains(want), "{s}");
    let (t, f) = one_tile([0, 0, 0], [1.25_f32, -2.0, 3.5]);
    assert!(text(&t, &f).contains("format=\"ascii\">\n1.25 -2 3.5\n</DataArray>"));
    for v in [[0.0, f32::NEG_INFINITY, 0.0], [0.0, 0.0, f32::INFINITY]] {
        let (t, f) = one_tile([0, 8, 0], v);
        let got = to_bytes(&t, &f, "d");
        assert!(matches!(got, Err(VtkError::Infinite { origin: [0, 8, 0] })), "{got:?}");
    }
    let (t, f) = one_tile([0, 8, 0], [1.0_f64, f64::INFINITY, 0.0]);
    let got = to_bytes(&t, &f, "d");
    assert!(matches!(got, Err(VtkError::Infinite { origin: [0, 8, 0] })), "{got:?}");
}

#[test]
fn integers_are_written_as_they_are() {
    let (t, f) = one_tile([0, 0, 0], 200_u8);
    assert!(text(&t, &f).contains("format=\"ascii\">\n200\n</DataArray>"));
    let (t, f) = one_tile([0, 0, 0], 4_000_000_000_u32);
    assert!(text(&t, &f).contains("format=\"ascii\">\n4000000000\n</DataArray>"));
}

#[test]
fn two_tiles_side_by_side_share_four_points() {
    let empty = Topology::new();
    let mut e = empty.edit();
    e.add_tile(TileLevel::Lower, [0, 0, 0]).unwrap();
    e.add_tile(TileLevel::Lower, [8, 0, 0]).unwrap();
    let (t, _) = e.commit().unwrap();
    let s = text(&t, &Field::new(&t, 1_u8));
    assert!(s.contains(r#"<Piece NumberOfPoints="12" NumberOfCells="2">"#), "{s}");
    assert!(s.contains(r#"<DataArray type="UInt8" Name="d" format="ascii">"#), "{s}");
}

#[test]
fn an_empty_grid_has_no_cell() {
    let t = Topology::new();
    let s = text(&t, &Field::new(&t, 0.0_f64));
    assert!(s.contains(r#"<Piece NumberOfPoints="0" NumberOfCells="0">"#), "{s}");
}

#[test]
fn a_nan_is_written_as_nan() {
    let (t, f) = one_tile([0, 0, 0], -f64::NAN);
    assert!(text(&t, &f).contains("format=\"ascii\">\nNaN\n</DataArray>"));
}

#[test]
fn an_infinity_is_refused_before_anything_is_written() {
    for value in [f32::INFINITY, f32::NEG_INFINITY] {
        let (t, f) = one_tile([0, 8, 0], value);
        let got = to_bytes(&t, &f, "d");
        assert!(matches!(got, Err(VtkError::Infinite { origin: [0, 8, 0] })), "{got:?}");
    }
    let empty = Topology::new();
    let mut e = empty.edit();
    e.activate([0, 0, 0]).unwrap();
    let (t, _) = e.commit().unwrap();
    let mut f = Field::new(&t, 0.0_f64);
    let n = t.leaf_numbers().next().unwrap();
    f.leaf_mut(&t, n).unwrap()[8 + 64] = f64::INFINITY;
    let got = to_bytes(&t, &f, "d");
    assert!(matches!(got, Err(VtkError::Infinite { origin: [0, 1, 1] })), "{got:?}");
}

#[test]
fn a_name_needing_escapes_or_empty_is_refused() {
    let (t, f) = one_tile([0, 0, 0], 1_u32);
    for name in ["", "a<b", "a&b", "a\"b", "a'b", "tab\t", "é"] {
        let got = to_bytes(&t, &f, name);
        assert!(matches!(got, Err(VtkError::Name(ref n)) if n == name), "{name:?}: {got:?}");
    }
    assert!(to_bytes(&t, &f, "signed distance_2").is_ok());
}
