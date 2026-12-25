//! Two SDFs held to one another, leaf by leaf and tile by tile.

use pentola::sdf::Sdf;

/// Asserts that `a` and `b` have the same leaves, tiles and metadata, their values bit for
/// bit.
pub fn same(a: &Sdf, b: &Sdf) -> Result<(), Box<dyn std::error::Error>> {
    let (s, t) = (a.grid().topology(), b.grid().topology());
    assert_eq!((s.leaf_count(), s.tile_count()), (t.leaf_count(), t.tile_count()));
    for (m, n) in s.leaf_numbers().zip(t.leaf_numbers()) {
        assert_eq!(s.leaf_origin(m)?, t.leaf_origin(n)?);
        let bits = |v: &[f32]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(a.grid().field().leaf(s, m)?), bits(b.grid().field().leaf(t, n)?));
    }
    for (m, n) in s.tile_numbers().zip(t.tile_numbers()) {
        assert_eq!(s.tile(m)?, t.tile(n)?);
    }
    assert_eq!(a.meta(), b.meta());
    Ok(())
}
