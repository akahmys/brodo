//! Reference tier (TESTING.md §1) for `pentola::csg` (ARCHITECTURE.md §8.4, ADR-0064):
//! values and topology worked out by hand, blends and bevels at points whose value is known,
//! two spheres against the volumes of their union, lens and difference, and every refusal
//! at its range's ends.

#[path = "../../colino/tests/common/mod.rs"]
mod common;
mod meshes;
mod sdfs;

use brodo::grid::Grid;
use brodo::topology::Location;
use brodo::tree::{Coord, TileLevel};
use colino::convert::{Options as Convert, convert};
use common::{sphere, torus};
use meshes::volume;
use pentola::contour::surface_nets;
use pentola::csg::{Options, difference, intersection, union};
use pentola::error::SdfError;
use pentola::sdf::Sdf;
use pentola::surface::Surface;
use sdfs::{Result, grid, meta};

const LOWER: TileLevel = TileLevel::Lower;

/// An SDF of voxel size 1 on `g`, its band `g`'s background.
fn sdf(g: Grid<f32>) -> Sdf {
    Sdf::from_parts(g, meta(1.0, [0.0; 3])).unwrap()
}

/// The value at voxel `v`, as bits so that a zero's sign counts.
fn at(s: &Sdf, v: Coord) -> u32 {
    s.grid().value_at(v).unwrap().to_bits()
}

/// A grid of band 3 whose one leaf, at the origin, holds `value` throughout.
fn constant(value: f32) -> Result<Sdf> {
    let mut g = grid(3.0, &[[0, 0, 0]], &[], &[])?;
    let Location::Leaf(n) = g.topology().locate([0, 0, 0]) else { panic!("no leaf") };
    g.leaf_mut(n)?.fill(value);
    Ok(sdf(g))
}

/// Each hard Boolean's value, worked out by hand at two voxels of one leaf (TESTING.md T8):
/// the smaller, the larger of the first and the second negated, and the larger.
#[test]
fn hard_values_are_the_smaller_and_the_larger() -> Result {
    let a = || -> Result<Sdf> {
        Ok(sdf(grid(1.0, &[[0, 0, 0]], &[], &[([1, 1, 1], -1.0), ([2, 2, 2], 0.5)])?))
    };
    let b = sdf(grid(1.0, &[[0, 0, 0]], &[], &[([1, 1, 1], 0.25), ([2, 2, 2], -0.75)])?);
    let hard = Options::new();
    let bits = |x: f32| x.to_bits();
    let u = union(a()?, &b, &hard)?;
    assert_eq!(
        [at(&u, [1, 1, 1]), at(&u, [2, 2, 2]), at(&u, [5, 5, 5])],
        [-1.0, -0.75, 1.0].map(bits)
    );
    let d = difference(a()?, &b, &hard)?;
    assert_eq!(
        [at(&d, [1, 1, 1]), at(&d, [2, 2, 2]), at(&d, [5, 5, 5])],
        [-0.25, 0.75, 1.0].map(bits)
    );
    let i = intersection(a()?, &b, &hard)?;
    assert_eq!(
        [at(&i, [1, 1, 1]), at(&i, [2, 2, 2]), at(&i, [5, 5, 5])],
        [0.25, 0.5, 1.0].map(bits)
    );
    Ok(())
}

/// Each Boolean's topology, worked out by hand: `a` leaves at 0 and 40 and tiles at 8 and
/// 24, `b` a tile at 0 and a leaf at 8. The union splits `a`'s tile at 8 and keeps the
/// rest; the difference splits it too, and leaves 24 and 40, which `b` does not reach; the
/// intersection splits it, keeps the leaf at 0 inside `b`'s tile, and leaves 24 and 40 to
/// the background.
#[test]
fn each_boolean_edits_the_topology_as_worked_out() -> Result {
    let a = || -> Result<Sdf> {
        Ok(sdf(grid(
            1.0,
            &[[0, 0, 0], [40, 0, 0]],
            &[(LOWER, [8, 0, 0]), (LOWER, [24, 0, 0])],
            &[],
        )?))
    };
    let b = sdf(grid(1.0, &[[8, 0, 0]], &[(LOWER, [0, 0, 0])], &[([9, 1, 1], -0.5)])?);
    let counts = |s: &Sdf| (s.grid().topology().leaf_count(), s.grid().topology().tile_count());
    let hard = Options::new();
    let u = union(a()?, &b, &hard)?;
    assert_eq!(counts(&u), (3, 1));
    assert_eq!(
        [at(&u, [0, 0, 0]), at(&u, [9, 1, 1]), at(&u, [24, 0, 0])],
        [-1.0_f32; 3].map(f32::to_bits)
    );
    let d = difference(a()?, &b, &hard)?;
    assert_eq!(counts(&d), (3, 1));
    assert_eq!(
        [at(&d, [0, 0, 0]), at(&d, [9, 1, 1]), at(&d, [10, 1, 1])],
        [1.0, 0.5, -1.0_f32].map(f32::to_bits)
    );
    let i = intersection(a()?, &b, &hard)?;
    assert_eq!(counts(&i), (2, 0));
    assert_eq!(
        [at(&i, [0, 0, 0]), at(&i, [9, 1, 1]), at(&i, [24, 0, 0])],
        [1.0, -0.5, 1.0_f32].map(f32::to_bits)
    );
    Ok(())
}

/// Blends and bevels at values whose result is known: the round union of 0 and 0 by r = 1
/// is 1 − √2, of 0.5 and 3 the smaller, 0.5, the second past the radius; the round
/// difference of 0 and 0 is √2 − 1 and the intersection √2 − 1 too; the symmetric bevel
/// of c = 1 at 0 and 0 is −1/√2; and a blend is clamped to the band.
#[test]
fn blends_and_bevels_give_their_known_values() -> Result {
    let s2 = 2.0_f64.sqrt();
    let value = |a: f32,
                 b: f32,
                 f: &dyn Fn(Sdf, &Sdf) -> std::result::Result<Sdf, SdfError>|
     -> Result<u32> { Ok(at(&f(constant(a)?, &constant(b)?)?, [3, 3, 3])) };
    let f32_of = |x: f64| -> u32 {
        #[expect(clippy::cast_possible_truncation, reason = "the stored f32")]
        let x = x as f32;
        x.to_bits()
    };
    let round = Options::new().with_round(1.0);
    assert_eq!(value(0.0, 0.0, &|a, b| union(a, b, &round))?, f32_of(1.0 - s2));
    assert_eq!(value(0.5, 3.0, &|a, b| union(a, b, &round))?, 0.5_f32.to_bits());
    assert_eq!(value(0.0, 0.0, &|a, b| difference(a, b, &round))?, f32_of(s2 - 1.0));
    assert_eq!(value(0.0, 0.0, &|a, b| intersection(a, b, &round))?, f32_of(s2 - 1.0));
    let bevel = Options::new().with_bevel(1.0, 1.0);
    assert_eq!(value(0.0, 0.0, &|a, b| union(a, b, &bevel))?, f32_of(-1.0 / s2));
    assert_eq!(value(2.0, 2.0, &|a, b| union(a, b, &bevel))?, 2.0_f32.to_bits());
    let wide = Options::new().with_round(3.0);
    assert_eq!(value(-3.0, -3.0, &|a, b| union(a, b, &wide))?, (-3.0_f32).to_bits(), "clamped");
    // Values unlike under a swap and a sign: the round difference is −round(−a, b) and the
    // intersection −round(−a, −b), round(a, b) = max(r, min(a, b)) − |(max(r − a, 0),
    // max(r − b, 0))|; the bevel of c1 = 1 and c2 = 2 is (c1·a + c2·b − c1·c2) / √(c1² + c2²).
    let r = |a: f64, b: f64| 1.0_f64.max(a.min(b)) - (1.0 - a).max(0.0).hypot((1.0 - b).max(0.0));
    let (a, b) = (0.25, -0.5);
    #[expect(clippy::cast_possible_truncation, reason = "the stored f32 of a quarter and a half")]
    let (fa, fb) = (a as f32, b as f32);
    assert_eq!(value(fa, fb, &|x, y| difference(x, y, &round))?, f32_of(-r(-a, b)));
    assert_eq!(value(fa, fb, &|x, y| intersection(x, y, &round))?, f32_of(-r(-a, -b)));
    let skew = Options::new().with_bevel(1.0, 2.0);
    let (a, b) = (0.5, 0.25);
    let plane = (a + 2.0 * b - 2.0) / 5.0_f64.sqrt();
    assert_eq!(value(0.5, 0.25, &|x, y| union(x, y, &skew))?, f32_of(plane));
    Ok(())
}

/// A hard Boolean gives the smaller or larger value as it is, unclamped, where values beyond
/// the band are given (ARCHITECTURE.md §8.4: only a blend's value is clamped).
#[test]
fn a_hard_boolean_keeps_values_beyond_the_band() -> Result {
    let hard = Options::new();
    let value = |a: f32,
                 b: f32,
                 f: &dyn Fn(Sdf, &Sdf, &Options) -> std::result::Result<Sdf, SdfError>|
     -> Result<u32> { Ok(at(&f(constant(a)?, &constant(b)?, &hard)?, [3, 3, 3])) };
    assert_eq!(value(5.0, 4.0, &union)?, 4.0_f32.to_bits());
    assert_eq!(value(5.0, -4.0, &difference)?, 5.0_f32.to_bits());
    assert_eq!(value(5.0, 4.0, &intersection)?, 5.0_f32.to_bits());
    Ok(())
}

/// Two spheres of radius 4, 4 apart, converted at h = 0.25 and joined: their union, lens
/// and difference are closed surfaces of one piece whose volumes are the formulas' within
/// 3 % (0.9 %, 1.9 % and 1.0 % under, the facets of the spheres' meshes among the cause,
/// 2026-12-09), and the round union holds more than the hard one. A torus kept in a ball
/// around it keeps its tunnel and its mesh's volume within 2 %.
#[test]
fn two_spheres_join_to_the_volumes_of_their_formulas() -> Result {
    let (r, d) = (4.0, 4.0);
    let ball = |x: f64| -> Result<Sdf> {
        let m = sphere(4, r, [x + 0.1, 0.2, 0.3]).with_unit(Some("mm".to_owned()));
        Ok(Sdf::from_converted(convert(&m, &Convert::new(0.25))?)?)
    };
    let pi = std::f64::consts::PI;
    let one = 4.0 / 3.0 * pi * r * r * r;
    let lens = pi * (4.0 * r + d) * (2.0 * r - d).powi(2) / 12.0;
    let hard = Options::new();
    let cases = [
        (union(ball(0.0)?, &ball(d)?, &hard)?, 2.0 * one - lens),
        (intersection(ball(0.0)?, &ball(d)?, &hard)?, lens),
        (difference(ball(0.0)?, &ball(d)?, &hard)?, one - lens),
    ];
    let mut volumes = Vec::new();
    for (joined, want) in &cases {
        let m = surface_nets(joined)?;
        let s = Surface::of(&m)?;
        let chi = i64::try_from(s.vertices)? - i64::try_from(s.edges)? + i64::try_from(s.faces)?;
        assert_eq!((chi, s.open_edges, s.misoriented_edges), (2, 0, 0));
        let got = volume(&m);
        assert!((got - want).abs() < 0.03 * want, "{got} for {want}");
        volumes.push(got);
    }
    let round = union(ball(0.0)?, &ball(d)?, &Options::new().with_round(0.5))?;
    assert!(volume(&surface_nets(&round)?) > volumes[0]);
    // The torus reaches 5.5 from its centre; the ball holds it with 2.5 to spare.
    let ring = torus(4.0, 1.5, 48).with_unit(Some("mm".to_owned()));
    let big = sphere(4, 8.0, [0.1, 0.2, 0.3]).with_unit(Some("mm".to_owned()));
    let convert_at = |m: &colino::mesh::Mesh| -> Result<Sdf> {
        Ok(Sdf::from_converted(convert(m, &Convert::new(0.25))?)?)
    };
    let kept = surface_nets(&intersection(convert_at(&ring)?, &convert_at(&big)?, &hard)?)?;
    let s = Surface::of(&kept)?;
    let chi = i64::try_from(s.vertices)? - i64::try_from(s.edges)? + i64::try_from(s.faces)?;
    assert_eq!((chi, s.open_edges), (0, 0));
    assert!((volume(&kept) - volume(&ring)).abs() < 0.02 * volume(&ring));
    Ok(())
}

/// Every refusal, each at its range's end: a join's length finite and positive; one lattice,
/// unit and band; a reach up to the band, the bevel's (1 + 1/√2)·c; tiles up to an upper
/// node's, a root's refused, and an upper's split and joined as its leaf-sized tiles.
#[test]
fn each_refusal_holds_at_its_ends() -> Result {
    let a = || constant(-1.0);
    let b = constant(1.0)?;
    for r in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let o = Options::new().with_round(r);
        assert!(matches!(union(a()?, &b, &o), Err(SdfError::BadOption(_))), "{r}");
        let o = Options::new().with_bevel(1.0, r);
        assert!(matches!(union(a()?, &b, &o), Err(SdfError::BadOption(_))), "{r}");
    }
    assert!(union(a()?, &b, &Options::new().with_round(f64::MIN_POSITIVE)).is_ok());
    // Band 3: a round reaches its radius, a symmetric bevel (1 + 1/√2)·c.
    assert!(union(a()?, &b, &Options::new().with_round(3.0)).is_ok());
    let past = Options::new().with_round(3.0_f64.next_up());
    assert_eq!(union(a()?, &b, &past).map(|_| ()), Err(SdfError::NarrowBand));
    let c = 3.0 / (1.0 + 1.0 / 2.0_f64.sqrt());
    assert!(union(a()?, &b, &Options::new().with_bevel(c * 0.999, c * 0.999)).is_ok());
    let far = Options::new().with_bevel(c * 1.001, c * 1.001);
    assert_eq!(union(a()?, &b, &far).map(|_| ()), Err(SdfError::NarrowBand));
    let apart = |g: Grid<f32>, m: brodo::meta::GridMeta| -> Result<Option<SdfError>> {
        Ok(union(a()?, &Sdf::from_parts(g, m)?, &Options::new()).err())
    };
    let leaf = || grid(3.0, &[[0, 0, 0]], &[], &[]);
    assert_eq!(apart(leaf()?, meta(1.0, [0.0; 3]))?, None);
    assert_eq!(apart(leaf()?, meta(0.5, [0.0; 3]))?, Some(SdfError::Apart));
    assert_eq!(apart(leaf()?, meta(1.0, [0.0, 0.0, 0.5]))?, Some(SdfError::Apart));
    let mut inches = meta(1.0, [0.0; 3]);
    inches.unit = "in".to_owned();
    assert_eq!(apart(leaf()?, inches)?, Some(SdfError::Apart));
    assert_eq!(
        apart(grid(2.0, &[[0, 0, 0]], &[], &[])?, meta(1.0, [0.0; 3]))?,
        Some(SdfError::Apart)
    );
    let root = sdf(grid(3.0, &[], &[(TileLevel::Root, [0, 0, 0])], &[])?);
    assert_eq!(
        union(a()?, &root, &Options::new()).map(|_| ()),
        Err(SdfError::UnsupportedTile([0, 0, 0]))
    );
    assert_eq!(
        union(root, &b, &Options::new()).map(|_| ()),
        Err(SdfError::UnsupportedTile([0, 0, 0]))
    );
    // An upper tile, 128 voxels on a side, less a leaf of b with one voxel inside.
    let upper = sdf(grid(1.0, &[], &[(TileLevel::Upper, [0, 0, 0])], &[])?);
    let hole = sdf(grid(1.0, &[[8, 0, 0]], &[], &[([9, 1, 1], -0.5)])?);
    let d = difference(upper, &hole, &Options::new())?;
    let values = [[9, 1, 1], [10, 1, 1], [127, 127, 127], [128, 0, 0]].map(|v| at(&d, v));
    assert_eq!(values, [0.5, -1.0, -1.0, 1.0_f32].map(f32::to_bits));
    let t = d.grid().topology();
    assert_eq!((t.leaf_count(), t.tile_count()), (2, 4094));
    Ok(())
}

/// The second operand's upper tile, 128 voxels on a side, is split and joined as the first's
/// is (ARCHITECTURE.md §8.4): a union has its −1 to its far corner and no farther.
#[test]
fn an_upper_tile_of_the_second_is_joined_whole() -> Result {
    let upper = sdf(grid(1.0, &[], &[(TileLevel::Upper, [0, 0, 0])], &[])?);
    let u = union(sdf(grid(1.0, &[[-8, 0, 0]], &[], &[])?), &upper, &Options::new())?;
    let values = [[0, 0, 0], [127, 127, 127], [128, 0, 0]].map(|v| at(&u, v));
    assert_eq!(values, [-1.0, -1.0, 1.0_f32].map(f32::to_bits));
    Ok(())
}

/// A tile both operands hold is joined as a voxel is (ARCHITECTURE.md §8.4): `a`'s tile
/// of −0.5 and `b`'s of −1 give their union −1, the smaller.
#[test]
fn a_tile_both_hold_is_joined() -> Result {
    let mut g = grid(1.0, &[], &[(LOWER, [8, 0, 0])], &[])?;
    let Location::Tile(n, _) = g.topology().locate([8, 0, 0]) else { panic!("no tile") };
    g.set_tile(n, -0.5)?;
    let b = sdf(grid(1.0, &[], &[(LOWER, [8, 0, 0])], &[])?);
    let u = union(sdf(g), &b, &Options::new())?;
    assert_eq!(at(&u, [8, 0, 0]), (-1.0_f32).to_bits());
    Ok(())
}
