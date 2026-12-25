//! Reference tier (TESTING.md §1) for `pentola::offset` (ARCHITECTURE.md §8.6, ADR-0064):
//! spheres and boxes offset, opened and closed against the volumes of their formulas, with
//! Hermite data and without, the values a sphere's offset holds against its distance, and
//! every refusal at its range's ends.

#[path = "../../colino/tests/common/mod.rs"]
mod common;
mod cuboid;
mod meshes;
mod sdfs;

use colino::convert::{Options as Convert, convert};
use colino::hermite::hermite;
use colino::mesh::Mesh;
use common::{sphere, torus};
use meshes::volume;
use pentola::contour::surface_nets;
use pentola::error::SdfError;
use pentola::offset::{Options, closing, offset, opening, shell};
use pentola::sdf::Sdf;
use pentola::surface::Surface;

use cuboid::cuboid;
use sdfs::{Result, grid, meta};

const PI: f64 = std::f64::consts::PI;

/// `mesh` converted at voxel size `h`, and its Hermite data.
fn converted(mesh: &Mesh, h: f64) -> Result<(Sdf, brodo::hermite::Hermite)> {
    let c = convert(mesh, &Convert::new(h))?;
    let set = hermite(mesh, &c)?.set;
    Ok((Sdf::from_converted(c)?, set))
}

/// The volume `sdf`'s surface nets mesh encloses, once that mesh is checked closed, of one
/// piece and with no hole.
fn enclosed(sdf: &Sdf) -> Result<f64> {
    let m = surface_nets(sdf)?;
    let s = Surface::of(&m)?;
    let chi = i64::try_from(s.vertices)? - i64::try_from(s.edges)? + i64::try_from(s.faces)?;
    assert_eq!((chi, s.open_edges, s.misoriented_edges), (2, 0, 0));
    Ok(volume(&m))
}

/// The volume of a box of side `s` grown by a ball of radius `r`: its faces moved out, its
/// edges quarter cylinders and its corners eighths of the ball.
fn rounded(s: f64, r: f64) -> f64 {
    s.powi(3) + 6.0 * s * s * r + 3.0 * PI * s * r * r + 4.0 / 3.0 * PI * r.powi(3)
}

/// A sphere of radius 4 at h = 0.25 offset by ±1 keeps only leaves holding a value within
/// the band, holds, at every leaf voxel within the band of its new surface, its distance to
/// that surface within 0.03 (the mesh's facets
/// lie up to 0.012 inside the sphere, 2026-12-09), and encloses a sphere's volume of radius
/// 5 and 3 within 2.5 % (2.2 % under at most, 2026-12-09).
#[test]
fn a_sphere_offset_holds_its_distance() -> Result {
    let centre = [0.1, 0.2, 0.3];
    let ball = sphere(4, 4.0, centre).with_unit(Some("mm".to_owned()));
    for distance in [1.0, -1.0] {
        let (sdf, set) = converted(&ball, 0.25)?;
        for given in [Some(&set), None] {
            let moved = offset(sdf.clone(), given, distance, &Options::new())?;
            let r = 4.0 + distance;
            let g = moved.grid();
            let band = moved.band();
            let mut worst = 0.0_f64;
            for n in g.topology().leaf_numbers() {
                let values = g.field().leaf(g.topology(), n)?;
                // The band narrowed: every leaf left holds a value within it.
                assert!(values.iter().any(|x| f64::from(*x).abs() < band), "{n:?}");
                for (v, value) in g.topology().leaf_voxels(n)?.zip(values) {
                    let p = [0, 1, 2].map(|k| (f64::from(v[k]) + 0.5) * 0.25 - centre[k]);
                    let want = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - r;
                    if want.abs() < band - 0.25 {
                        worst = worst.max((f64::from(*value) - want).abs());
                    }
                }
            }
            assert!(worst < 0.03, "{worst} off at r = {r}, Hermite data {}", given.is_some());
            let want = 4.0 / 3.0 * PI * r.powi(3);
            let got = enclosed(&moved)?;
            assert!((got - want).abs() < 0.025 * want, "{got} for {want}");
        }
    }
    Ok(())
}

/// A box of side 4 offset by 0.5 outwards encloses the rounded box's volume within 1 % with
/// Hermite data and 5 % without, the sharp box meshed by surface nets the cause (0.8 % and
/// 4.3 % under, 2026-12-09); offset inwards it encloses what the box of side 3 converted
/// does, both meshed by surface nets, within 0.5 %.
#[test]
fn a_box_offset_encloses_its_formula() -> Result {
    let lo = [-2.05, -1.95, -2.1];
    let (sdf, set) = converted(&cuboid(lo, lo.map(|x| x + 4.0)), 0.25)?;
    let (inner, _) = converted(&cuboid(lo.map(|x| x + 0.5), lo.map(|x| x + 3.5)), 0.25)?;
    let inner = enclosed(&inner)?;
    let want = rounded(4.0, 0.5);
    let mut off = Vec::new();
    for (given, within) in [(Some(&set), 0.01), (None, 0.05)] {
        let out = enclosed(&offset(sdf.clone(), given, 0.5, &Options::new())?)?;
        assert!((out - want).abs() < within * want, "{out} for {want}");
        off.push((out - want).abs());
        let got = enclosed(&offset(sdf.clone(), given, -0.5, &Options::new())?)?;
        assert!((got - inner).abs() < 0.005 * inner, "{got} for {inner}");
    }
    assert!(off[0] < off[1], "{off:?}");
    Ok(())
}

/// A box of side 4 opened by 0.75 encloses a box of side 2.5 grown by the radius within
/// 2 % with Hermite data and 9 % without (1.3 % and 8.5 % under, 2026-12-09); closed, it
/// encloses what the box does, both meshed by surface nets, within 0.5 % with Hermite data
/// and 2 % without. Hermite data brings each nearer.
#[test]
fn a_box_opened_and_closed_encloses_its_formula() -> Result {
    let lo = [-2.05, -1.95, -2.1];
    let (sdf, set) = converted(&cuboid(lo, lo.map(|x| x + 4.0)), 0.25)?;
    let whole = enclosed(&sdf)?;
    let want = rounded(2.5, 0.75);
    let mut off = Vec::new();
    for (given, open, close) in [(Some(&set), 0.02, 0.005), (None, 0.09, 0.02)] {
        let opened = enclosed(&opening(sdf.clone(), given, 0.75, &Options::new())?)?;
        assert!((opened - want).abs() < open * want, "{opened} for {want}");
        let closed = enclosed(&closing(sdf.clone(), given, 0.75, &Options::new())?)?;
        assert!((closed - whole).abs() < close * whole, "{closed} for {whole}");
        off.push([(opened - want).abs(), (closed - whole).abs()]);
    }
    assert!(off[0][0] < off[1][0] && off[0][1] < off[1][1], "{off:?}");
    Ok(())
}

/// An opening takes away a plate thinner than twice its radius, and leaves one thicker.
#[test]
fn an_opening_takes_away_a_thin_plate() -> Result {
    let plate = |t: f64| cuboid([-2.05, -1.95, -t / 2.0 + 0.1], [2.05, 1.95, t / 2.0 + 0.1]);
    let (thin, set) = converted(&plate(1.0), 0.25)?;
    let gone = opening(thin, Some(&set), 0.75, &Options::new())?;
    assert_eq!(gone.grid().topology().leaf_count() + gone.grid().topology().tile_count(), 0);
    let (thick, set) = converted(&plate(2.0), 0.25)?;
    let kept = opening(thick, Some(&set), 0.75, &Options::new())?;
    assert!(enclosed(&kept)? > 0.0);
    Ok(())
}

/// The volume `sdf`'s surface nets mesh encloses and its Euler characteristic, once that
/// mesh is checked closed.
fn walls(sdf: &Sdf) -> Result<(f64, i64)> {
    let m = surface_nets(sdf)?;
    let s = Surface::of(&m)?;
    let chi = i64::try_from(s.vertices)? - i64::try_from(s.edges)? + i64::try_from(s.faces)?;
    assert_eq!((s.open_edges, s.misoriented_edges), (0, 0));
    Ok((volume(&m), chi))
}

/// A sphere of radius 4 hollowed to a wall 1 thick is two spheres, χ = 4, enclosing the
/// volume between radii 4 and 3 within 1.5 % (0.3 % under with Hermite data and 0.8 %
/// without, 2026-12-09); a box of side 4 hollowed to 0.5 encloses what the boxes of side 4
/// and 3 converted do between them, all meshed by surface nets, within 0.5 % with Hermite
/// data (0.002 %). No tile is left in the cavity.
#[test]
fn a_shell_encloses_the_volume_between_its_walls() -> Result {
    let ball = sphere(4, 4.0, [0.1, 0.2, 0.3]).with_unit(Some("mm".to_owned()));
    let (sdf, set) = converted(&ball, 0.25)?;
    let want = 4.0 / 3.0 * PI * (64.0 - 27.0);
    for given in [Some(&set), None] {
        let hollow = shell(sdf.clone(), given, 1.0, &Options::new())?;
        assert_eq!(hollow.grid().topology().tile_count(), 0);
        let (got, chi) = walls(&hollow)?;
        assert_eq!(chi, 4);
        assert!((got - want).abs() < 0.015 * want, "{got} for {want}");
    }
    let lo = [-2.05, -1.95, -2.1];
    let (sdf, set) = converted(&cuboid(lo, lo.map(|x| x + 4.0)), 0.25)?;
    let (inner, _) = converted(&cuboid(lo.map(|x| x + 0.5), lo.map(|x| x + 3.5)), 0.25)?;
    let want = enclosed(&sdf)? - enclosed(&inner)?;
    let (got, chi) = walls(&shell(sdf, Some(&set), 0.5, &Options::new())?)?;
    assert_eq!(chi, 4);
    assert!((got - want).abs() < 0.005 * want, "{got} for {want}");
    Ok(())
}

/// A closed form of a signed distance, by the point.
type Form<'a> = &'a dyn Fn([f64; 3]) -> f64;

/// An offset, an opening and a shell given Hermite data measure from its surface unrepaired
/// (ARCHITECTURE.md §8.6): a turned box, on which the repair moves the surface by a tenth of
/// a voxel and more, holds each at every leaf voxel within 1e-5 voxels of its closed form.
#[test]
fn a_turned_boxs_offsets_hold_their_closed_forms() -> Result {
    let (half, at, h) = ([6.3, 2.2, 4.1], [0.13, -0.21, 0.34], 0.5);
    let ((s, c), (s2, c2)) = (0.5_f64.sin_cos(), 0.3_f64.sin_cos());
    let turn = [[c, -s, 0.0], [s * c2, c * c2, -s2], [s * s2, c * s2, c2]];
    let mut b = cuboid(half.map(|x: f64| -x), half);
    for v in &mut b.vertices {
        let p = *v;
        *v = [0, 1, 2].map(|r| at[r] + (0..3).map(|c| turn[r][c] * p[c]).sum::<f64>());
    }
    // The signed distance to the turned box of half sides `half`.
    let boxed = |p: [f64; 3], half: [f64; 3]| {
        let q = [0, 1, 2]
            .map(|c| (0..3).map(|r| turn[r][c] * (p[r] - at[r])).sum::<f64>().abs() - half[c]);
        let out = q.iter().map(|x| x.max(0.0).powi(2)).sum::<f64>().sqrt();
        out + q[0].max(q[1]).max(q[2]).min(0.0)
    };
    let (sdf, set) = converted(&b, h)?;
    let (set, o) = (Some(&set), Options::new());
    let farthest = |sdf: Sdf, want: Form| -> Result<f64> {
        let (g, t) = (sdf.grid(), sdf.grid().topology());
        let band = f64::from(g.field().background());
        let mut most = 0.0_f64;
        for n in t.leaf_numbers() {
            for (v, x) in t.leaf_voxels(n)?.zip(g.field().leaf(t, n)?) {
                let m = sdf.meta().transform;
                let p = [0, 1, 2].map(|k| m[k][k] * (f64::from(v[k]) + 0.5) + m[k][3]);
                most = most.max((f64::from(*x) - want(p).clamp(-band, band)).abs() / h);
            }
        }
        Ok(most)
    };
    let cases: [(&str, Sdf, Form); 3] = [
        ("offset", offset(sdf.clone(), set, -0.4, &o)?, &|p| boxed(p, half) + 0.4),
        ("opened", opening(sdf.clone(), set, 0.75, &o)?, &|p| {
            boxed(p, half.map(|x| x - 0.75)) - 0.75
        }),
        ("shell", shell(sdf, set, 1.2, &o)?, &|p| boxed(p, half).max(-boxed(p, half) - 1.2)),
    ];
    for (name, got, want) in cases {
        let off = farthest(got, want)?;
        assert!(off < 1e-5, "{name}: {off}");
    }
    Ok(())
}

/// A torus of radii 4 and 1.5, its hole 2.5 across, keeps its tunnel offset by 0.5 and
/// opened and closed by 0.5, with Hermite data and without: a closed surface of one piece
/// with χ = 0.
#[test]
fn a_torus_keeps_its_tunnel() -> Result {
    let ring = torus(4.0, 1.5, 48).with_unit(Some("mm".to_owned()));
    let (sdf, set) = converted(&ring, 0.25)?;
    let o = Options::new();
    for given in [Some(&set), None] {
        for done in [
            offset(sdf.clone(), given, 0.5, &o)?,
            opening(sdf.clone(), given, 0.5, &o)?,
            closing(sdf.clone(), given, 0.5, &o)?,
        ] {
            let s = Surface::of(&surface_nets(&done)?)?;
            let chi =
                i64::try_from(s.vertices)? - i64::try_from(s.edges)? + i64::try_from(s.faces)?;
            assert_eq!((chi, s.open_edges, s.misoriented_edges), (0, 0, 0));
        }
    }
    Ok(())
}

/// Every refusal at its range's ends: a distance finite, zero taken; a radius finite and
/// positive; the regions made leaves up to the options' most.
#[test]
fn each_refusal_holds_at_its_ends() -> Result {
    let ball = sphere(3, 2.0, [0.1, 0.2, 0.3]).with_unit(Some("mm".to_owned()));
    let (sdf, _) = converted(&ball, 0.25)?;
    let o = Options::new();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(offset(sdf.clone(), None, bad, &o), Err(SdfError::BadOption(_))));
    }
    assert!(offset(sdf.clone(), None, 0.0, &o).is_ok());
    for bad in [0.0, -0.5, f64::NAN, f64::INFINITY] {
        assert!(matches!(opening(sdf.clone(), None, bad, &o), Err(SdfError::BadOption(_))));
        assert!(matches!(closing(sdf.clone(), None, bad, &o), Err(SdfError::BadOption(_))));
        assert!(matches!(shell(sdf.clone(), None, bad, &o), Err(SdfError::BadOption(_))));
    }
    assert!(opening(sdf.clone(), None, f64::MIN_POSITIVE, &o).is_ok());
    assert!(shell(sdf.clone(), None, f64::MIN_POSITIVE, &o).is_ok());
    // Outwards by 1.5 adds regions; as many as it adds are allowed, one fewer is not.
    let before = sdf.grid().topology().leaf_count();
    let grown = offset(sdf.clone(), None, 1.5, &o)?;
    assert!(grown.grid().topology().leaf_count() > before);
    // The least allowed, found by halving: every count below it refused, counting one more.
    let at = |most: u64| offset(sdf.clone(), None, 1.5, &Options::new().with_max_regions(most));
    let (mut refused, mut allowed) = (0_u64, 1_u64 << 18);
    while allowed - refused > 1 {
        let mid = (refused + allowed) / 2;
        match at(mid) {
            Ok(_) => allowed = mid,
            Err(SdfError::OverBudget { regions, most }) => {
                assert_eq!((most, regions), (mid, mid + 1));
                refused = mid;
            }
            Err(e) => return Err(e.into()),
        }
    }
    let added = allowed;
    assert!(matches!(at(0), Err(SdfError::OverBudget { regions: 1, most: 0 })));
    assert!(added > 0);
    Ok(())
}

/// A cube of side 3 in the leaf at `origin`, voxel size `h`, its values the distance
/// outside its faces, band 3h; with each of `set` given its value instead.
fn small_cube(origin: [i32; 3], h: f64, set: &[([i32; 3], f32)]) -> Result<Sdf> {
    let mut values = Vec::new();
    for i in 0..512 {
        let v = [i % 8, i / 8 % 8, i / 64];
        let d = v.map(|c| (f64::from(c) + 0.5 - 4.0).abs()).into_iter().fold(0.0, f64::max);
        #[expect(clippy::cast_possible_truncation, reason = "a few voxels from the cube")]
        let d = ((d - 1.5) * h) as f32;
        let w = [0, 1, 2].map(|k| origin[k] + v[k]);
        values.push((w, set.iter().find(|(x, _)| *x == v).map_or(d, |(_, x)| *x)));
    }
    #[expect(clippy::cast_possible_truncation, reason = "a band of 3 or 1.5")]
    let band = (3.0 * h) as f32;
    Ok(Sdf::from_parts(grid(band, &[origin], &[], &values)?, meta(h, [0.0; 3]))?)
}

/// An offset's values and leaves move with its operand (ARCHITECTURE.md §8.6): a small cube
/// at the origin, far along x and in the last leaf brodo's coordinates hold, offset by 1,
/// makes as many leaves and the same values about it, within the rounding of coordinates
/// near 2³¹ (1e-5).
#[test]
fn an_offset_moves_with_its_operand() -> Result {
    let made = |origin: [i32; 3]| -> Result<(usize, Vec<f32>)> {
        let moved = offset(small_cube(origin, 1.0, &[])?, None, 1.0, &Options::new())?;
        let g = moved.grid();
        let mut values = Vec::new();
        for x in 0..8 {
            values.push(g.value_at([origin[0] + x, origin[1] + 4, origin[2] + 4])?);
        }
        Ok((g.topology().leaf_count(), values))
    };
    let here = made([0, 0, 0])?;
    assert!(here.0 > 1, "{here:?}");
    for origin in [[1 << 29, 0, 0], [i32::MAX - 15, 0, 0]] {
        let there = made(origin)?;
        assert_eq!(there.0, here.0, "{origin:?}");
        assert!(
            there.1.iter().zip(&here.1).all(|(a, b)| (a - b).abs() < 1e-5),
            "{origin:?} {there:?}"
        );
    }
    Ok(())
}

/// An offset far beyond its operand's extent makes the leaves it reaches (ARCHITECTURE.md
/// §8.6): a cube of side 3 voxels offset by 20 voxels holds, 21 voxels past its face, a
/// value within the band, not the background, at voxel sizes 1 and 0.5; and offset by 60,
/// 61 voxels past it.
#[test]
fn a_far_offset_reaches_past_its_operand() -> Result {
    for (h, r, x) in [(1.0, 20.0, 26), (0.5, 20.0, 26), (1.0, 60.0, 66)] {
        let moved = offset(small_cube([0, 0, 0], h, &[])?, None, r * h, &Options::new())?;
        let v = moved.grid().value_at([x, 4, 4])?;
        assert!(f64::from(v).abs() < moved.band(), "{v} at h = {h}, r = {r}");
    }
    Ok(())
}

/// A zero is outside (ARCHITECTURE.md §8.3): a voxel of zero apart from the surface keeps,
/// offset by zero and in a shell, its distance to the surface positive.
#[test]
fn a_zero_is_offset_as_outside() -> Result {
    let cube = small_cube([0, 0, 0], 1.0, &[([4, 4, 0], 0.0)])?;
    let moved = offset(cube.clone(), None, 0.0, &Options::new())?;
    let v = moved.grid().value_at([4, 4, 0])?;
    assert!(v > 0.0, "{v}");
    let walled = shell(cube, None, 1.0, &Options::new())?;
    let v = walled.grid().value_at([4, 4, 0])?;
    assert!(v > 0.0, "{v}");
    Ok(())
}

/// An offset by zero changes no voxel's side (ARCHITECTURE.md §8.6): a box whose face lies
/// 1e-9 or 1e-8 past a row of voxel centres, inside by the SDF though the mesh passes
/// through them, keeps every voxel inside that was, at −`f32::MIN_POSITIVE` or below, and
/// outside that was, with Hermite data and without.
#[test]
fn an_offset_by_zero_keeps_each_voxels_side() -> Result {
    for past in [1e-9, 1e-8] {
        let (sdf, set) = converted(&cuboid([2.2; 3], [9.5 + past, 9.3, 9.3]), 1.0)?;
        let g = sdf.grid();
        let near = g.value_at([9, 5, 5])?;
        assert!(near < 0.0 && near > -1e-6, "{near} at a centre {past} inside");
        for given in [Some(&set), None] {
            let moved = offset(sdf.clone(), given, 0.0, &Options::new())?;
            for n in g.topology().leaf_numbers() {
                for v in g.topology().leaf_voxels(n)? {
                    let (was, is) = (g.value_at(v)?, moved.grid().value_at(v)?);
                    let kept = if was < 0.0 { is <= -f32::MIN_POSITIVE } else { is >= 0.0 };
                    assert!(kept, "{was} became {is} at {v:?}, {past} past");
                }
            }
        }
    }
    Ok(())
}

/// A shell keeps the operand's value within a thousandth of its thickness inside the
/// surface, and the wall's elsewhere (ARCHITECTURE.md §8.6): of thickness 2, a voxel at
/// −0.001 keeps it, and one at −1 takes max(d, −d − 2), d its signed distance near −1, not
/// its own value.
#[test]
fn a_shell_keeps_a_thin_layer_inside_its_surface() -> Result {
    let mut set = Vec::new();
    for i in 0..512 {
        let v = [i % 8, i / 8 % 8, i / 64];
        let value = match v[0] {
            0..=2 => -1.0,
            3 => -0.001,
            _ => 1.0,
        };
        set.push((v, value));
    }
    let sdf = Sdf::from_parts(grid(3.0, &[[0, 0, 0]], &[], &set)?, meta(1.0, [0.0; 3]))?;
    let walled = shell(sdf, None, 2.0, &Options::new())?;
    let g = walled.grid();
    assert_eq!(g.value_at([3, 4, 4])?.to_bits(), (-0.001_f32).to_bits());
    assert_ne!(g.value_at([2, 4, 4])?.to_bits(), (-1.0_f32).to_bits());
    Ok(())
}

/// An offset no grid's coordinates could hold is refused as over any budget, before any
/// region is made (ARCHITECTURE.md §8.6): a cube, band 3, offset by 2³¹ − 4 voxels reaches
/// 2³¹ − 1 voxels, as far as brodo's coordinates go, and is refused so.
#[test]
fn an_offset_past_every_coordinate_is_refused() -> Result {
    let far =
        offset(small_cube([0, 0, 0], 1.0, &[])?, None, f64::from(i32::MAX) - 3.0, &Options::new());
    assert!(
        matches!(far, Err(SdfError::OverBudget { regions: u64::MAX, most: 262_144 })),
        "{far:?}"
    );
    Ok(())
}

/// The regions within an offset's reach of a leaf are made leaves (ARCHITECTURE.md §8.6),
/// the surface lying at most at the leaf's end: a leaf of −3 everywhere, band 3, offset by
/// 6 reaches 9 voxels, so a voxel whose centre lies 8.5 past the leaf holds 2.5.
#[test]
fn an_offset_reaches_a_voxel_past_its_leafs_end() -> Result {
    let values: Vec<([i32; 3], f32)> =
        (0..512).map(|i| ([i % 8, i / 8 % 8, i / 64], -3.0)).collect();
    let block = Sdf::from_parts(grid(3.0, &[[0, 0, 0]], &[], &values)?, meta(1.0, [0.0; 3]))?;
    let moved = offset(block, None, 6.0, &Options::new())?;
    let v = moved.grid().value_at([16, 4, 4])?;
    assert!((v - 2.5).abs() < 1e-6, "{v}");
    Ok(())
}

/// An inward offset and a shell make leaves of the tiles within their reach (ARCHITECTURE.md
/// §8.6): a cube from 0.2 to 5.4 at h = 0.05, band 0.15, its faces four voxels into their
/// leaves and tiles within, offset by −2.1 holds −0.125 at a voxel 2.225 inside a face, and
/// a shell of thickness 2.1 holds 0.125 there; the voxel lies in a region six leaves in, the
/// least that holds it. So too for a cube from −5 to −0.2, below the origin.
#[test]
fn an_inward_offset_and_a_shell_reach_into_the_tiles() -> Result {
    for (lo, hi, at) in [(0.2, 5.4, [48, 55, 55]), (-5.0, -0.2, [-56, -52, -52])] {
        let (sdf, _) = converted(&cuboid([lo; 3], [hi; 3]), 0.05)?;
        assert!(sdf.grid().topology().tile_count() > 0);
        let moved = offset(sdf.clone(), None, -2.1, &Options::new())?;
        let v = moved.grid().value_at(at)?;
        assert!((f64::from(v) + 0.125).abs() < 0.005, "offset {v} at {at:?}");
        let walled = shell(sdf, None, 2.1, &Options::new())?;
        let v = walled.grid().value_at(at)?;
        assert!((f64::from(v) - 0.125).abs() < 0.005, "shell {v} at {at:?}");
    }
    Ok(())
}

/// A leaf holding no voxel within the band is pruned (ARCHITECTURE.md §8.6), its values at
/// the band's edge exactly: a small cube's leaf and a leaf of +3 everywhere 32 voxels away,
/// band 3, offset by zero, keep the cube's leaf alone.
#[test]
fn a_leaf_at_the_bands_edge_is_pruned() -> Result {
    let cube = small_cube([0, 0, 0], 1.0, &[])?;
    let far: Vec<([i32; 3], f32)> =
        (0..512).map(|i| ([32 + i % 8, i / 8 % 8, i / 64], 3.0)).collect();
    let mut values: Vec<([i32; 3], f32)> = Vec::new();
    let g = cube.grid();
    for n in g.topology().leaf_numbers() {
        let leaf = g.field().leaf(g.topology(), n)?;
        values.extend(g.topology().leaf_voxels(n)?.zip(leaf.iter().copied()));
    }
    values.extend(far);
    let both =
        Sdf::from_parts(grid(3.0, &[[0, 0, 0], [32, 0, 0]], &[], &values)?, meta(1.0, [0.0; 3]))?;
    assert_eq!(both.grid().topology().leaf_count(), 2);
    let moved = offset(both, None, 0.0, &Options::new())?;
    assert_eq!(moved.grid().topology().leaf_count(), 1);
    Ok(())
}

/// An inward offset makes leaves of a large tile's regions within its reach however far the
/// tile extends (ARCHITECTURE.md §8.6): a leaf whose voxels from x = 124 are inside, and an
/// upper node's tile of −3 beyond it with no leaf past it, band 3, offset by −2, hold at the
/// tile's first voxel a value within the band, not the tile's.
#[test]
fn an_inward_offset_reaches_into_a_tile_at_the_grids_end() -> Result {
    use brodo::tree::TileLevel;
    let set: Vec<([i32; 3], f32)> = (0..512)
        .map(|i| ([120 + i % 8, i / 8 % 8, i / 64], if i % 8 < 4 { 3.0 } else { -3.0 }))
        .collect();
    let g = grid(3.0, &[[120, 0, 0]], &[(TileLevel::Upper, [128, 0, 0])], &set)?;
    let moved = offset(Sdf::from_parts(g, meta(1.0, [0.0; 3]))?, None, -2.0, &Options::new())?;
    let v = moved.grid().value_at([128, 4, 4])?;
    assert!(v > -2.9 && v < 0.0, "{v}");
    Ok(())
}

/// An offset of an operand at the least corner brodo's coordinates hold ends as soon as it
/// has made more regions than allowed (ARCHITECTURE.md §8.6): a cube in the leaf at
/// (−2³¹, −2³¹, −2³¹), offset by 10⁶ voxels, is refused as over the budget within a
/// minute, where the walk stepped through the regions past the coordinates' end first.
#[test]
fn an_offset_at_the_least_corner_ends_at_its_budget() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let cube = small_cube([i32::MIN; 3], 1.0, &[]).unwrap();
        let o = Options::new().with_max_regions(1000);
        let far = offset(cube, None, 1e6, &o).map(|_| ());
        tx.send(far).unwrap_or(());
    });
    let far = rx.recv_timeout(std::time::Duration::from_secs(60));
    assert!(matches!(far, Ok(Err(SdfError::OverBudget { regions: 1001, most: 1000 }))), "{far:?}");
}

/// An opening and a closing given Hermite data refuse as an offset does: one that makes more
/// regions than allowed is refused as over the budget, not as a surface that broke its
/// format.
#[test]
fn a_closing_with_data_is_refused_at_its_budget() -> Result {
    let ball = sphere(3, 2.0, [0.1, 0.2, 0.3]).with_unit(Some("mm".to_owned()));
    let (sdf, set) = converted(&ball, 0.25)?;
    let far = closing(sdf, Some(&set), 1.0, &Options::new().with_max_regions(1)).err();
    assert!(matches!(far, Some(SdfError::OverBudget { most: 1, .. })), "{far:?}");
    Ok(())
}
