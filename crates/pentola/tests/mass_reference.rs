//! Reference tier (TESTING.md §1) for `pentola::mass` and `pentola::voids` (ARCHITECTURE.md
//! §8.7, ADR-0064): a sphere's and a box's volume, centroid, inertia and area against their
//! formulas, a void a difference or a shell leaves against the cavity's, and each refusal.

#[path = "../../colino/tests/common/mod.rs"]
mod common;
mod sdfs;

use brodo::tree::TileLevel;
use colino::convert::{Options as Convert, convert};
use colino::hermite::hermite;
use colino::mesh::Mesh;
use common::{sphere, torus};
use pentola::contour::{Options as Contour, dual_contour_with, surface_nets};
use pentola::csg::{Options as Join, difference};
use pentola::error::SdfError;
use pentola::mass::{mass_properties, surface_area, surface_area_with};
use pentola::offset::{Options, shell};
use pentola::sdf::Sdf;
use pentola::voids::voids;
use sdfs::{Result, grid, meta};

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

/// Whether `got` lies within `part` of `want`.
fn near(got: f64, want: f64, part: f64) -> bool {
    (got - want).abs() <= part * want.abs()
}

/// A sphere of radius 4 at h = 0.25: its volume within 1 %, its centroid within 0.01 of
/// its centre, its moments of inertia 2/5·V·r² within 1 % and its products below 0.1 % of
/// them, and its area 4πr² within 1 %, with Hermite data and without (at most 0.5 %,
/// 0.8 % and 0.6 % under, the mesh's facets inside the sphere among the cause, 2026-12-09).
#[test]
fn a_sphere_s_properties_are_its_formulas() -> Result {
    let (r, centre) = (4.0, [0.1, 0.2, 0.3]);
    let (sdf, set) = converted(&sphere(4, r, centre).with_unit(Some("mm".to_owned())), 0.25)?;
    let volume = 4.0 / 3.0 * PI * r * r * r;
    let moment = 0.4 * volume * r * r;
    for given in [Some(&set), None] {
        let m = mass_properties(&sdf, given)?;
        assert!(near(m.volume, volume, 0.01), "{} for {volume}", m.volume);
        for (c, want) in m.centroid.iter().zip(centre) {
            assert!((c - want).abs() < 0.01, "{:?}", m.centroid);
        }
        for (i, row) in m.inertia.iter().enumerate() {
            for (j, x) in row.iter().enumerate() {
                let fits = if i == j { near(*x, moment, 0.01) } else { x.abs() < 1e-3 * moment };
                assert!(fits, "({i}, {j}): {x} for {moment}");
            }
        }
        let a = surface_area(&sdf, given)?;
        assert!(near(a, 4.0 * PI * r * r, 0.01), "{a}");
    }
    Ok(())
}

/// A box of sides 2, 3 and 4: with Hermite data, its volume and inertia V·(b² + c²)/12
/// within 10⁻⁹ of the formulas, its centroid within 10⁻⁶ and its area within 0.5 % (within
/// 10⁻¹⁴, the centroid 3 × 10⁻⁹ off by the crossings' `f32`, 2026-12-09); without, its volume within 1 %, its centroid within 0.01, its
/// moments within 4 % and its area within 10 % (0.8 % over; 2.9 %, 3.3 % and 3.6 % over,
/// a voxel on a convex edge counting half its cube inside, not a quarter, and the edges
/// lying farthest from the centroid; 8.3 % under). Products of inertia stay below 0.1 % of
/// the moments.
#[test]
fn a_box_s_properties_are_its_formulas() -> Result {
    let (lo, sides) = ([-1.05, -1.45, -2.1], [2.0, 3.0, 4.0]);
    let hi = [0, 1, 2].map(|k| lo[k] + sides[k]);
    let (sdf, set) = converted(&cuboid(lo, hi), 0.25)?;
    let volume = 24.0;
    let middle = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]));
    let sq = sides.map(|s| s * s);
    let moments = [sq[1] + sq[2], sq[0] + sq[2], sq[0] + sq[1]].map(|s| volume * s / 12.0);
    let area = 2.0 * (6.0 + 8.0 + 12.0);
    for (given, part, place, inertia, surface) in
        [(Some(&set), 1e-9, 1e-6, 1e-9, 0.005), (None, 0.01, 0.01, 0.04, 0.10)]
    {
        let m = mass_properties(&sdf, given)?;
        assert!(near(m.volume, volume, part), "{}", m.volume);
        for (c, want) in m.centroid.iter().zip(middle) {
            assert!((c - want).abs() < place, "{:?}", m.centroid);
        }
        for (i, row) in m.inertia.iter().enumerate() {
            for (j, x) in row.iter().enumerate() {
                let want = moments[i];
                let fits = if i == j { near(*x, want, inertia) } else { x.abs() < 1e-3 * want };
                assert!(fits, "({i}, {j}): {x} for {moments:?}");
            }
        }
        let got = surface_area(&sdf, given)?;
        assert!(near(got, area, surface), "{got}");
    }
    Ok(())
}

/// The area by Dual Contouring's settings is that of the mesh they give, on a turned box
/// whose repair changes it: repaired by default, as `surface_area`'s, and unrepaired when
/// asked; with no Hermite data, it is the surface nets mesh's whatever the settings.
#[test]
fn an_area_is_measured_on_the_mesh_asked_for() -> Result {
    let ((s, c), (s2, c2)) = (0.5_f64.sin_cos(), 0.3_f64.sin_cos());
    let turn = [[c, -s, 0.0], [s * c2, c * c2, -s2], [s * s2, c * s2, c2]];
    let half = [6.3, 2.2, 4.1];
    let mut b = cuboid(half.map(|x: f64| -x), half);
    for v in &mut b.vertices {
        let p = *v;
        *v = [0, 1, 2]
            .map(|r| [0.13, -0.21, 0.34][r] + (0..3).map(|c| turn[r][c] * p[c]).sum::<f64>());
    }
    let (sdf, set) = converted(&b, 0.5)?;
    let area = |m: &Mesh| {
        let of = |t: &[u32; 3]| {
            let [p, q, r] = t.map(|i| m.vertices[i as usize]);
            let (u, v) = ([0, 1, 2].map(|k| q[k] - p[k]), [0, 1, 2].map(|k| r[k] - p[k]));
            let n =
                [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            0.5 * n.iter().map(|x| x * x).sum::<f64>().sqrt()
        };
        m.triangles.iter().map(of).sum::<f64>()
    };
    let (whole, bare) = (Contour::new(), Contour::new().with_repair(false));
    let of = |o: &Contour| -> Result<f64> { Ok(area(&dual_contour_with(&set, sdf.meta(), o)?)) };
    let (repaired, unrepaired) = (of(&whole)?, of(&bare)?);
    assert!((repaired - unrepaired).abs() > 1e-6 * repaired, "{repaired} {unrepaired}");
    assert!(near(surface_area(&sdf, Some(&set))?, repaired, 1e-12));
    assert!(near(surface_area_with(&sdf, Some(&set), &whole)?, repaired, 1e-12));
    assert!(near(surface_area_with(&sdf, Some(&set), &bare)?, unrepaired, 1e-12));
    let nets = area(&surface_nets(&sdf)?);
    for o in [&whole, &bare] {
        assert!(near(surface_area_with(&sdf, None, o)?, nets, 1e-12));
    }
    Ok(())
}

/// A box of side 4 with a box of side 2 taken out of its middle has one void, the inner
/// box's volume within 2 %, its bounds within a voxel of the inner box's and its point
/// inside it; the box alone has none; a sphere hollowed to a wall 1 thick has one, the
/// ball of radius 3's volume within 2 % (0.0 % and 0.8 % under, 2026-12-09).
#[test]
fn a_cavity_is_one_void() -> Result {
    let lo = [-2.05, -1.95, -2.1];
    let (outer, _) = converted(&cuboid(lo, lo.map(|x| x + 4.0)), 0.25)?;
    assert!(voids(&outer)?.is_empty());
    let (inner, _) = converted(&cuboid(lo.map(|x| x + 1.0), lo.map(|x| x + 3.0)), 0.25)?;
    let found = voids(&difference(outer, &inner, &Join::new())?)?;
    assert_eq!(found.len(), 1);
    let v = found[0];
    assert!(near(v.volume, 8.0, 0.02), "{}", v.volume);
    assert!(near(v.voxels as f64 * 0.25_f64.powi(3), v.volume, 1e-12));
    for (k, l) in lo.iter().enumerate() {
        assert!((v.bounds[0][k] - (l + 1.0)).abs() <= 0.25, "{:?}", v.bounds);
        assert!((v.bounds[1][k] - (l + 3.0)).abs() <= 0.25, "{:?}", v.bounds);
        assert!(v.point[k] > l + 1.0 && v.point[k] < l + 3.0, "{:?}", v.point);
    }
    let (ball, set) =
        converted(&sphere(4, 4.0, [0.1, 0.2, 0.3]).with_unit(Some("mm".to_owned())), 0.25)?;
    let found = voids(&shell(ball, Some(&set), 1.0, &Options::new())?)?;
    assert_eq!(found.len(), 1);
    let want = 4.0 / 3.0 * PI * 27.0;
    assert!(near(found[0].volume, want, 0.02), "{} for {want}", found[0].volume);
    Ok(())
}

/// A torus of radii 4 and 1.5 holds 2π²·4·1.5² within 1 %, with Hermite data and without
/// (0.4 % and 0.3 % under, 2026-12-09), and has no void: its hole reaches the outside.
#[test]
fn a_torus_holds_its_volume_and_no_void() -> Result {
    let (sdf, set) = converted(&torus(4.0, 1.5, 48).with_unit(Some("mm".to_owned())), 0.25)?;
    let want = 2.0 * PI * PI * 4.0 * 1.5 * 1.5;
    for given in [Some(&set), None] {
        let got = mass_properties(&sdf, given)?.volume;
        assert!(near(got, want, 0.01), "{got} for {want}");
    }
    assert!(voids(&sdf)?.is_empty());
    Ok(())
}

/// An SDF holding nothing inside has no mass properties, its area is zero, and it has no
/// void.
#[test]
fn nothing_inside_is_refused() -> Result {
    let g = grid(1.0, &[[0, 0, 0]], &[], &[])?;
    let empty = Sdf::from_parts(g, meta(1.0, [0.0; 3]))?;
    assert!(matches!(mass_properties(&empty, None), Err(SdfError::Empty)));
    assert!(surface_area(&empty, None)?.abs() < f64::MIN_POSITIVE);
    assert!(voids(&empty)?.is_empty());
    Ok(())
}

/// Two unit voxels wholly inside, at (0, 0, 0) and (1, 1, 0), on a lattice moved by
/// (10, −4, 0.5), worked out by hand (ARCHITECTURE.md §8.7): volume 2, centroid their
/// centres' mean moved with the lattice, and an inertia whose product xy is −Σ x·y about
/// the centroid, −2 · ½ · ½, each cube adding 1/12 of its edge squared about its own axes.
#[test]
fn two_voxels_give_their_hand_worked_mass_properties() -> Result {
    let at = [10.0, -4.0, 0.5];
    let g = grid(3.0, &[[0, 0, 0]], &[], &[([0, 0, 0], -1.0), ([1, 1, 0], -1.0)])?;
    let m = mass_properties(&Sdf::from_parts(g, meta(1.0, at))?, None)?;
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-12;
    assert!(near(m.volume, 2.0), "{}", m.volume);
    assert!(m.centroid.iter().zip([11.0, -3.0, 1.0]).all(|(a, b)| near(*a, b)), "{:?}", m.centroid);
    // About the centroid: Σ x² = Σ y² = 2 (¼ + 1/12), Σ z² = 2/12, Σ x·y = ½.
    let (xx, zz, xy) = (2.0 * (0.25 + 1.0 / 12.0), 2.0 / 12.0, 0.5);
    let trace = 2.0 * xx + zz;
    let want = [[trace - xx, -xy, 0.0], [-xy, trace - xx, 0.0], [0.0, 0.0, trace - zz]];
    for (got, want) in m.inertia.iter().flatten().zip(want.iter().flatten()) {
        assert!(near(*got, *want), "{:?}", m.inertia);
    }
    Ok(())
}

/// An SDF holding no leaf, one tile of a leaf's region inside far from the origin, has a cube's
/// mass properties (ARCHITECTURE.md §8.7): volume 8³, centroid its centre, and inertia
/// 8⁵/6 about each axis through it, the sums taken about the tile as about a first leaf.
#[test]
fn a_tile_far_from_the_origin_keeps_its_inertia() -> Result {
    use brodo::topology::Location;
    use brodo::tree::TileLevel;
    let o = [1 << 28, -(1 << 28), 1 << 27];
    let mut g = grid(1.0, &[], &[(TileLevel::Lower, o)], &[])?;
    let Location::Tile(n, _) = g.topology().locate(o) else { panic!("no tile") };
    g.set_tile(n, -1.0)?;
    let m = mass_properties(&Sdf::from_parts(g, meta(1.0, [0.0; 3]))?, None)?;
    let e = 8.0_f64;
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-12 * b.abs().max(1.0);
    assert!(near(m.volume, e.powi(3)), "{}", m.volume);
    let centre = o.map(|c| f64::from(c) + e / 2.0);
    assert!(m.centroid.iter().zip(centre).all(|(a, b)| near(*a, b)), "{:?}", m.centroid);
    let own = e.powi(5) / 6.0;
    for (i, row) in m.inertia.iter().enumerate() {
        for (j, x) in row.iter().enumerate() {
            let want = if i == j { own } else { 0.0 };
            assert!((x - want).abs() <= 1e-9 * own, "({i}, {j}): {x}");
        }
    }
    Ok(())
}

/// A void reaching past its leaves, worked out by hand (ARCHITECTURE.md §8.7): three
/// leaf-sized regions closed in by leaves of inside voxels, a leaf whose
/// voxels from x = 4 are outside, a region beside it in y holding no node, the background,
/// and a region beside that in x holding a leaf of outside voxels. The void counts
/// 256 + 512 + 512 voxels and fills the box from (0, 8, 8) to (16, 24, 16), the
/// background's region from x = 0 within it, where the box was its leaves' alone; so too
/// moved 64 voxels below the origin along each axis.
#[test]
fn a_void_counts_its_background_and_its_leaves() -> Result {
    use brodo::topology::Location;
    for shift in [0, -64] {
        let at = |o: [i32; 3]| o.map(|c| c + shift);
        let (part, empty, last) = (at([0, 8, 8]), at([0, 16, 8]), at([8, 16, 8]));
        let mut leaves = vec![part, last];
        for x in [-8, 0, 8, 16] {
            for y in [0, 8, 16, 24] {
                for z in [0, 8, 16] {
                    let o = at([x, y, z]);
                    if ![part, empty, last].contains(&o) {
                        leaves.push(o);
                    }
                }
            }
        }
        let mut g = grid(1.0, &leaves, &[], &[])?;
        for o in &leaves {
            let Location::Leaf(n) = g.topology().locate(*o) else { panic!("no leaf at {o:?}") };
            let voxels: Vec<_> = g.topology().leaf_voxels(n)?.collect();
            let outside = |v: [i32; 3]| (*o == part && v[0] >= 4 + shift) || *o == last;
            for (value, v) in g.leaf_mut(n)?.iter_mut().zip(voxels) {
                *value = if outside(v) { 1.0 } else { -1.0 };
            }
        }
        let found = voids(&Sdf::from_parts(g, meta(1.0, [0.0; 3]))?)?;
        assert_eq!(found.len(), 1, "shift {shift}");
        assert_eq!(found[0].voxels, 256 + 512 + 512, "shift {shift}");
        let d = f64::from(shift);
        let want = [[d, 8.0 + d, 8.0 + d], [16.0 + d, 24.0 + d, 16.0 + d]];
        assert_eq!(found[0].bounds, want, "shift {shift}");
    }
    Ok(())
}

/// A cavity of the background alone, its walls leaves holding no voxel outside the solid,
/// is a void: the leaf-sized region at (8, 8, 8) holds no node, and the 26 around it are
/// leaves of inside voxels. It counts 512 voxels and fills its region's box, where it was
/// not found, no voxel of a leaf or a tile carrying its label.
#[test]
fn a_cavity_of_the_background_alone_is_a_void() -> Result {
    let mut leaves = Vec::new();
    for x in [0, 8, 16] {
        for y in [0, 8, 16] {
            for z in [0, 8, 16] {
                if [x, y, z] != [8, 8, 8] {
                    leaves.push([x, y, z]);
                }
            }
        }
    }
    let mut g = grid(1.0, &leaves, &[], &[])?;
    let numbers: Vec<_> = g.topology().leaf_numbers().collect();
    for n in numbers {
        g.leaf_mut(n)?.fill(-1.0);
    }
    let found = voids(&Sdf::from_parts(g, meta(1.0, [0.0; 3]))?)?;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].voxels, 512);
    assert_eq!(found[0].bounds, [[8.0; 3], [16.0; 3]]);
    assert_eq!(found[0].point.map(f64::to_bits), [8.5_f64.to_bits(); 3]);
    Ok(())
}

/// A cavity of the root's background, walled by root tiles, is a void of 4096³ voxels, its
/// box the region's.
#[test]
fn a_cavity_of_the_roots_background_is_a_void() -> Result {
    let mut tiles = Vec::new();
    for x in [0, 4096, 8192] {
        for y in [0, 4096, 8192] {
            for z in [0, 4096, 8192] {
                if [x, y, z] != [4096; 3] {
                    tiles.push((TileLevel::Root, [x, y, z]));
                }
            }
        }
    }
    let g = grid(1.0, &[], &tiles, &[])?;
    let found = voids(&Sdf::from_parts(g, meta(1.0, [0.0; 3]))?)?;
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].voxels, 4096_u64.pow(3));
    assert_eq!(found[0].bounds, [[4096.0; 3], [8192.0; 3]]);
    Ok(())
}
