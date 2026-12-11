//! Paths through code that rests on unsafe code in pentola's dependencies, small enough for
//! Miri (TESTING.md T7, ADR-0008), each on four threads: labelling by each leaf's components
//! (`rayon`'s parallel chunks zipped with a slice), the thin places of a converted mesh
//! (`rayon`'s parallel range collected), and an opening whose Hermite data is rebuilt
//! between its offsets (`rayon`'s parallel iterator collected into a `Result`). They run in the gate as any
//! test; before a milestone closes, Miri runs them under Tree Borrows (TESTING.md §3). Each
//! result is checked against what the input gives, so a path that computes the wrong thing
//! fails here as well as under Miri.

mod meshes;

use brodo::grid::Grid;
use brodo::topology::Location;
use brodo::tree::Coord;
use colino::convert::{Options as Convert, convert};
use colino::hermite::hermite;
use colino::mesh::Mesh;
use meshes::volume;
use pentola::analysis::{Connectivity, Label, label};
use pentola::contour::surface_nets;
use pentola::offset::{Options, opening};
use pentola::report::{ThinKind, report};
use pentola::sdf::Sdf;
use pentola::surface::Surface;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// A grid of `background` with leaves at `leaves` and the voxels `set` given their values.
fn grid(background: f32, leaves: &[Coord], set: &[(Coord, f32)]) -> Result<Grid<f32>> {
    let mut g = Grid::new(background);
    g.edit(|e| leaves.iter().try_for_each(|o| e.activate(*o).map(|_| ())))?;
    for (v, value) in set {
        let Location::Leaf(n) = g.topology().locate(*v) else { panic!("no leaf at {v:?}") };
        let at = g.topology().leaf_voxels(n)?.position(|w| w == *v).unwrap();
        g.leaf_mut(n)?[at] = *value;
    }
    Ok(g)
}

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

fn four_threads<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    rayon::ThreadPoolBuilder::new().num_threads(4).build().unwrap().install(f)
}

/// Two voxels either side of a leaf's face are one component; a voxel alone in each leaf is
/// one more each.
#[test]
fn miri_the_labels_of_three_leaves_are_found_on_four_threads() -> Result {
    let g = grid(
        -1.0,
        &[[0, 0, 0], [8, 0, 0]],
        &[([7, 0, 0], 1.0), ([8, 0, 0], 1.0), ([3, 3, 3], 1.0), ([12, 4, 4], 1.0)],
    )?;
    let (t, f) = (g.topology(), g.field());
    let labels = four_threads(|| label(t, f, |v: f32| v > 0.0, Connectivity::Six))?;
    assert_eq!(labels.count(), 3);
    let at = |v| labels.label_at(t, v);
    let [a, b, c, d] = [at([7, 0, 0])?, at([8, 0, 0])?, at([3, 3, 3])?, at([12, 4, 4])?];
    assert_eq!(a, b);
    assert!(a != c && a != d && c != d, "{a:?} {c:?} {d:?}");
    assert!([a, c, d].iter().all(|l| matches!(l, Label::Component(_))));
    assert_eq!(at([0, 0, 0])?, Label::Excluded);
    Ok(())
}

/// A slab 0.4 thick at voxel size 0.5 is reported thin: under 2h, the least thickness a
/// voxel resolves. It lies within one leaf, so that Miri labels no more.
#[test]
fn miri_a_slab_is_reported_thin_on_four_threads() -> Result {
    let slab = cuboid([1.5; 3], [2.5, 2.5, 1.9]);
    let c = convert(&slab, &Convert::new(0.5))?;
    let r = four_threads(|| report(&slab, &c, &[]))?;
    assert!(r.thin.iter().any(|p| p.kind == ThinKind::Wall), "{:?}", r.thin);
    Ok(())
}

/// A box opened by 0.25 with its Hermite data, the opened surface's Hermite data rebuilt
/// between the two offsets, is a closed surface enclosing no more than the box.
#[test]
fn miri_a_box_opened_with_hermite_data_on_four_threads() -> Result {
    let cube = cuboid([0.0; 3], [2.0; 3]);
    let c = convert(&cube, &Convert::new(0.5))?;
    let set = hermite(&cube, &c)?.set;
    let sdf = Sdf::from_converted(c)?;
    let before = volume(&surface_nets(&sdf)?);
    let opened = four_threads(|| opening(sdf, Some(&set), 0.25, &Options::new()))?;
    let m = surface_nets(&opened)?;
    let s = Surface::of(&m)?;
    assert_eq!((s.open_edges, s.misoriented_edges), (0, 0));
    let after = volume(&m);
    assert!(after > 0.0 && after <= before + 1e-9, "{before} {after}");
    Ok(())
}
