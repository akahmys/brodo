//! Reference tests for Dual Contouring (ARCHITECTURE.md §8.5): its mesh against the shapes
//! colino's Hermite data was made from, the repair against a test of every pair of
//! triangles, each triangle's group against its crossing's, and each refusal.

#[path = "../../colino/tests/common/mod.rs"]
mod common;
mod meshes;

use std::collections::{BTreeMap, BTreeSet};

use brodo::hermite::Hermite;
use brodo::tree::{Axis, Coord};
use colino::convert::{Options, convert};
use colino::hermite::hermite;
use colino::mesh::Mesh;
use meshes::volume;
use pentola::contour::{Options as Contour, dual_contour, dual_contour_with};
use pentola::error::SdfError;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// The box from `lo` to `hi`, its corners turned by `turn` about the origin, its triangles
/// counter-clockwise seen from outside.
fn cuboid(lo: [f64; 3], hi: [f64; 3], turn: [[f64; 3]; 3]) -> Mesh {
    let corner = |k: usize| {
        let p = [0, 1, 2].map(|a| if k >> a & 1 == 0 { lo[a] } else { hi[a] });
        turn.map(|row| row[0] * p[0] + row[1] * p[1] + row[2] * p[2])
    };
    let vertices = (0..8).map(corner).collect();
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
    Mesh::new(vertices, triangles)
}

const IDENTITY: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The Dual Contouring mesh of `mesh`'s Hermite data at voxel size `h`.
fn contoured(mesh: &Mesh, h: f64) -> Result<Mesh> {
    let converted = convert(mesh, &Options::new(h).with_unit(Some("mm".to_owned())))?;
    let produced = hermite(mesh, &converted)?;
    Ok(dual_contour(&produced.set, &produced.meta)?)
}

/// Whether each edge of the triangles is met as often from one end as from the other, as a
/// closed mesh's are.
fn closed(m: &Mesh) -> bool {
    let mut met = std::collections::BTreeMap::new();
    for t in &m.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *met.entry((a.min(b), a.max(b))).or_insert(0_i64) += if a < b { 1 } else { -1 };
        }
    }
    met.values().all(|&n| n == 0)
}

/// V − E + F of a mesh, each edge counted once.
fn euler(m: &Mesh) -> i64 {
    let mut edges = std::collections::BTreeSet::new();
    for t in &m.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            edges.insert((a.min(b), a.max(b)));
        }
    }
    let count = |n: usize| i64::try_from(n).unwrap();
    count(m.vertices.len()) - count(edges.len()) + count(m.triangles.len())
}

/// Whether segment pq crosses triangle t, strictly inside both.
fn pierces(p: [f64; 3], q: [f64; 3], t: [[f64; 3]; 3]) -> bool {
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
    let (dp, dq) = (dot(n, sub(p, t[0])), dot(n, sub(q, t[0])));
    if dp * dq >= 0.0 {
        return false;
    }
    let x = [0, 1, 2].map(|k| p[k] + dp / (dp - dq) * (q[k] - p[k]));
    (0..3).all(|k| dot(n, cross(sub(t[(k + 1) % 3], t[k]), sub(x, t[k]))) > 0.0)
}

/// The pairs of triangles sharing no vertex of which one's edge crosses the other.
fn crossing_pairs(m: &Mesh) -> usize {
    let tri = |t: [u32; 3]| t.map(|i| m.vertices[i as usize]);
    let boxes: Vec<_> = m
        .triangles
        .iter()
        .map(|&t| {
            let p = tri(t);
            let lo = [0, 1, 2].map(|k| p[0][k].min(p[1][k]).min(p[2][k]));
            let hi = [0, 1, 2].map(|k| p[0][k].max(p[1][k]).max(p[2][k]));
            (lo, hi)
        })
        .collect();
    let mut count = 0;
    for (i, &a) in m.triangles.iter().enumerate() {
        for (j, &b) in m.triangles.iter().enumerate().skip(i + 1) {
            if a.iter().any(|v| b.contains(v)) {
                continue;
            }
            let ((alo, ahi), (blo, bhi)) = (boxes[i], boxes[j]);
            if (0..3).any(|k| ahi[k] < blo[k] || bhi[k] < alo[k]) {
                continue;
            }
            let (pa, pb) = (tri(a), tri(b));
            let edge = |p: [[f64; 3]; 3], t, k: usize| pierces(p[k], p[(k + 1) % 3], t);
            if (0..3).any(|k| edge(pa, pb, k) || edge(pb, pa, k)) {
                count += 1;
            }
        }
    }
    count
}

/// A turn by `a` about z, then by `b` about x.
fn turn(a: f64, b: f64) -> [[f64; 3]; 3] {
    let (s, c) = (a.sin(), a.cos());
    let (s2, c2) = (b.sin(), b.cos());
    [[c, -s, 0.0], [s * c2, c * c2, -s2], [s * s2, c * s2, c2]]
}

/// The distance from `p` to the nearest vertex of `m`.
fn nearest_vertex(m: &Mesh, p: [f64; 3]) -> f64 {
    m.vertices
        .iter()
        .map(|v| ((v[0] - p[0]).powi(2) + (v[1] - p[1]).powi(2) + (v[2] - p[2]).powi(2)).sqrt())
        .fold(f64::INFINITY, f64::min)
}

/// A box whose corners lie off the lattice keeps them, axis-aligned or turned, as a sharp
/// corner the normals describe is kept: each within 1e-6 voxels of a vertex, the crossings
/// held in `f32` (the largest seen 2.9e-8 and 3.7e-8, 2026-12-09), the mesh closed, of one
/// piece and the box's volume within 1e-6 of it.
#[test]
fn a_box_keeps_its_corners_turned_or_not() -> Result {
    let (lo, hi) = ([-4.3, -2.7, -3.2], [5.6, 3.1, 2.45]);
    let exact = 9.9 * 5.8 * 5.65;
    for (name, turned) in [("axis-aligned", IDENTITY), ("turned", turn(0.5, 0.3))] {
        let b = cuboid(lo, hi, turned);
        let m = contoured(&b, 1.0)?;
        for c in &b.vertices {
            assert!(nearest_vertex(&m, *c) < 1e-6, "{name}: corner {c:?}");
        }
        assert!(closed(&m), "{name}");
        assert_eq!(euler(&m), 2, "{name}");
        assert!((volume(&m) - exact).abs() < 1e-6 * exact, "{name}: {}", volume(&m));
    }
    Ok(())
}

/// A sphere's vertices lie within h/16 of its radius, the mesh closed, of one piece and
/// within 0.5 % of the sphere mesh's volume (the farthest seen 0.026 h, the volume 0.09 %
/// over, 2026-12-09); a torus's mesh is closed with its tunnel.
#[test]
fn a_sphere_and_a_torus_keep_their_shape() -> Result {
    let (r, h, centre) = (8.0, 0.5, [0.3, 0.1, -0.2]);
    let s = common::sphere(6, r, centre);
    let m = contoured(&s, h)?;
    for v in &m.vertices {
        let d = [0, 1, 2].map(|k| v[k] - centre[k]);
        let off = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() - r;
        assert!(off.abs() < h / 16.0, "{v:?} off by {off}");
    }
    assert!(closed(&m));
    assert_eq!(euler(&m), 2);
    let enclosed = volume(&s);
    assert!((volume(&m) - enclosed).abs() < 0.005 * enclosed, "{} for {enclosed}", volume(&m));
    let t = contoured(&common::torus(3.0, 0.7, 24), 1.0)?;
    assert!(closed(&t));
    assert_eq!(euler(&t), 0);
    Ok(())
}

/// The tetrahedron of corners `p`, its triangles counter-clockwise seen from outside when
/// `p[3]` lies on the side of `p[0]`, `p[1]`, `p[2]` that turns clockwise.
fn tetrahedron(p: [[f64; 3]; 4]) -> Mesh {
    Mesh::new(p.to_vec(), vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]])
}

/// Tetrahedra with edges sharper than the lattice: a wedge, eight pairs of crossing
/// triangles unrepaired, and two of 6000 drawn at random, the repair moving vertices four
/// and five times (seen 2026-12-09). The repair leaves none crossing, and the meshes closed.
#[test]
fn the_repair_leaves_sharp_tetrahedra_no_crossing_triangles() -> Result {
    for p in [
        [[-4.0, -4.0, -4.0], [4.0, -3.0, -4.0], [0.0, 4.0, -4.0], [0.3, 0.2, 4.0]],
        [
            [-3.933_340, 3.029_013, 3.614_470],
            [-2.890_296, 2.314_265, 0.782_991],
            [-2.829_394, 3.094_521, -2.578_368],
            [-1.292_702, 2.127_601, -2.697_749],
        ],
        [
            [1.937_814, -0.794_246, 0.220_769],
            [3.596_838, -1.472_257, -1.954_803],
            [0.163_502, -3.646_884, 0.651_710],
            [-0.440_416, -0.009_300, 1.307_811],
        ],
    ] {
        let t = tetrahedron(p);
        assert!(volume(&t) > 0.0, "{p:?}");
        let m = contoured(&t, 1.0)?;
        assert_eq!(crossing_pairs(&m), 0, "{p:?}");
        assert!(closed(&m), "{p:?}");
    }
    Ok(())
}

/// The groups of `m`'s triangles by the crossed edge each goes round, found from its
/// corners' cells alone: a vertex for each cell around a crossed edge, in the cells' order,
/// and three of an edge's four cells telling which edge. None when a triangle goes round no
/// crossed edge.
fn groups_by_edge(set: &Hermite, m: &Mesh) -> Result<Option<Vec<u32>>> {
    let t = set.topology();
    let mut edges = BTreeMap::new();
    let mut cells = BTreeSet::new();
    for n in t.leaf_numbers() {
        for (axis, a) in Axis::ALL.into_iter().enumerate() {
            for (i, v) in t.leaf_voxels(n)?.enumerate() {
                let Some(c) = set.crossings().get(n, a, i) else { continue };
                edges.insert((axis, v), c.group);
                let (j, k) = ((axis + 1) % 3, (axis + 2) % 3);
                for (dj, dk) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let mut cell = v;
                    cell[j] -= dj;
                    cell[k] -= dk;
                    cells.insert(cell);
                }
            }
        }
    }
    let cells: Vec<Coord> = cells.into_iter().collect();
    assert_eq!(cells.len(), m.vertices.len());
    let group = |t: &[u32; 3]| {
        let c = t.map(|i| cells[i as usize]);
        let top = [0, 1, 2].map(|k| c[0][k].max(c[1][k]).max(c[2][k]));
        let axis = (0..3).find(|&k| c.iter().all(|c| c[k] == top[k]))?;
        edges.get(&(axis, top)).copied()
    };
    Ok(m.triangles.iter().map(group).collect())
}

/// `m` with its triangles in the groups `groups`, named `""`, `face 1`, `face 2` and on.
fn grouped(m: Mesh, groups: Vec<u32>) -> Mesh {
    let most = groups.iter().copied().max().unwrap_or(0);
    let names = (0..=most).map(|g| if g == 0 { String::new() } else { format!("face {g}") });
    m.with_groups(groups, names.collect())
}

/// Each triangle of a box whose faces are named is in the group of the face it lies on, by
/// its normal, and the mesh has the set's names; one face left unnamed stays in group 0.
#[test]
fn a_boxs_triangles_are_in_their_faces_groups() -> Result {
    let groups: Vec<u32> = (0..12).map(|t| t / 2).collect();
    for turned in [IDENTITY, turn(0.5, 0.3)] {
        let b = grouped(cuboid([-4.3, -2.7, -3.2], [5.6, 3.1, 2.45], turned), groups.clone());
        let normal = |m: &Mesh, t: usize| {
            let [a, b, c] = m.triangles[t].map(|i| m.vertices[i as usize]);
            let (u, v) = ([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k]));
            let n =
                [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            n.map(|x| x / l)
        };
        let m = contoured(&b, 1.0)?;
        assert_eq!(m.check_groups(), Ok(()));
        assert_eq!(m.group_names, b.group_names);
        assert_eq!(m.groups.len(), m.triangles.len());
        for t in 0..m.triangles.len() {
            let n = normal(&m, t);
            let face = (0..12).step_by(2).find(|&f| {
                let of = normal(&b, f);
                n[0] * of[0] + n[1] * of[1] + n[2] * of[2] > 0.999
            });
            assert_eq!(face.map(|f| b.group(f)), Some(m.group(t)), "triangle {t}, normal {n:?}");
        }
    }
    Ok(())
}

/// The repair moves vertices and may split a quad the other way, but leaves each triangle
/// with its crossing's group: the wedge the repair moves, each of its faces a group; so too
/// without the repair.
#[test]
fn a_repaired_meshs_triangles_keep_their_crossings_groups() -> Result {
    let p = [[-4.0, -4.0, -4.0], [4.0, -3.0, -4.0], [0.0, 4.0, -4.0], [0.3, 0.2, 4.0]];
    let wedge = grouped(tetrahedron(p), vec![1, 2, 3, 4]);
    let converted = convert(&wedge, &Options::new(1.0).with_unit(Some("mm".to_owned())))?;
    let produced = hermite(&wedge, &converted)?;
    let m = dual_contour(&produced.set, &produced.meta)?;
    assert_eq!(Some(m.groups.clone()), groups_by_edge(&produced.set, &m)?);
    assert_eq!(m.groups.iter().copied().collect::<BTreeSet<_>>(), BTreeSet::from([1, 2, 3, 4]));
    let bare =
        dual_contour_with(&produced.set, &produced.meta, &Contour::new().with_repair(false))?;
    assert_eq!(Some(bare.groups.clone()), groups_by_edge(&produced.set, &bare)?);
    assert_eq!(bare.group_names, m.group_names);
    Ok(())
}

/// A set whose crossings are all in group 0 gives a mesh with no groups and no names,
/// whether or not the set names others.
#[test]
fn a_set_in_group_0_gives_no_groups() -> Result {
    let b = cuboid([-2.3, -2.2, -2.1], [2.4, 2.6, 2.7], IDENTITY);
    let named = b.clone().with_groups(vec![0; 12], vec![String::new(), "unused".to_owned()]);
    let (plain, named) = (contoured(&b, 1.0)?, contoured(&named, 1.0)?);
    assert!(plain.groups.is_empty() && plain.group_names.is_empty());
    assert_eq!(plain, named);
    Ok(())
}

/// Without its repair, Dual Contouring leaves each vertex where its cell's planes meet: on a
/// turned box, one whose repair moves vertices by a tenth of a voxel and more, each within
/// 1e-6 voxels of the box's surface, and closed; by the default settings the mesh is
/// `dual_contour`'s.
#[test]
fn without_its_repair_a_boxs_mesh_lies_on_its_faces() -> Result {
    let (half, at, turned, h) = ([6.3, 2.2, 4.1], [0.13, -0.21, 0.34], turn(0.5, 0.3), 0.5);
    let mut b = cuboid(half.map(|x| -x), half, turned);
    for v in &mut b.vertices {
        *v = [0, 1, 2].map(|k| v[k] + at[k]);
    }
    let converted = convert(&b, &Options::new(h).with_unit(Some("mm".to_owned())))?;
    let produced = hermite(&b, &converted)?;
    let (set, meta) = (&produced.set, &produced.meta);
    let farthest = |m: &Mesh| {
        let off = |v: &[f64; 3]| {
            let d = [0, 1, 2].map(|k| v[k] - at[k]);
            let q = [0, 1, 2].map(|c| (0..3).map(|r| turned[r][c] * d[r]).sum::<f64>().abs());
            let q = [0, 1, 2].map(|c| q[c] - half[c]);
            let out = q.iter().map(|x| x.max(0.0).powi(2)).sum::<f64>().sqrt();
            (out + q[0].max(q[1]).max(q[2]).min(0.0)).abs() / h
        };
        m.vertices.iter().map(off).fold(0.0, f64::max)
    };
    let bare = dual_contour_with(set, meta, &Contour::new().with_repair(false))?;
    assert!(farthest(&bare) < 1e-6, "{}", farthest(&bare));
    assert!(closed(&bare));
    let m = dual_contour(set, meta)?;
    assert!(farthest(&m) > 0.1, "{}: the repair moved no vertex", farthest(&m));
    assert_eq!(dual_contour_with(set, meta, &Contour::new())?, m);
    Ok(())
}

/// Metadata brodo refuses is `Meta`; a transform not one voxel size along each axis and a
/// translation is `Transform`, whether the sizes differ or the axes are turned; the
/// metadata's `extra` is not read.
#[test]
fn each_refusal_is_its_own() -> Result {
    let b = cuboid([-2.3, -2.2, -2.1], [2.4, 2.6, 2.7], IDENTITY);
    let converted = convert(&b, &Options::new(1.0).with_unit(Some("mm".to_owned())))?;
    let produced = hermite(&b, &converted)?;
    let set = &produced.set;
    let mut meta = produced.meta.clone();
    meta.unit = String::new();
    assert_eq!(dual_contour(set, &meta).err(), Some(SdfError::Meta(meta.check().unwrap_err())));
    let mut meta = produced.meta.clone();
    meta.transform[1][1] = 2.0;
    assert_eq!(dual_contour(set, &meta).err(), Some(SdfError::Transform));
    let mut meta = produced.meta.clone();
    meta.transform[0][1] = 0.5;
    assert_eq!(dual_contour(set, &meta).err(), Some(SdfError::Transform));
    let mut meta = produced.meta.clone();
    meta.extra.insert("anything".to_owned(), "else".to_owned());
    let m = dual_contour(set, &meta)?;
    assert!(closed(&m));
    let shifted = {
        let mut meta = produced.meta.clone();
        for row in &mut meta.transform {
            row[3] += 10.0;
        }
        dual_contour(set, &meta)?
    };
    for (a, b) in m.vertices.iter().zip(&shifted.vertices) {
        assert!((0..3).all(|k| (b[k] - a[k] - 10.0).abs() < 1e-12), "{a:?} {b:?}");
    }
    assert_eq!(m.unit.as_deref(), Some("mm"));
    Ok(())
}
