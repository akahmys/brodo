/// In a build without the OBJ reader, as `--no-default-features --features stl` makes,
/// bytes told to be OBJ are refused as `NotBuilt`, and STL's still read.
#[cfg(all(feature = "stl", not(feature = "obj")))]
#[test]
fn a_format_left_out_of_the_build_is_refused() {
    use super::*;
    let limits = Limits::new(16, 16, 1 << 10);
    let obj = from_bytes(b"v 0 0 0\n", &limits);
    assert!(matches!(obj, Err(ReadError::NotBuilt(Format::Obj))), "{obj:?}");
    assert!(from_bytes(b"solid\nendsolid\n", &limits).is_ok());
}
