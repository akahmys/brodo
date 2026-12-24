//! Reference tier (TESTING.md §1) for `pentola::nearest` and the operations taking a search
//! (ARCHITECTURE.md §8.6, ADR-0064): a box's nearest points against their closed form,
//! bounded and not, offsets and shells against each voxel's value worked from the unbounded
//! search, and each refusal.

use colino::convert::{Options as Convert, convert};
use colino::error::MeshError;
use colino::hermite::hermite;
use colino::mesh::Mesh;
use pentola::contour::{Options as Contour, dual_contour_with, surface_nets};
use pentola::error::SdfError;
use pentola::nearest::Nearest;
use pentola::offset::{Options, offset, offset_from, shell, shell_from};
use pentola::sdf::Sdf;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The box from `lo` to `hi`, its triangles counter-clockwise seen from outside, each face
/// a group: 1 and 2 the least and greatest z, 3 and 4 y, 5 and 6 x.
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
    let names = ["", "z-", "z+", "y-", "y+", "x-", "x+"].map(str::to_owned).to_vec();
    Mesh::new((0..8).map(corner).collect(), triangles)
        .with_unit(Some("mm".to_owned()))
        .with_groups((0..12).map(|t| t / 2 + 1).collect(), names)
}

/// The nearest point of a box's surface, its distance and its face's group are the closed
/// form's, for points outside past a face, an edge and a corner, inside, and on the
/// surface; within the distance itself they are the same, and within any less, below zero
/// or NaN there is nothing.
#[test]
fn a_boxs_nearest_points_are_its_formulas() -> Result {
    let m = cuboid([-2.0, -1.0, -3.0], [2.0, 1.0, 3.0]);
    let near = Nearest::new(&m)?;
    let cases: [([f64; 3], [f64; 3], Option<&str>); 6] = [
        ([5.0, 0.25, 0.5], [2.0, 0.25, 0.5], Some("x+")),
        ([0.5, -0.75, 1.0], [0.5, -1.0, 1.0], Some("y-")),
        ([0.5, 0.25, -7.0], [0.5, 0.25, -3.0], Some("z-")),
        ([5.0, 5.0, 0.5], [2.0, 1.0, 0.5], None),
        ([-3.0, -3.0, -5.0], [-2.0, -1.0, -3.0], None),
        ([1.0, 0.5, 3.0], [1.0, 0.5, 3.0], Some("z+")),
    ];
    for (p, q, face) in cases {
        let d = (0..3).map(|k| (p[k] - q[k]).powi(2)).sum::<f64>().sqrt();
        let f = near.nearest(p).ok_or("no point")?;
        assert!((f.distance - d).abs() < 1e-12, "{p:?}: {f:?}");
        assert!((0..3).all(|k| (f.point[k] - q[k]).abs() < 1e-12), "{p:?}: {f:?}");
        if let Some(face) = face {
            let group = m.group(usize::try_from(f.triangle)?);
            assert_eq!(m.group_names[usize::try_from(group)?], face, "{p:?}");
        }
        assert_eq!(near.within(p, f.distance), Some(f));
        for most in [f.distance.next_down(), -1.0, f64::NAN] {
            assert_eq!(near.within(p, most), None, "{p:?} within {most}");
        }
    }
    Ok(())
}

/// A mesh with no triangle has no nearest point; one naming a vertex it lacks, or one not
/// finite, is refused as `Mesh`.
#[test]
fn a_search_refuses_what_it_cannot_search() -> Result {
    assert_eq!(Nearest::new(&Mesh::default())?.nearest([0.0; 3]), None);
    let v = vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let lacking = Mesh::new(v.clone(), vec![[0, 1, 3]]);
    let bad = MeshError::BadIndex { triangle: 0, index: 3 };
    assert_eq!(Nearest::new(&lacking).err(), Some(SdfError::Mesh(bad)));
    let mut v = v;
    v[2][1] = f64::INFINITY;
    let bad = MeshError::NotFinite { vertex: 2 };
    assert_eq!(Nearest::new(&Mesh::new(v, vec![[0, 1, 2]])).err(), Some(SdfError::Mesh(bad)));
    Ok(())
}

/// The bits of `got`'s leaf values against `want` at each voxel's centre, given the
/// operand's value there, clamped to the band.
fn assert_values(got: &Sdf, operand: &Sdf, want: impl Fn(f32, [f64; 3]) -> f64) -> Result {
    let (g, t) = (got.grid(), got.grid().topology());
    let band = f64::from(g.field().background());
    let m = got.meta().transform;
    let mut held = 0;
    for n in t.leaf_numbers() {
        for (v, x) in t.leaf_voxels(n)?.zip(g.field().leaf(t, n)?) {
            let p = [0, 1, 2].map(|k| m[k][k] * (f64::from(v[k]) + 0.5) + m[k][3]);
            #[expect(clippy::cast_possible_truncation, reason = "values are stored as f32")]
            let w = want(operand.grid().value_at(v)?, p).clamp(-band, band) as f32;
            assert_eq!(x.to_bits(), w.to_bits(), "{v:?}: {x} for {w}");
            held += 1;
        }
    }
    assert!(held > 0);
    Ok(())
}

/// Bounding the search changes no value: offsets outwards, inwards, by zero and past the
/// band, and shells, hold at every leaf voxel the bits worked from the unbounded nearest
/// point, with Hermite data and without; and taken from a search over the same mesh, they
/// are the same, voxel for voxel and leaf for leaf.
#[test]
fn a_bounded_search_changes_no_value() -> Result {
    let b = cuboid([-6.3, -4.2, -5.1], [6.1, 4.4, 5.3]);
    let c = convert(&b, &Convert::new(0.5))?;
    let set = hermite(&b, &c)?.set;
    let (sdf, o) = (Sdf::from_converted(c)?, Options::new());
    let bare = Contour::new().with_repair(false);
    for (given, mesh) in
        [(Some(&set), dual_contour_with(&set, sdf.meta(), &bare)?), (None, surface_nets(&sdf)?)]
    {
        let near = Nearest::new(&mesh)?;
        let signed = |phi: f32, p: [f64; 3]| {
            let d = near.nearest(p).map_or(f64::INFINITY, |f| f.distance);
            if phi < 0.0 { -d.max(f64::from(f32::MIN_POSITIVE)) } else { d }
        };
        for r in [0.8, -0.4, 0.0, 3.0, -2.5] {
            let got = offset(sdf.clone(), given, r, &o)?;
            assert_values(&got, &sdf, |phi, p| signed(phi, p) - r)?;
            same(&offset_from(sdf.clone(), &near, r, &o)?, &got)?;
        }
        for t in [0.6, 2.0] {
            let got = shell(sdf.clone(), given, t, &o)?;
            assert_values(&got, &sdf, |phi, p| {
                let solid = f64::from(phi);
                if solid < 0.0 && solid >= -1e-3 * t {
                    return solid;
                }
                let d = signed(phi, p);
                d.max(-d - t)
            })?;
            same(&shell_from(sdf.clone(), &near, t, &o)?, &got)?;
        }
    }
    Ok(())
}

/// Asserts two SDFs hold the same leaves and tiles, and the same bits in them.
fn same(a: &Sdf, b: &Sdf) -> Result {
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

/// The forms taking a search refuse what the others do: a distance not finite, a thickness
/// not finite and positive, and more regions than allowed.
#[test]
fn the_forms_taking_a_search_refuse_as_the_others() -> Result {
    let b = cuboid([-2.3, -2.2, -2.1], [2.4, 2.6, 2.7]);
    let sdf = Sdf::from_converted(convert(&b, &Convert::new(0.5))?)?;
    let near = Nearest::new(&b)?;
    let o = Options::new();
    for r in [f64::NAN, f64::INFINITY] {
        let got = offset_from(sdf.clone(), &near, r, &o).err();
        assert!(matches!(got, Some(SdfError::BadOption(_))), "{r}: {got:?}");
    }
    for t in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
        let got = shell_from(sdf.clone(), &near, t, &o).err();
        assert!(matches!(got, Some(SdfError::BadOption(_))), "{t}: {got:?}");
    }
    let got = offset_from(sdf, &near, 20.0, &Options::new().with_max_regions(1)).err();
    assert!(matches!(got, Some(SdfError::OverBudget { most: 1, .. })), "{got:?}");
    Ok(())
}
