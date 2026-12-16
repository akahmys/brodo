//! Reference tier (TESTING.md §1) for `pentola::sdf` and `pentola::contour`
//! (ARCHITECTURE.md §8.3, ADR-0064): what is taken as an SDF and what is refused, and the
//! surface nets of a grid worked out by hand and of converted meshes whose topology is known.

#[path = "../../colino/tests/common/mod.rs"]
mod common;
mod meshes;
mod sdfs;

use brodo::Limits;
use brodo::cache::CacheEntry;
use brodo::field::{Field, ValueType};
use brodo::grid::Grid;
use brodo::meta::{GridMeta, SDF_KEY};
use brodo::topology::Location;
use brodo::tree::TileLevel;
use colino::convert::{Options, convert};
use common::{sphere, torus};
use pentola::contour::surface_nets;
use pentola::error::{EntryError, SdfError};
use pentola::sdf::Sdf;
use pentola::surface::Surface;

use meshes::volume;
use sdfs::{Result, grid, meta};

/// A conversion is taken with its voxel size and band; its parts come back as they went in.
#[test]
fn a_conversion_is_taken_with_its_voxel_size_and_band() -> Result {
    let mesh = sphere(3, 4.0, [0.1, 0.2, 0.3]).with_unit(Some("mm".to_owned()));
    let c = convert(&mesh, &Options::new(0.5).with_band(4))?;
    let leaves = c.topology.leaf_count();
    let sdf = Sdf::from_converted(c)?;
    assert_eq!((sdf.voxel_size(), sdf.band()), (0.5, 2.0));
    assert_eq!(sdf.meta().unit, "mm");
    let (g, m) = sdf.into_parts();
    assert_eq!(g.topology().leaf_count(), leaves);
    assert!(Sdf::from_parts(g, m).is_ok());
    Ok(())
}

/// An SDF written as a cache file's entry reads back whole; a grid of another value type,
/// one not marked as an SDF and one past the limit are each refused as itself, the first two
/// before thawing.
#[test]
fn an_sdf_is_written_to_a_cache_file_and_read_back() -> Result {
    let mesh = sphere(3, 4.0, [0.1, 0.2, 0.3]).with_unit(Some("mm".to_owned()));
    let sdf = Sdf::from_converted(convert(&mesh, &Options::new(0.5))?)?;
    let mut unmarked = sdf.meta().clone();
    unmarked.extra.clear();
    unmarked.name = "plain".to_owned();
    let t = sdf.grid().topology();
    let entries = [
        sdf.entry()?,
        CacheEntry::new(&unmarked, t, sdf.grid().field())?,
        CacheEntry::new(&unmarked, t, &Field::new(t, 0_u8))?,
    ];
    let file = brodo::cache::from_bytes(&brodo::cache::to_bytes(
        &entries,
        &brodo::cache::WriteOptions::new(),
    )?)?;
    let grids = file.grids();
    let back = Sdf::from_entry(&grids[0], &Limits::new(u64::MAX))?;
    assert_eq!(back.meta(), sdf.meta());
    assert_eq!(back.grid().topology().leaf_count(), t.leaf_count());
    let bytes = |e: &CacheEntry| {
        brodo::cache::to_bytes(std::slice::from_ref(e), &brodo::cache::WriteOptions::new())
    };
    assert_eq!(bytes(&back.entry()?)?, bytes(&entries[0])?);
    let refused = |i: usize, limit: u64| Sdf::from_entry(&grids[i], &Limits::new(limit)).err();
    assert!(matches!(refused(1, u64::MAX), Some(EntryError::Sdf(SdfError::NotSdf))));
    assert!(matches!(refused(2, u64::MAX), Some(EntryError::ValueType(ValueType::U8))));
    assert!(matches!(refused(0, 1), Some(EntryError::Cache(_))));
    // Its value type and its metadata are checked before it is thawed within the limit.
    assert!(matches!(refused(1, 1), Some(EntryError::Sdf(SdfError::NotSdf))));
    assert!(matches!(refused(2, 1), Some(EntryError::ValueType(ValueType::U8))));
    Ok(())
}

/// Each way a grid is not an SDF is refused as itself: no mark or another version, a
/// transform turned, sized apart, flipped or of a size 0, and a background not finite and
/// positive; a translation is taken.
#[test]
fn each_way_of_not_being_an_sdf_is_refused() -> Result {
    let ok = |m: GridMeta, background: f32| Sdf::from_parts(Grid::new(background), m).map(|_| ());
    assert_eq!(ok(meta(0.5, [1.0, -2.0, 3.5]), 1.5), Ok(()));
    let mut unmarked = meta(0.5, [0.0; 3]);
    unmarked.extra.clear();
    assert_eq!(ok(unmarked, 1.5), Err(SdfError::NotSdf));
    let mut old = meta(0.5, [0.0; 3]);
    old.extra.insert(SDF_KEY.to_owned(), "1".to_owned());
    assert_eq!(ok(old, 1.5), Err(SdfError::NotSdf));
    for (row, col, x) in [(0, 1, 0.1), (1, 1, 0.25), (2, 2, -0.5), (0, 0, 0.0), (2, 0, -0.0)] {
        let mut m = meta(0.5, [0.0; 3]);
        m.transform[row][col] = x;
        let want = if (row, col, x) == (2, 0, -0.0) { Ok(()) } else { Err(SdfError::Transform) };
        assert_eq!(ok(m, 1.5), want, "[{row}][{col}] = {x}");
    }
    for b in [0.0, -0.0, -1.5, f32::INFINITY, f32::NAN] {
        assert_eq!(ok(meta(0.5, [0.0; 3]), b), Err(SdfError::Band), "{b}");
    }
    assert_eq!(ok(meta(0.5, [0.0; 3]), f32::MIN_POSITIVE), Ok(()));
    let mut not_finite = meta(0.5, [0.0; 3]);
    not_finite.transform[1][3] = f64::NAN;
    assert!(matches!(ok(not_finite, 1.5), Err(SdfError::Meta(_))));
    // A tile lies wholly inside, below zero; every value is finite.
    let with = |tile: f32, voxel: f32| -> Result<_> {
        let mut g =
            grid(1.5, &[[0, 0, 0]], &[(TileLevel::Lower, [8, 0, 0])], &[([1, 2, 3], voxel)])?;
        let Location::Tile(n, _) = g.topology().locate([8, 0, 0]) else { panic!("no tile") };
        g.set_tile(n, tile)?;
        Ok(Sdf::from_parts(g, meta(0.5, [0.0; 3])).map(|_| ()))
    };
    assert_eq!(with(-1.5, 0.25)?, Ok(()));
    assert_eq!(with(-f32::MIN_POSITIVE, -1.5)?, Ok(()));
    for (tile, voxel) in [
        (0.0, 0.0),
        (-0.0, 0.0),
        (1.5, 0.0),
        (f32::NAN, 0.0),
        (f32::NEG_INFINITY, 0.0),
        (-1.5, f32::NAN),
        (-1.5, f32::INFINITY),
        (-1.5, f32::NEG_INFINITY),
    ] {
        assert_eq!(with(tile, voxel)?, Err(SdfError::Values), "{tile} {voxel}");
    }
    Ok(())
}

/// One voxel inside, worked out by hand (TESTING.md T8): each of the eight cells around it
/// crosses zero at the midpoints of its three edges to it, so its vertex lies a sixth of a
/// voxel from the voxel's centre along each axis, and the six quads make a cube 2/3 of a
/// voxel wide, closed and facing out, in world coordinates and the grid's unit.
#[test]
fn one_voxel_inside_is_a_cube_worked_out_by_hand() -> Result {
    let (h, at) = (2.0, [10.0, -4.0, 0.5]);
    let sdf = Sdf::from_parts(grid(1.0, &[[0, 0, 0]], &[], &[([2, 2, 2], -1.0)])?, meta(h, at))?;
    let m = surface_nets(&sdf)?;
    assert_eq!((m.vertices.len(), m.triangles.len(), m.unit.as_deref()), (8, 12, Some("mm")));
    // Cell 1's vertex lies at 1 + (1 + 1 + 1/2)/3, cell 2's at 2 + (1/2)/3, in indices.
    let (lo, hi) = (1.0 + 2.5 / 3.0, 2.0 + 0.5 / 3.0);
    let world = |i: f64, k: usize| h * (i + 0.5) + at[k];
    let mut want: Vec<[u64; 3]> = (0..8)
        .map(|c: usize| {
            [0, 1, 2].map(|k| world(if c >> k & 1 == 0 { lo } else { hi }, k).to_bits())
        })
        .collect();
    let mut got: Vec<[u64; 3]> = m.vertices.iter().map(|p| p.map(f64::to_bits)).collect();
    want.sort_unstable();
    got.sort_unstable();
    assert_eq!(got, want);
    let s = Surface::of(&m)?;
    assert_eq!(
        (s.vertices, s.edges, s.faces, s.open_edges, s.misoriented_edges),
        (8, 18, 12, 0, 0)
    );
    let side = h * (hi - lo);
    assert!((volume(&m) - side.powi(3)).abs() < 1e-12, "{}", volume(&m));
    Ok(())
}

/// A zero is outside, φ ≥ 0 (ARCHITECTURE.md §8.3): a voxel of zero among positive ones
/// gives no surface, and one voxel inside whose six neighbours across its faces are zero,
/// worked out by hand, crosses zero at those neighbours, so each cell's vertex is the mean
/// of three of them, a third of a voxel from the inside voxel's centre along each axis
/// beyond the cell's corner, and the cube 2/3 of a voxel wide faces out.
#[test]
fn a_zero_is_outside() -> Result {
    let lone =
        Sdf::from_parts(grid(1.0, &[[0, 0, 0]], &[], &[([2, 2, 2], 0.0)])?, meta(1.0, [0.0; 3]))?;
    assert!(surface_nets(&lone)?.triangles.is_empty());
    let mut set = vec![([2, 2, 2], -1.0)];
    for d in [[1, 0, 0], [0, 1, 0], [0, 0, 1]] {
        for sign in [-1, 1] {
            set.push(([0, 1, 2].map(|k| 2 + sign * d[k]), 0.0));
        }
    }
    let sdf = Sdf::from_parts(grid(1.0, &[[0, 0, 0]], &[], &set)?, meta(1.0, [0.0; 3]))?;
    let m = surface_nets(&sdf)?;
    // Cell 1's vertex lies at 1 + (0 + 1 + 1)/3, cell 2's at 2 + (1 + 0 + 0)/3, in indices,
    // as the code sums them, and a voxel's centre half a voxel on.
    let (lo, hi): (f64, f64) = (1.0 + 2.0 / 3.0 + 0.5, 2.0 + 1.0 / 3.0 + 0.5);
    let mut want: Vec<[u64; 3]> = (0..8)
        .map(|c: usize| [0, 1, 2].map(|k| (if c >> k & 1 == 0 { lo } else { hi }).to_bits()))
        .collect();
    let mut got: Vec<[u64; 3]> = m.vertices.iter().map(|p| p.map(f64::to_bits)).collect();
    want.sort_unstable();
    got.sort_unstable();
    assert_eq!(got, want);
    let s = Surface::of(&m)?;
    assert_eq!((s.faces, s.open_edges, s.misoriented_edges), (12, 0, 0));
    assert!((volume(&m) - (hi - lo).powi(3)).abs() < 1e-12, "{}", volume(&m));
    Ok(())
}

/// A sphere and a torus, converted and meshed back, are closed surfaces of Euler
/// characteristic 2 and 0, facing out, each vertex within a quarter of a voxel of the
/// shape's surface and the volume within 2 % of the mesh's (the largest seen 0.083 h and
/// 0.081 h, the volumes 0.3 % and 1.1 % under, 2026-12-09).
#[test]
fn a_sphere_and_a_torus_mesh_back_to_their_topology() -> Result {
    let h = 0.25;
    let ball = sphere(4, 5.0, [0.1, 0.2, 0.3]).with_unit(Some("mm".to_owned()));
    let ring = torus(4.0, 1.5, 48).with_unit(Some("mm".to_owned()));
    let from_ball = |p: [f64; 3]| {
        let d = [p[0] - 0.1, p[1] - 0.2, p[2] - 0.3];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() - 5.0
    };
    let from_ring = |p: [f64; 3]| (p[0].hypot(p[1]) - 4.0).hypot(p[2]) - 1.5;
    for (mesh, euler, distance) in
        [(&ball, 2, &from_ball as &dyn Fn([f64; 3]) -> f64), (&ring, 0, &from_ring)]
    {
        let sdf = Sdf::from_converted(convert(mesh, &Options::new(h))?)?;
        let m = surface_nets(&sdf)?;
        let s = Surface::of(&m)?;
        let chi = i64::try_from(s.vertices)? - i64::try_from(s.edges)? + i64::try_from(s.faces)?;
        assert_eq!((chi, s.open_edges, s.crowded_edges, s.misoriented_edges), (euler, 0, 0, 0));
        let far = m.vertices.iter().map(|p| distance(*p).abs()).fold(0.0, f64::max);
        assert!(far < h / 4.0, "a vertex {far} from the surface");
        let enclosed = volume(mesh);
        assert!((volume(&m) - enclosed).abs() < 0.02 * enclosed, "{} for {enclosed}", volume(&m));
    }
    Ok(())
}

/// Only leaves are meshed: a tile inside beside the background holds a sign change no leaf
/// does, and gives no triangle; a leaf whose next voxel lies past brodo's coordinates is
/// refused, and the leaf before it is not.
#[test]
fn only_leaves_are_meshed_within_brodos_coordinates() -> Result {
    let tile = Sdf::from_parts(
        grid(1.0, &[], &[(TileLevel::Lower, [0, 0, 0])], &[])?,
        meta(1.0, [0.0; 3]),
    )?;
    let m = surface_nets(&tile)?;
    assert_eq!((m.vertices.len(), m.triangles.len()), (0, 0));
    let last = i32::MAX - 7;
    let edge = Sdf::from_parts(grid(1.0, &[[last, 0, 0]], &[], &[])?, meta(1.0, [0.0; 3]))?;
    assert_eq!(surface_nets(&edge).map(|m| m.triangles.len()), Err(SdfError::MeshTooLarge));
    let before = Sdf::from_parts(grid(1.0, &[[last - 8, 0, 0]], &[], &[])?, meta(1.0, [0.0; 3]))?;
    assert_eq!(surface_nets(&before).map(|m| m.triangles.len()), Ok(0));
    Ok(())
}
