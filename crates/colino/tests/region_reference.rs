//! Reference tier (TESTING.md §1) for a region converted alone (ARCHITECTURE.md §5.1,
//! ADR-0068): its leaves, values, signs and crossings against the mesh converted whole and
//! cut to the region, bit for bit, on closed shapes by either sign; the same at one and at
//! eight threads; what a region's metadata say; the parts of three levels taken by brodo as
//! one set; and each refusal.

mod boxes;
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use boxes::boxed;
use brodo::field::Field;
use brodo::hermite::{Crossings, HermiteLevels};
use brodo::levels::Levels;
use brodo::meta::SDF_KEY;
use brodo::topology::Topology;
use brodo::tree::{Axis, Coord};
use colino::convert::{Accuracy, Options, Sign, convert};
use colino::distance::Point;
use colino::error::{ConvertError, HermiteError, MeshError};
use colino::hermite::hermite;
use colino::mesh::Mesh;
use colino::region::Source;
use proptest::prelude::*;

/// A crossing's bits: its fraction, its normal, and its group.
type Bits = (u32, [u32; 3], u32);

/// A leaf's data as bits: its distances, its signs, and each axis's crossings by place.
#[derive(Debug, PartialEq)]
struct Leaf {
    sdf: Vec<u32>,
    signs: Vec<u8>,
    crossings: [Vec<Option<Bits>>; 3],
}

/// Every leaf's data, by its origin.
fn leaves(
    t: &Topology,
    sdf: &Field<f32>,
    signs: &Field<u8>,
    crossings: &Crossings,
) -> BTreeMap<Coord, Leaf> {
    let bits =
        |c: brodo::hermite::Crossing| (c.fraction.to_bits(), c.normal.map(f32::to_bits), c.group);
    t.leaf_numbers()
        .map(|n| {
            let leaf = Leaf {
                sdf: sdf.leaf(t, n).unwrap().iter().map(|x| x.to_bits()).collect(),
                signs: signs.leaf(t, n).unwrap().to_vec(),
                crossings: Axis::ALL
                    .map(|a| (0..512).map(|p| crossings.get(n, a, p).map(bits)).collect()),
            };
            (t.leaf_origin(n).unwrap(), leaf)
        })
        .collect()
}

/// The origins of the leaves holding `voxels`, and of those past their upper sides.
fn asked(voxels: &[Coord]) -> BTreeSet<Coord> {
    let origins = voxels.iter().map(|v| v.map(|c| c.div_euclid(8) * 8));
    origins.flat_map(|o| (0..8).map(move |k| [0, 1, 2].map(|a| o[a] + 8 * (k >> a & 1)))).collect()
}

/// A mesh converted whole, and what each of its leaves holds.
struct Whole {
    mesh: Mesh,
    options: Options,
    leaves: BTreeMap<Coord, Leaf>,
}

impl Whole {
    fn new(mesh: Mesh, options: Options) -> Whole {
        let c = convert(&mesh, &options).unwrap();
        let p = hermite(&mesh, &c).unwrap();
        let leaves = leaves(&c.topology, &c.field, p.set.signs(), p.set.crossings());
        Whole { mesh, options, leaves }
    }

    /// Holds the region of `voxels` converted alone to the whole cut to its leaves, and gives
    /// how many leaves it has.
    fn holds(&self, voxels: &[Coord], what: &str) -> usize {
        let source = Source::new(&self.mesh).unwrap();
        let r = source.convert_region(&self.options, voxels).unwrap();
        let h = source.hermite_region(&r).unwrap();
        assert_eq!(r.topology.tile_count(), 0, "{what}");
        let mine = leaves(&r.topology, &r.field, &h.signs, &h.crossings);
        let asked = asked(voxels);
        let cut: BTreeMap<_, _> = self.leaves.iter().filter(|(o, _)| asked.contains(*o)).collect();
        assert_eq!(mine.keys().collect::<Vec<_>>(), cut.keys().copied().collect::<Vec<_>>());
        for (o, leaf) in &mine {
            let whole = cut[o];
            assert!(leaf.sdf == whole.sdf, "{what}: distances of the leaf at {o:?}");
            assert!(leaf.signs == whole.signs, "{what}: signs of the leaf at {o:?}");
            assert!(leaf.crossings == whole.crossings, "{what}: crossings of the leaf at {o:?}");
        }
        mine.len()
    }

    /// The origins of the whole's leaves `keep` takes.
    fn origins(&self, keep: impl Fn(Coord) -> bool) -> Vec<Coord> {
        self.leaves.keys().copied().filter(|o| keep(*o)).collect()
    }
}

/// A mesh of boxes, each given by its corners and whether it faces in.
fn of_boxes(list: &[(Point, Point, bool)]) -> Mesh {
    let (mut vertices, mut triangles) = (vec![], vec![]);
    for (lo, hi, inward) in list {
        let base = u32::try_from(vertices.len()).unwrap();
        let (v, t) = boxed(*lo, *hi, *inward);
        vertices.extend(v);
        triangles.extend(t.iter().map(|t| t.map(|i| i + base)));
    }
    Mesh::new(vertices, triangles).with_unit(Some("millimeter".into()))
}

/// `m`, its triangles in three groups in turn.
fn grouped(m: Mesh) -> Mesh {
    let groups = (0_u32..).take(m.triangles.len()).map(|i| i % 3).collect();
    m.with_groups(groups, vec![String::new(), "a".into(), "b".into()])
}

/// `m` turned by 0.5 about z, then by 0.3 about x.
fn turned(mut m: Mesh) -> Mesh {
    let ((s, c), (s2, c2)) = (0.5_f64.sin_cos(), 0.3_f64.sin_cos());
    for p in &mut m.vertices {
        let [x, y, z] = *p;
        let (u, v) = (c * x - s * y, s * x + c * y);
        *p = [u, c2 * v - s2 * z, s2 * v + c2 * z];
    }
    m
}

/// Closed meshes, consistently oriented: curved, on the lattice's own planes, with a cavity,
/// with a slit thinner than a voxel of 0.5, and of two parts that pass into each other, whose
/// common part is inside by the winding number and outside by parity.
fn shapes() -> Vec<(&'static str, Mesh)> {
    let slit =
        [([-9.7, -9.7, -9.7], [0.3, 9.7, 9.7], false), ([0.6, -9.7, -9.7], [9.7, 9.7, 9.7], false)];
    let hollow = [([-9.3; 3], [9.6; 3], false), ([-4.2; 3], [4.1; 3], true)];
    let overlapping =
        [([-8.3; 3], [2.1, 7.4, 6.2], false), ([-3.4, -5.2, -6.1], [8.7, 9.3, 8.9], false)];
    vec![
        ("torus", grouped(common::torus(10.0, 4.0, 24))),
        ("box on the lattice", grouped(of_boxes(&[([-9.0; 3], [9.0, 8.5, 10.0], false)]))),
        ("turned box", grouped(turned(of_boxes(&[([-8.3, -7.1, -6.4], [7.8, 8.6, 9.2], false)])))),
        ("hollow box", of_boxes(&hollow)),
        ("slit", of_boxes(&slit)),
        ("overlapping boxes", of_boxes(&overlapping)),
    ]
}

/// Whether a leaf, by its origin, is asked for.
type Keep = fn(Coord) -> bool;

const REGIONS: [(&str, Keep); 4] = [
    ("slab", |o| o[0] >= 0 && (o[1] == 0 || o[1] == -8)),
    ("quarter", |o| o[0] < 8 && o[1] >= 0),
    ("scattered leaves", |o| (o[0] / 8 * 73 + o[1] / 8 * 179 + o[2] / 8 * 283).rem_euclid(11) == 0),
    ("everywhere", |_| true),
];

#[test]
fn a_region_alone_has_the_bits_of_the_whole_cut_to_it() {
    for (name, mesh) in shapes() {
        for sign in [Sign::Winding, Sign::Parity] {
            let whole = Whole::new(mesh.clone(), Options::new(0.5).with_sign(sign));
            for (region, keep) in REGIONS {
                let what = format!("{name}, {sign:?}, {region}");
                let n = whole.holds(&whole.origins(keep), &what);
                assert!(n > 0, "{what}: no leaf");
                assert_eq!(n == whole.leaves.len(), region == "everywhere", "{what}: {n} leaves");
            }
        }
    }
}

/// The options a region is given are its own: an origin off the world's lattice, a band of
/// 1 or 5, exact winding numbers, and the parity sign, by which a face turned in, seen
/// otherwise by the winding number, changes nothing.
#[test]
fn a_region_keeps_to_its_options() {
    let mesh = turned(of_boxes(&[([-4.3, -3.1, -5.4], [3.8, 4.6, 4.2], false)]));
    let o = Options::new(0.5).with_origin([0.17, -3.3, 1.01]);
    for (what, o) in [
        ("a band of 1", o.clone().with_band(1)),
        ("a band of 5", o.clone().with_band(5)),
        ("exact winding numbers", o.with_accuracy(Accuracy::Exact)),
    ] {
        let whole = Whole::new(mesh.clone(), o);
        assert!(whole.holds(&whole.origins(|o| o[0] >= 0 && o[2] < 0), what) > 0);
    }

    let mut one_in = mesh;
    for t in &mut one_in.triangles[2..4] {
        t.swap(0, 1);
    }
    let whole = Whole::new(one_in, Options::new(0.5).with_sign(Sign::Parity));
    assert!(whole.holds(&whole.origins(|o| o[0] >= 0), "a face turned in, by parity") > 0);
}

static BOX: LazyLock<Whole> = LazyLock::new(|| {
    let mesh = turned(of_boxes(&[([-8.3, -7.1, -6.4], [7.8, 8.6, 9.2], false)]));
    Whole::new(grouped(mesh), Options::new(0.5))
});

proptest! {
    /// A region given by any voxels, on the surface, deep inside, or away from the mesh, in
    /// any order and more than once.
    #[test]
    fn any_voxels_give_their_leaves(
        voxels in prop::collection::vec([-40..40_i32, -40..40_i32, -40..40_i32], 0..12),
        again in 0..12_usize,
    ) {
        let mut voxels = voxels;
        voxels.extend(voxels.clone().into_iter().take(again));
        BOX.holds(&voxels, "a turned box");
    }
}

#[test]
fn a_source_converts_the_whole_as_the_functions_do() {
    let mesh = grouped(common::sphere(3, 10.0, [0.0; 3]));
    let source = Source::new(&mesh).unwrap();
    for sign in [Sign::Winding, Sign::Parity] {
        let o = Options::new(0.5).with_sign(sign);
        let (a, b) = (source.convert(&o).unwrap(), convert(&mesh, &o).unwrap());
        let (p, q) = (source.hermite(&a).unwrap(), hermite(&mesh, &b).unwrap());
        assert_eq!((&a.meta, a.sign, a.accuracy), (&b.meta, b.sign, b.accuracy));
        assert_eq!(
            (&p.meta, p.unhit, p.set.group_names()),
            (&q.meta, q.unhit, q.set.group_names())
        );
        assert!(a.topology.tile_count() > 0);
        assert_eq!(a.topology.tile_count(), b.topology.tile_count());
        for (m, n) in a.topology.tile_numbers().zip(b.topology.tile_numbers()) {
            assert_eq!(a.topology.tile(m).unwrap(), b.topology.tile(n).unwrap());
        }
        let left = leaves(&a.topology, &a.field, p.set.signs(), p.set.crossings());
        let right = leaves(&b.topology, &b.field, q.set.signs(), q.set.crossings());
        assert!(left == right);
    }
}

#[test]
fn a_region_is_the_same_at_any_thread_count() {
    let mesh = grouped(common::torus(10.0, 4.0, 24));
    let voxels = BOX.origins(|o| o[0] >= 0);
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let source = Source::new(&mesh).unwrap();
            let r = source.convert_region(&Options::new(0.5), &voxels).unwrap();
            let h = source.hermite_region(&r).unwrap();
            (leaves(&r.topology, &r.field, &h.signs, &h.crossings), h.unhit)
        })
    };
    let one = run(1);
    assert!(!one.0.is_empty());
    assert!(one == run(8));
}

/// A region's metadata are the whole's without the convention its field does not keep.
#[test]
fn a_region_does_not_claim_to_be_an_sdf() {
    let mesh = common::sphere(3, 6.0, [0.0; 3]);
    let source = Source::new(&mesh).unwrap();
    let o = Options::new(0.5).with_origin([0.25, 0.0, -1.0]).with_sign(Sign::Parity);
    let r = source.convert_region(&o, &[[10, 0, 0]]).unwrap();
    let mut whole = source.convert(&o).unwrap().meta;
    assert!(whole.extra.remove(SDF_KEY).is_some());
    assert_eq!((&r.meta, r.sign, r.accuracy), (&whole, Sign::Parity, o.accuracy));
}

/// An open mesh's edges with no triangle hit are counted in a region as in the whole.
#[test]
fn unhit_edges_are_counted() {
    let mut mesh = common::sphere(4, 10.0, [0.0; 3]);
    let height = |t: &[u32; 3]| t.iter().map(|i| mesh.vertices[*i as usize][2]).sum::<f64>();
    let kept: Vec<[u32; 3]> =
        mesh.triangles.iter().copied().filter(|t| height(t) / 3.0 <= 9.8).collect();
    assert!(kept.len() < mesh.triangles.len());
    mesh.triangles = kept;
    let source = Source::new(&mesh).unwrap();
    let c = source.convert(&Options::new(0.5)).unwrap();
    let unhit = source.hermite(&c).unwrap().unhit;
    assert!(unhit > 0);
    let all: Vec<Coord> =
        c.topology.leaf_numbers().map(|n| c.topology.leaf_origin(n).unwrap()).collect();
    let count = |voxels: &[Coord]| {
        let r = source.convert_region(&Options::new(0.5), voxels).unwrap();
        source.hermite_region(&r).unwrap().unhit
    };
    assert_eq!(count(&all), unhit);
    let below: Vec<Coord> = all.into_iter().filter(|o| o[2] < 0).collect();
    assert_eq!(count(&below), 0);
}

/// Voxels of 1, 1/2 and 1/4, each finer level laid over the octants whose lowest corner
/// passes `x`, make one set by brodo's rules for levels.
#[test]
fn the_parts_of_three_levels_make_a_set() {
    for (name, mesh) in shapes() {
        for sign in [Sign::Winding, Sign::Parity] {
            let source = Source::new(&mesh).unwrap();
            let options = |h: f64| Options::new(h).with_sign(sign);
            let c = source.convert(&options(1.0)).unwrap();
            let p = source.hermite(&c).unwrap();
            let mut parts = vec![(p.set.signs().clone(), p.set.crossings().clone())];
            let (mut topologies, mut masks) = (vec![c.topology], vec![]);
            let mut held: Option<BTreeSet<Coord>> = None;
            for (h, x) in [(0.5, 0), (0.25, 8)] {
                let above = topologies.last().unwrap();
                let (mut mask, mut finer) = (vec![], BTreeSet::new());
                for n in above.leaf_numbers() {
                    let o = above.leaf_origin(n).unwrap();
                    // A leaf past the region's upper sides is not refined itself.
                    let mine = held.as_ref().is_none_or(|held| held.contains(&o));
                    let at = |k: i32| [0, 1, 2].map(|a| o[a] + 4 * (k >> a & 1));
                    let marked: Vec<i32> = (0..8).filter(|k| mine && at(*k)[0] >= x).collect();
                    finer.extend(marked.iter().map(|k| at(*k).map(|c| 2 * c)));
                    mask.push(marked.iter().fold(0_u8, |m, k| m | 1 << k));
                }
                let voxels: Vec<Coord> = finer.iter().copied().collect();
                let r = source.convert_region(&options(h), &voxels).unwrap();
                let d = source.hermite_region(&r).unwrap();
                assert!(!d.crossings.is_empty(), "{name}, {sign:?}, {h}");
                masks.push(mask);
                topologies.push(r.topology);
                parts.push((d.signs, d.crossings));
                held = Some(finer);
            }
            let levels = Levels::new(topologies, masks).unwrap();
            HermiteLevels::new(levels, parts, mesh.group_names.clone())
                .unwrap_or_else(|e| panic!("{name}, {sign:?}: {e}"));
        }
    }
}

#[test]
fn a_region_with_no_voxel_or_no_surface_has_no_leaf() {
    let source = Source::new(&BOX.mesh).unwrap();
    // None; the middle, over 50 voxels from every side; and far away.
    for voxels in [&[][..], &[[0, 0, 0]], &[[i32::MAX; 3], [i32::MIN; 3]]] {
        let r = source.convert_region(&Options::new(0.125), voxels).unwrap();
        assert_eq!((r.topology.leaf_count(), r.topology.tile_count()), (0, 0), "{voxels:?}");
        let h = source.hermite_region(&r).unwrap();
        assert_eq!((h.crossings.len(), h.unhit), (0, 0));
    }
}

#[test]
fn each_refusal_is_its_own_error() {
    let bad = Mesh::new(vec![[0.0; 3]], vec![[0, 0, 7]]);
    assert!(matches!(Source::new(&bad), Err(MeshError::BadIndex { .. })));

    let mut mesh = common::sphere(1, 6.0, [0.0; 3]);
    mesh.unit = None;
    let source = Source::new(&mesh).unwrap();
    let region = |o: &Options| source.convert_region(o, &[[0; 3]]).map(|r| r.meta.unit);
    let bare = Options::new(0.5);
    assert_eq!(region(&bare), Err(ConvertError::NoUnit));
    let o = bare.with_unit(Some("inch".into()));
    assert_eq!(region(&o), Ok("inch".to_owned()));
    assert!(matches!(region(&o.clone().with_band(0)), Err(ConvertError::BadOption(_))));
    // The mesh reaches beyond the voxel coordinates, though the region does not.
    let small = Options::new(1e-9).with_unit(Some("inch".into()));
    assert_eq!(region(&small), Err(ConvertError::OutOfRange));

    let mut r = source.convert_region(&o, &[[0; 3]]).unwrap();
    r.meta.transform[0][1] = 0.5;
    assert!(matches!(source.hermite_region(&r), Err(HermiteError::Transform)));

    let ungrouped = mesh.clone().with_groups(vec![0], vec![String::new()]);
    let source = Source::new(&ungrouped).unwrap();
    let r = source.convert_region(&o, &[[0; 3]]).unwrap();
    assert!(matches!(source.hermite_region(&r), Err(HermiteError::Mesh(_))));
}
