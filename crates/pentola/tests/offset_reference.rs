//! Reference tier (TESTING.md §1) for `pentola::offset` (ARCHITECTURE.md §8.6, ADR-0064):
//! spheres and boxes offset, opened and closed against the volumes of their formulas, with
//! Hermite data and without, the values a sphere's offset holds against its distance, and
//! every refusal at its range's ends.

#[path = "../../colino/tests/common/mod.rs"]
mod common;
mod meshes;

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

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const PI: f64 = std::f64::consts::PI;

/// The box from `lo` to `hi`, its triangles counter-clockwise seen from outside.
fn cuboid(lo: [f64; 3], hi: [f64; 3]) -> Mesh {
    let corner = |k: usize| [0, 1, 2].map(|a| if k >> a & 1 == 0 { lo[a] } else { hi[a] });
    let triangles = vec![
        [0, 2, 1],
        [1, 2, 3],
        [4, 5, 6],
        [5, 7, 6],
        [0, 1, 4],
        [1, 5, 4],
        [2, 6, 3],
        [3, 6, 7],
        [0, 4, 2],
        [2, 4, 6],
        [1, 3, 5],
        [3, 7, 5],
    ];
    Mesh::new((0..8).map(corner).collect(), triangles).with_unit(Some("mm".to_owned()))
}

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

/// A sphere of radius 4 at h = 0.25 offset by ±1 holds, at every leaf voxel within the
/// band of its new surface, its distance to that surface within 0.03 (the mesh's facets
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
