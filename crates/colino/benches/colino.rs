//! Benchmark tier (TESTING.md §1) for colino, on brodo's harness (`harness/mod.rs`,
//! ADR-0019): `cargo bench -p colino --bench colino --all-features`, `--record` to record a
//! baseline, `--record NAME` one item's.
//!
//! The workload is a sphere of radius 50 voxels, the octahedron split five times (8192
//! triangles, edges near 2.5 voxels), converted with a band of 3, and written as binary STL,
//! a hundred times in one run. At a radius of 400 the conversion took 33 s (2026-10-20,
//! ADR-0027); these items watch the same paths at a size that runs in seconds.
//!
//! Hermite data is made from the same conversion, and from the sphere with a cap of 128
//! triangles removed, a hole about 20 voxels across: 537 of its edges hit no triangle
//! (2026-10-25). A hole of 232 triangles changes the signs beyond the band, which Hermite
//! data refuses (ADR-0030). A slab, 320 by 320 by 6 voxels and turned about two axes, is
//! twelve large slanted triangles: its conversion's candidate cells are the triangles'
//! boxes rather than their areas.
//!
//! The holed sphere is also converted, and its Hermite data made, with the parity sign
//! (ADR-0027), whose three line queries per point the winding number's items do not time.
//!
//! A cylinder of radius 10 and height 20 voxels in halves, its side 8192 slivers of aspect
//! near 1300 and its caps fans of slivers from the axis, is converted and its Hermite data
//! made: thin triangles, as meshes of machined parts often have, which the tree's cut
//! decides the speed of (B-030, `spikes/sah/`).
//!
//! The sphere's leaves with no coordinate below zero, about an eighth of them, are converted
//! alone with their Hermite data, the mesh's tree built with them (ADR-0068).

use colino::convert::{Converted, Options, Sign, convert};
use colino::hermite::hermite;
use colino::mesh::Mesh;
use colino::region::Source;
use colino::stl::to_bytes;

#[path = "../../brodo/benches/harness/mod.rs"]
mod harness;
use harness::{Failure, Item, repeated};

/// The octahedron split `levels` times onto a sphere of radius `r`, its centre off the
/// lattice so that no vertex lies on a voxel's boundary.
fn sphere(levels: u32, r: f64) -> Mesh {
    let mut m = Mesh::new(
        vec![
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
        ],
        vec![
            [0, 2, 4],
            [2, 1, 4],
            [1, 3, 4],
            [3, 0, 4],
            [2, 0, 5],
            [1, 2, 5],
            [3, 1, 5],
            [0, 3, 5],
        ],
    )
    .with_unit(Some("millimeter".into()));
    for _ in 0..levels {
        let mut midpoints = std::collections::BTreeMap::new();
        let mut triangles = Vec::with_capacity(m.triangles.len() * 4);
        for [a, b, c] in m.triangles.clone() {
            let mut mid = |u: u32, v: u32| {
                *midpoints.entry((u.min(v), u.max(v))).or_insert_with(|| {
                    let (p, q) = (m.vertices[u as usize], m.vertices[v as usize]);
                    let s = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (p[2] + q[2]) / 2.0];
                    let n = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
                    m.vertices.push(s.map(|x| x / n));
                    u32::try_from(m.vertices.len() - 1).unwrap_or(u32::MAX)
                })
            };
            let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
            triangles.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
        m.triangles = triangles;
    }
    for v in &mut m.vertices {
        *v = v.map(|x| x * r + 0.3);
    }
    m
}

/// The sphere with the triangles whose centre lies above `z` removed.
fn capless(m: &Mesh, z: f64) -> Mesh {
    let mut holed = m.clone();
    let centre_z = |t: &[u32; 3]| t.iter().map(|i| m.vertices[*i as usize][2]).sum::<f64>() / 3.0;
    holed.triangles.retain(|t| centre_z(t) <= z);
    holed
}

/// A box `size` voxels on a side, facing out, turned about x and then z and moved off the
/// lattice.
fn slab(size: [f64; 3]) -> Mesh {
    let (a, b) = (0.5_f64, 0.3_f64);
    let turn = |corner: [f64; 3]| {
        let [x, y, z] = [0, 1, 2].map(|k| (corner[k] - 0.5) * size[k]);
        let (y, z) = (y * a.cos() - z * a.sin(), y * a.sin() + z * a.cos());
        let (x, y) = (x * b.cos() - y * b.sin(), x * b.sin() + y * b.cos());
        [x + 0.3, y + 0.1, z - 0.2]
    };
    let vertices = (0..8).map(|i| turn([0, 1, 2].map(|k| f64::from(i >> k & 1)))).collect();
    // Corner i has bit k set at the high end of axis k; each face's two triangles turn
    // counter-clockwise seen from outside.
    let triangles = vec![
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ];
    Mesh::new(vertices, triangles).with_unit(Some("millimeter".into()))
}

/// A cylinder of radius `r` and height `h` about z, `n` segments, its side one band of
/// slivers and its caps fans of slivers from the axis (`spikes/sah/`).
fn cylinder(r: f64, h: f64, n: u32) -> Mesh {
    let mut vertices = Vec::new();
    for i in 0..n {
        let t = 2.0 * std::f64::consts::PI * f64::from(i) / f64::from(n);
        let (x, y) = (r * t.cos() + 0.3, r * t.sin() + 0.1);
        vertices.push([x, y, -h / 2.0 - 0.2]);
        vertices.push([x, y, h / 2.0 - 0.2]);
    }
    let (lo, hi) = (2 * n, 2 * n + 1);
    vertices.push([0.3, 0.1, -h / 2.0 - 0.2]);
    vertices.push([0.3, 0.1, h / 2.0 - 0.2]);
    let mut triangles = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        triangles.push([2 * i, 2 * j, 2 * j + 1]);
        triangles.push([2 * i, 2 * j + 1, 2 * i + 1]);
        triangles.push([lo, 2 * j, 2 * i]);
        triangles.push([hi, 2 * i + 1, 2 * j + 1]);
    }
    Mesh::new(vertices, triangles).with_unit(Some("millimeter".into()))
}

/// The meshes, and the conversions the Hermite items start from.
struct Data {
    mesh: Mesh,
    converted: Converted,
    /// The origins of the conversion's leaves with no coordinate below zero.
    region: Vec<[i32; 3]>,
    holed: Mesh,
    holed_converted: Converted,
    holed_parity: Converted,
    slab: Mesh,
    slivers: Mesh,
    slivers_converted: Converted,
}

impl Data {
    fn new() -> Result<Self, Failure> {
        let o = Options::new(1.0);
        let mesh = sphere(5, 50.0);
        let converted = convert(&mesh, &o)?;
        let t = &converted.topology;
        let origins = t.leaf_numbers().map(|n| t.leaf_origin(n)).collect::<Result<Vec<_>, _>>()?;
        let region = origins.into_iter().filter(|o| o.iter().all(|c| *c >= 0)).collect();
        let holed = capless(&mesh, 49.0);
        let holed_converted = convert(&holed, &o)?;
        let holed_parity = convert(&holed, &o.with_sign(Sign::Parity))?;
        let slivers = cylinder(10.0, 20.0, 4096);
        let slivers_converted = convert(&slivers, &Options::new(0.5))?;
        Ok(Data {
            mesh,
            converted,
            region,
            holed,
            holed_converted,
            holed_parity,
            slab: slab([320.0, 320.0, 6.0]),
            slivers,
            slivers_converted,
        })
    }

    fn items(&self) -> Vec<Item<'_>> {
        let c = &self.converted;
        vec![
            repeated(
                "convert_sphere_r50",
                1,
                Box::new(|| {
                    Ok(convert(&self.mesh, &Options::new(1.0))?.topology.leaf_count() as f64)
                }),
            ),
            repeated(
                "hermite_sphere_r50",
                1,
                Box::new(|| Ok(hermite(&self.mesh, c)?.unhit as f64)),
            ),
            repeated(
                "hermite_holed_r50",
                1,
                Box::new(|| Ok(hermite(&self.holed, &self.holed_converted)?.unhit as f64)),
            ),
            repeated(
                "convert_holed_r50_parity",
                1,
                Box::new(|| {
                    let o = Options::new(1.0).with_sign(Sign::Parity);
                    Ok(convert(&self.holed, &o)?.topology.leaf_count() as f64)
                }),
            ),
            repeated(
                "hermite_holed_r50_parity",
                1,
                Box::new(|| Ok(hermite(&self.holed, &self.holed_parity)?.unhit as f64)),
            ),
            repeated(
                "convert_slab_320",
                1,
                Box::new(|| {
                    Ok(convert(&self.slab, &Options::new(1.0))?.topology.leaf_count() as f64)
                }),
            ),
            repeated(
                "stl_write_sphere_r50",
                100,
                Box::new(|| Ok(to_bytes(&self.mesh)?.len() as f64)),
            ),
        ]
        .into_iter()
        .chain([self.region_item()])
        .chain(self.sliver_items())
        .collect()
    }

    /// The item on the sphere's region.
    fn region_item(&self) -> Item<'_> {
        repeated(
            "region_sphere_r50",
            1,
            Box::new(|| {
                let source = Source::new(&self.mesh)?;
                let r = source.convert_region(&Options::new(1.0), &self.region)?;
                Ok(source.hermite_region(&r)?.crossings.len() as f64)
            }),
        )
    }

    /// The items on the cylinder of slivers.
    fn sliver_items(&self) -> Vec<Item<'_>> {
        vec![
            repeated(
                "convert_slivers_r10",
                1,
                Box::new(|| {
                    Ok(convert(&self.slivers, &Options::new(0.5))?.topology.leaf_count() as f64)
                }),
            ),
            repeated(
                "hermite_slivers_r10",
                1,
                Box::new(|| Ok(hermite(&self.slivers, &self.slivers_converted)?.unhit as f64)),
            ),
        ]
    }
}

fn main() -> Result<(), Failure> {
    harness::run(env!("CARGO_MANIFEST_DIR"), "colino", Data::new, Data::items)
}
