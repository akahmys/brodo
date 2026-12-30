//! Reference tests for Dual Contouring across levels (ARCHITECTURE.md §8.5): its polygons
//! against those found by looking, for each crossed edge, at every cell that touches its
//! middle; its vertices against each level's contoured whole; and each refusal.

#[path = "../../colino/tests/common/mod.rs"]
mod common;
mod cuboid;
mod meshes;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use brodo::field::Field;
use brodo::hermite::{Crossing, Crossings, Hermite, HermiteLevels};
use brodo::levels::{Levels, octant};
use brodo::meta::GridMeta;
use brodo::topology::{Location, Topology};
use brodo::tree::{Axis, Coord};
use colino::convert::{Options, convert};
use colino::mesh::Mesh;
use cuboid::cuboid;
use meshes::volume;
use pentola::contour::{Options as Contour, dual_contour_levels, dual_contour_with};
use pentola::error::SdfError;
use proptest::prelude::*;

/// A cell of a level, by its lowest corner.
type Cell = (usize, Coord);
/// Whether a leaf's octant of a level is refined: the level, the leaf's origin, the octant.
type Region<'a> = dyn Fn(usize, Coord, usize) -> bool + 'a;

/// A closed shape's Hermite data at 1, 1/2 and 1/4, whole, and its volume.
struct Shape {
    name: &'static str,
    sets: Vec<Hermite>,
    meta: Vec<GridMeta>,
    volume: f64,
}

fn shape(name: &'static str, mesh: &Mesh) -> Shape {
    let of = |h: f64| {
        let made = convert(mesh, &Options::new(h).with_unit(Some("mm".to_owned()))).unwrap();
        let p = colino::hermite::hermite(mesh, &made).unwrap();
        (p.set, p.meta)
    };
    let (sets, meta) = [1.0, 0.5, 0.25].map(of).into_iter().unzip();
    Shape { name, sets, meta, volume: volume(mesh) }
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

/// `m` with its faces, two triangles each, in groups 1 to 6.
fn faced(m: Mesh) -> Mesh {
    let names = (0..7).map(|g| if g == 0 { String::new() } else { format!("face {g}") });
    m.with_groups((0..12).map(|t| 1 + t / 2).collect(), names.collect())
}

/// Two boxes a gap of 0.7 apart, at x from 0.2 to 0.9: a slit thinner than a voxel of 1,
/// which has one lattice point along x in it, or none, by where it lies.
fn slit() -> Mesh {
    let a = cuboid([-5.7, -5.6, -5.4], [0.2, 5.3, 5.8]);
    let b = cuboid([0.9, -5.6, -5.4], [5.6, 5.3, 5.8]);
    let more = b.triangles.iter().map(|t| t.map(|i| i + 8));
    let triangles = a.triangles.iter().copied().chain(more).collect();
    Mesh::new([a.vertices, b.vertices].concat(), triangles)
}

static SHAPES: LazyLock<Vec<Shape>> = LazyLock::new(|| {
    vec![
        shape("sphere", &common::sphere(4, 4.3, [0.3, 0.1, -0.2])),
        shape("torus", &common::torus(4.4, 1.7, 24)),
        shape("box", &faced(cuboid([-6.3, -4.7, -5.2], [5.6, 5.1, 4.45]))),
        shape("turned box", &faced(turned(cuboid([-5.3, -3.7, -4.2], [4.6, 4.1, 3.45])))),
        shape("slit", &slit()),
    ]
});

/// The point at place `p` of the leaf at `o`.
fn point(o: Coord, p: usize) -> Coord {
    let q = i32::try_from(p).unwrap();
    [o[0] + q % 8, o[1] + q / 8 % 8, o[2] + q / 64]
}

/// `s` cut to its leaves at `keep`.
fn cut(s: &Hermite, keep: &BTreeSet<Coord>) -> (Topology, Field<u8>, Crossings) {
    let empty = Topology::new();
    let mut e = empty.edit();
    for o in keep {
        e.activate(*o).unwrap();
    }
    let t = e.commit().unwrap().0;
    let mut signs = Field::new(&t, 0_u8);
    let mut b = Crossings::builder(&t);
    for n in t.leaf_numbers() {
        let Location::Leaf(m) = s.topology().locate(t.leaf_origin(n).unwrap()) else {
            panic!("a leaf of the whole");
        };
        signs.leaf_mut(&t, n).unwrap().copy_from_slice(s.signs().leaf(s.topology(), m).unwrap());
        let [x, y, z] = Axis::ALL.map(|a| {
            (0..512)
                .filter_map(|p| Some((p, s.crossings().get(m, a, p)?)))
                .collect::<Vec<(usize, Crossing)>>()
        });
        b.leaf(n, [&x, &y, &z]).unwrap();
    }
    let crossings = b.build().unwrap();
    (t, signs, crossings)
}

/// The first `count` of a shape's sets as levels, refined where `region` says, each finer one
/// cut to the region and the leaves past its upper sides.
fn levelled(shape: &Shape, count: usize, region: &Region<'_>) -> HermiteLevels {
    let mut marked: BTreeSet<Coord> = BTreeSet::new();
    let (mut topologies, mut masks, mut parts) = (vec![], vec![], vec![]);
    for (l, s) in shape.sets.iter().take(count).enumerate() {
        let whole = s.topology();
        let origins = whole.leaf_numbers().map(|n| whole.leaf_origin(n).unwrap());
        let past = |o: &Coord| {
            (0..8).any(|k| marked.contains(&[0, 1, 2].map(|a| o[a] - 8 * ((k >> a) & 1))))
        };
        let (t, signs, crossings) = if l == 0 {
            (whole.clone(), s.signs().clone(), s.crossings().clone())
        } else {
            cut(s, &origins.filter(past).collect())
        };
        let mut finer = BTreeSet::new();
        let mask: Vec<u8> = t
            .leaf_numbers()
            .map(|n| {
                let o = t.leaf_origin(n).unwrap();
                let mine = |k: &usize| (l == 0 || marked.contains(&o)) && region(l, o, *k);
                let mine: Vec<usize> = (0..8).filter(mine).collect();
                for k in &mine {
                    finer.insert(
                        [0, 1, 2].map(|a| 2 * (o[a] + if k >> a & 1 == 1 { 4 } else { 0 })),
                    );
                }
                mine.iter().fold(0, |m, k| m | 1 << k)
            })
            .collect();
        if l + 1 < count {
            masks.push(mask);
        }
        marked = finer;
        topologies.push(t);
        parts.push((signs, crossings));
    }
    let levels = Levels::new(topologies, masks).unwrap();
    HermiteLevels::new(levels, parts, shape.sets[0].group_names().to_vec()).unwrap()
}

/// Whether voxel `v` of level `l` is refined.
fn refined(set: &HermiteLevels, l: usize, v: Coord) -> bool {
    match set.levels().topology(l).unwrap().locate(v) {
        Location::Leaf(n) => set.levels().refined(l, n).unwrap() >> octant(v) & 1 == 1,
        Location::Tile(..) | Location::Background => false,
    }
}

/// The cells in use that touch the point at `twice` half-voxels of level `l`, found by
/// walking down from every voxel of level 0 that touches it.
fn touching(set: &HermiteLevels, l: usize, twice: Coord) -> BTreeSet<Cell> {
    let last = set.levels().count() - 1;
    // In half-voxels of the finest level, where voxel v of level k is from 2v to 2v + 2, each
    // times 2^(last - k).
    let at = twice.map(|c| i64::from(c) << (last - l));
    let touches = |k: usize, v: Coord| {
        let size = 2_i64 << (last - k);
        (0..3).all(|a| (i64::from(v[a]) * size..=(i64::from(v[a]) + 1) * size).contains(&at[a]))
    };
    let corners = |v: Coord| (0..8).map(move |k| [0, 1, 2].map(|a| v[a] + (k >> a & 1)));
    let low = at.map(|c| i32::try_from(c.div_euclid(2 << last)).unwrap() - 1);
    let mut open: Vec<Cell> = corners(low).map(|v| (0, v)).collect();
    let mut out = BTreeSet::new();
    while let Some((k, v)) = open.pop() {
        if !touches(k, v) {
            continue;
        }
        if refined(set, k, v) {
            open.extend(corners(v.map(|c| 2 * c)).map(|v| (k + 1, v)));
        } else {
            out.insert((k, v));
        }
    }
    out
}

/// Every crossed edge in use as its cells, with its crossing's group: an edge whose middle a
/// cell of its own level touches and no finer one does.
fn polygons(set: &HermiteLevels) -> Vec<(BTreeSet<Cell>, u32)> {
    let mut out = vec![];
    for l in 0..set.levels().count() {
        let t = set.levels().topology(l).unwrap();
        for n in t.leaf_numbers() {
            let o = t.leaf_origin(n).unwrap();
            for (a, axis) in Axis::ALL.into_iter().enumerate() {
                for p in 0..512 {
                    let Some(c) = set.crossings(l).unwrap().get(n, axis, p) else { continue };
                    let mut middle = point(o, p).map(|c| 2 * c);
                    middle[a] += 1;
                    let cells = touching(set, l, middle);
                    if cells.last().unwrap().0 == l {
                        out.push((cells, c.group));
                    }
                }
            }
        }
    }
    out
}

/// Whether each edge of the triangles is met as often from one end as from the other.
fn closed(m: &Mesh) -> bool {
    let mut met = BTreeMap::new();
    for t in &m.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *met.entry((a.min(b), a.max(b))).or_insert(0_i64) += if a < b { 1 } else { -1 };
        }
    }
    met.values().all(|&n| n == 0)
}

/// How the cells of a mesh's polygons lay, for a test to show what it reached.
#[derive(Debug, Default)]
struct Seen {
    /// Polygons of one level; of a coarse cell in whose face the edge lies; of an edge beside
    /// coarse cells, one, two or three; and of cells more than one level apart.
    alone: usize,
    face: usize,
    beside: [usize; 3],
    jump: usize,
    /// Cells beside finer ones, placed by their own crossings, and by the finer ones.
    own: usize,
    lone: usize,
}

/// Checks `m`'s triangles against `polygons`, whose cells in order are its vertices: a
/// polygon of three cells is one triangle, of four two that share a side, each in its group.
fn check_triangles(m: &Mesh, polygons: &[(BTreeSet<Cell>, u32)], seen: &mut Seen) {
    let cells: BTreeSet<Cell> = polygons.iter().flat_map(|p| p.0.iter().copied()).collect();
    let cells: Vec<Cell> = cells.into_iter().collect();
    assert_eq!(cells.len(), m.vertices.len());
    let mut at = 0;
    for (mine, group) in polygons {
        assert!((3..=4).contains(&mine.len()), "{mine:?}");
        let triangles = &m.triangles[at..at + mine.len() - 2];
        let of = |t: &[u32; 3]| t.map(|i| cells[i as usize]);
        let met: BTreeSet<Cell> = triangles.iter().flat_map(of).collect();
        assert_eq!(&met, mine);
        for (t, triangle) in triangles.iter().enumerate() {
            assert_eq!(m.group(at + t), *group);
            assert_eq!(of(triangle).into_iter().collect::<BTreeSet<_>>().len(), 3);
        }
        at += triangles.len();
        let (top, low) = (mine.last().unwrap().0, mine.first().unwrap().0);
        let coarse = mine.iter().filter(|c| c.0 < top).count();
        seen.jump += usize::from(top > low + 1);
        match (coarse, mine.len()) {
            (0, _) => seen.alone += 1,
            (_, 3) => seen.face += 1,
            (n, _) => seen.beside[n - 1] += 1,
        }
    }
    assert_eq!(at, m.triangles.len());
    assert!(closed(m));
}

/// The vertices of a mesh, by cell.
type ByCell = BTreeMap<Coord, [f64; 3]>;

/// The vertices of a level contoured whole, by cell: the four around each crossed edge.
fn whole(shape: &Shape, l: usize) -> ByCell {
    let (set, meta) = (&shape.sets[l], &shape.meta[l]);
    let t = set.topology();
    let mut cells = BTreeSet::new();
    for n in t.leaf_numbers() {
        for (a, axis) in Axis::ALL.into_iter().enumerate() {
            for (p, v) in t.leaf_voxels(n).unwrap().enumerate() {
                if set.crossings().get(n, axis, p).is_some() {
                    for (j, k) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                        let mut c = v;
                        c[(a + 1) % 3] -= j;
                        c[(a + 2) % 3] -= k;
                        cells.insert(c);
                    }
                }
            }
        }
    }
    let m = dual_contour_with(set, meta, &Contour::new().with_repair(false)).unwrap();
    assert_eq!(cells.len(), m.vertices.len());
    cells.into_iter().zip(m.vertices).collect()
}

/// `set` as a set of one level.
fn levelled_alone(set: &Hermite) -> HermiteLevels {
    let levels = Levels::new(vec![set.topology().clone()], vec![]).unwrap();
    let part = (set.signs().clone(), set.crossings().clone());
    HermiteLevels::new(levels, vec![part], set.group_names().to_vec()).unwrap()
}

static WHOLE: LazyLock<Vec<Vec<ByCell>>> =
    LazyLock::new(|| SHAPES.iter().map(|s| (0..3).map(|l| whole(s, l)).collect()).collect());

/// Checks each vertex of the unrepaired `m`: where its level contoured whole has it, or, of a
/// cell none of whose own edges is crossed, no more than half a voxel outside its cell, as a
/// sharp corner's may be.
fn check_vertices(m: &Mesh, which: usize, polygons: &[(BTreeSet<Cell>, u32)], seen: &mut Seen) {
    let mut beside: BTreeMap<Cell, bool> = BTreeMap::new();
    for (mine, _) in polygons {
        let top = mine.last().unwrap().0;
        for c in mine {
            *beside.entry(*c).or_default() |= c.0 < top;
        }
    }
    for (&(l, c), v) in beside.keys().zip(&m.vertices) {
        let finer = beside[&(l, c)];
        if let Some(alone) = WHOLE[which][l].get(&c) {
            assert!((0..3).all(|k| (alone[k] - v[k]).abs() < 1e-9), "{l} {c:?}: {v:?} {alone:?}");
            seen.own += usize::from(finer);
        } else {
            assert!(finer, "{l} {c:?} has a vertex by no crossing");
            let h = 0.5_f64.powi(i32::try_from(l).unwrap());
            let inside = |k: usize| (-0.5..=1.5).contains(&(v[k] / h - f64::from(c[k])));
            assert!((0..3).all(inside), "{l} {c:?}: {v:?}");
            seen.lone += 1;
        }
    }
}

/// A region holding `share` of 16 octants, drawn by `seed`.
fn scattered(seed: u64, share: u64) -> impl Fn(usize, Coord, usize) -> bool {
    move |l, o, k| {
        let mut x = seed ^ (l as u64) << 3 ^ k as u64;
        for c in o {
            x = (x ^ u64::from(c.cast_unsigned())).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            x ^= x >> 29;
        }
        x % 16 < share
    }
}

/// Contours `shape` on `count` levels both ways and checks it whole.
fn check(which: usize, count: usize, region: &Region<'_>, seen: &mut Seen) {
    let shape = &SHAPES[which];
    let set = levelled(shape, count, region);
    let expected = polygons(&set);
    let bare =
        dual_contour_levels(&set, &shape.meta[0], &Contour::new().with_repair(false)).unwrap();
    check_triangles(&bare, &expected, seen);
    check_vertices(&bare, which, &expected, seen);
    assert_eq!(bare.unit.as_ref(), Some(&shape.meta[0].unit));
    let mended = dual_contour_levels(&set, &shape.meta[0], &Contour::new()).unwrap();
    check_triangles(&mended, &expected, &mut Seen::default());
    // Level 0 has no point in the slit, 0.066 of the boxes, and fills it where not refined.
    let most = if shape.name == "slit" { 0.126 } else { 0.06 };
    for m in [&bare, &mended] {
        let off = (volume(m) - shape.volume).abs() / shape.volume;
        assert!(off < most, "{}: {} for {}", shape.name, volume(m), shape.volume);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    /// Whatever octants are refined, the mesh of two levels is closed, and is that of the
    /// cells found by looking at each crossed edge's middle, each vertex where its level
    /// alone puts it.
    #[test]
    fn a_surface_across_two_levels_is_that_of_the_cells_found_by_looking(
        which in 0..5_usize, seed: u64, share in 2..15_u64,
    ) {
        check(which, 2, &scattered(seed, share), &mut Seen::default());
    }

    /// The same of three levels, a place of the finest beside one of the coarsest too.
    #[test]
    fn a_surface_across_three_levels_is_that_of_the_cells_found_by_looking(
        which in 0..5_usize, seed: u64, share in 2..15_u64,
    ) {
        check(which, 3, &scattered(seed, share), &mut Seen::default());
    }
}

/// One region of each shape over three levels meets every way a polygon and a cell can lie.
#[test]
fn every_way_levels_meet_is_reached() {
    let mut seen = Seen::default();
    for which in 0..SHAPES.len() {
        check(which, 3, &scattered(7, 9), &mut seen);
    }
    let Seen { alone, face, beside: [one, two, three], jump, own, lone } = seen;
    for (n, what) in [
        (alone, "within a level"),
        (face, "in a coarse cell's face"),
        (one, "beside one coarse cell"),
        (two, "beside two"),
        (three, "beside three"),
        (jump, "two levels apart"),
        (own, "placed by its own crossings"),
        (lone, "placed by finer ones"),
    ] {
        assert!(n > 0, "none {what}: {seen:?}");
    }
}

/// A set of one level gives the mesh the set alone does, bit by bit, repaired or not; so do
/// levels refined nowhere.
#[test]
fn one_level_alone_gives_the_mesh_of_a_set_alone() {
    for shape in SHAPES.iter() {
        for repair in [false, true] {
            let options = Contour::new().with_repair(repair);
            let (set, meta) = (&shape.sets[0], &shape.meta[0]);
            let expected = dual_contour_with(set, meta, &options).unwrap();
            for set in [levelled_alone(set), levelled(shape, 2, &|_, _, _| false)] {
                let m = dual_contour_levels(&set, meta, &options).unwrap();
                assert_eq!(m, expected, "{}", shape.name);
            }
        }
    }
}

/// Refined whole, a shape gives its finer set's mesh, the vertices within 1e-9.
#[test]
fn levels_refined_whole_give_the_finer_sets_mesh() {
    for shape in SHAPES.iter() {
        let options = Contour::new().with_repair(false);
        let set = levelled(shape, 2, &|_, _, _| true);
        let m = dual_contour_levels(&set, &shape.meta[0], &options).unwrap();
        let fine = dual_contour_with(&shape.sets[1], &shape.meta[1], &options).unwrap();
        assert_eq!(m.triangles, fine.triangles, "{}", shape.name);
        for (a, b) in m.vertices.iter().zip(&fine.vertices) {
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-9), "{}", shape.name);
        }
    }
}

/// A coarse cell none of whose own edges is crossed, both walls of the slit in it, has its
/// vertex by the finer crossings on its faces, each counted once: their planes stand across
/// x, so it lies midway between the walls in x, and at the crossings' mean in y and z.
#[test]
fn a_cell_with_no_crossing_of_its_own_is_placed_by_the_finer_ones() {
    let shape = SHAPES.iter().position(|s| s.name == "slit").unwrap();
    // Refined below z = 0, the cells on it have two crossings on each of their lower face's
    // three finer lines along x, at y of 0, 1/2 and 1.
    let below = |c: Coord| [0.55, f64::from(c[1]) + 0.5, 0.0];
    // Refined below y = 0 too, the cell at the corner has five such lines, at (y, z) of
    // (0, 0), (1/2, 0), (1, 0), (0, 1/2) and (0, 1).
    let corner = |_: Coord| [0.55, 0.3, 0.3];
    let either: &Region<'_> = &|_, o, _| o[1] < 0 || o[2] < 0;
    let under: &Region<'_> = &|_, o, _| o[2] < 0;
    for (region, ys) in [(under, -4..4), (either, 0..1)] {
        let expected = |c| if ys.len() == 1 { corner(c) } else { below(c) };
        let set = levelled(&SHAPES[shape], 2, region);
        let options = Contour::new().with_repair(false);
        let m = dual_contour_levels(&set, &SHAPES[shape].meta[0], &options).unwrap();
        let cells: BTreeSet<Cell> = polygons(&set).into_iter().flat_map(|p| p.0).collect();
        let mut met = 0;
        for ((l, c), v) in cells.into_iter().zip(&m.vertices) {
            if (l, c[0], c[2]) == (0, 0, 0) && ys.contains(&c[1]) {
                let e = expected(c);
                let off = (0..3).map(|k| (v[k] - e[k]).abs()).fold(0.0, f64::max);
                assert!(off < 1e-6, "{c:?}: {v:?} for {e:?}");
                met += 1;
            }
        }
        assert_eq!(met, ys.len());
    }
}

/// Metadata brodo refuses is `Meta`, and a transform not one voxel size along each axis and
/// a translation `Transform`.
#[test]
fn metadata_are_refused_as_a_set_alones_are() {
    let shape = &SHAPES[2];
    let set = levelled(shape, 2, &scattered(7, 9));
    let mut meta = shape.meta[0].clone();
    meta.unit = String::new();
    let refused = dual_contour_levels(&set, &meta, &Contour::new()).err();
    assert_eq!(refused, Some(SdfError::Meta(meta.check().unwrap_err())));
    let mut meta = shape.meta[0].clone();
    meta.transform[1][1] = 2.0;
    let refused = dual_contour_levels(&set, &meta, &Contour::new()).err();
    assert_eq!(refused, Some(SdfError::Transform));
}

/// Level 0 with one point inside at `at`, its six crossings halfway, and the octant holding
/// the point next below along x refined, whose level 1 has no leaf.
fn beside_a_point(at: Coord) -> HermiteLevels {
    let empty = Topology::new();
    let mut e = empty.edit();
    let below = |a: usize| {
        let mut v = at;
        v[a] -= 1;
        v
    };
    for v in [at, below(0), below(1), below(2)] {
        e.activate(v).unwrap();
    }
    let t = e.commit().unwrap().0;
    let mut signs = Field::new(&t, 0_u8);
    let mut b = Crossings::builder(&t);
    let mut masks = vec![];
    for n in t.leaf_numbers() {
        let o = t.leaf_origin(n).unwrap();
        let place = |v: Coord| {
            let d = [0, 1, 2].map(|k| i64::from(v[k]) - i64::from(o[k]));
            let here = d.iter().all(|c| (0..8).contains(c));
            here.then(|| usize::try_from(d[0] + 8 * d[1] + 64 * d[2]).unwrap())
        };
        if let Some(p) = place(at) {
            signs.leaf_mut(&t, n).unwrap()[p] = 1;
        }
        let along = [0, 1, 2].map(|a| {
            let out = |way: f32| {
                let mut normal = [0.0; 3];
                normal[a] = way;
                Crossing::new(0.5, normal, 0)
            };
            let ends = [(place(below(a)), out(-1.0)), (place(at), out(1.0))];
            ends.into_iter().filter_map(|(p, c)| Some((p?, c))).collect::<Vec<_>>()
        });
        b.leaf(n, [&along[0], &along[1], &along[2]]).unwrap();
        masks.push(if place(below(0)).is_some() { 1 << octant(below(0)) } else { 0 });
    }
    let part = (signs, b.build().unwrap());
    let one = Topology::new();
    let finer = (Field::new(&one, 0_u8), Crossings::builder(&one).build().unwrap());
    let levels = Levels::new(vec![t, one], vec![masks]).unwrap();
    HermiteLevels::new(levels, vec![part, finer], vec![]).unwrap()
}

/// A surface leaving a refined region through the plane where the finer level's coordinates
/// end cannot be followed there, and is refused rather than left open.
#[test]
fn a_surface_past_the_finer_levels_range_is_refused() {
    let meta = &SHAPES[0].meta[0];
    let end = 1 << 30;
    let set = beside_a_point([end, 2, 2]);
    let refused = dual_contour_levels(&set, meta, &Contour::new()).err();
    assert_eq!(refused, Some(SdfError::MeshTooLarge));
}
