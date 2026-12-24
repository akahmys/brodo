//! Benchmark tier (TESTING.md §1) for pentola, on brodo's harness (`harness/mod.rs`,
//! ADR-0019, ADR-0063): `cargo bench -p pentola --bench pentola --all-features`, `--record`
//! to record a baseline, `--record NAME` one item's.
//!
//! The workload is the same narrow-band sphere SDF of radius 80 and band ±3 that brodo's
//! benchmark uses, so the moved items are held to their brodo baselines, and colino's
//! sphere of radius 50 converted at a voxel of 1, as colino's benchmark converted it before
//! `label_sphere_r50` moved here (ADR-0064), that conversion's zero set meshed by surface
//! nets, its union with the sphere moved by 50 voxels along x, hard and rounded by 2, four
//! times a run, the sphere's Hermite data meshed by Dual Contouring, and the sphere offset
//! by 4 outwards, opened by 4 and hollowed to a wall 4 thick, from its Hermite data, and
//! the sphere's mass properties, from its voxels and from its Hermite data, and that
//! wall's voids.

use brodo::field::Field;
use brodo::parallel::par_update;
use brodo::topology::Topology;
use brodo::tree::{Coord, TileLevel};
use colino::convert::{Converted, Options, convert};
use colino::hermite::{Produced, hermite};
use colino::mesh::Mesh;
use pentola::analysis::{Connectivity, euler, label};
use pentola::contour::{dual_contour, surface_nets};
use pentola::csg::{Options as Join, union};
use pentola::mass::mass_properties;
use pentola::morphology::{Morphology, dilate, erode};
use pentola::offset::{Options as Offset, offset, opening, shell};
use pentola::sdf::Sdf;
use pentola::solid::Solid;
use pentola::voids::voids;

#[path = "../../brodo/benches/harness/mod.rs"]
mod harness;
use harness::{Failure, Item, repeated};

/// The sphere's radius, and the band its SDF is clamped to.
const RADIUS: i32 = 80;
const BAND: f32 = 3.0;
/// The steps the morphology items dilate and erode by: two leaves' reach.
const STEPS: u32 = 9;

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

fn main() -> Result<(), Failure> {
    harness::run(env!("CARGO_MANIFEST_DIR"), "pentola", Data::new, Data::items)
}

/// The sphere's leaf and tile origins.
fn sphere_regions() -> (Vec<Coord>, Vec<Coord>) {
    let lim = RADIUS + 16;
    let (mut leaves, mut tiles) = (Vec::new(), Vec::new());
    for z in (-lim..lim).step_by(8) {
        for y in (-lim..lim).step_by(8) {
            for x in (-lim..lim).step_by(8) {
                let ds = (0..512).map(|i| distance([x + i % 8, y + i / 8 % 8, z + i / 64]));
                let (lo, hi) = ds.fold((f32::MAX, f32::MIN), |(lo, hi), d| (lo.min(d), hi.max(d)));
                if hi <= -BAND {
                    tiles.push([x, y, z]);
                } else if lo < BAND {
                    leaves.push([x, y, z]);
                }
            }
        }
    }
    (leaves, tiles)
}

fn distance(v: Coord) -> f32 {
    let [x, y, z] = v.map(f64::from);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a distance within the box, far below f32::MAX"
    )]
    let d = ((x * x + y * y + z * z).sqrt() - f64::from(RADIUS)) as f32;
    d
}

fn sphere_topology(leaves: &[Coord], tiles: &[Coord]) -> Result<Topology, Failure> {
    let empty = Topology::new();
    let mut e = empty.edit();
    for v in leaves {
        e.activate(*v)?;
    }
    for v in tiles {
        e.add_tile(TileLevel::Lower, *v)?;
    }
    Ok(e.commit()?.0)
}

fn sphere_field(t: &Topology) -> Result<Field<f32>, Failure> {
    let mut f = Field::new(t, BAND);
    par_update(t, &mut f, |n, values| -> Result<(), Failure> {
        for (voxel, v) in t.leaf_voxels(n)?.zip(values.iter_mut()) {
            *v = distance(voxel).clamp(-BAND, BAND);
        }
        Ok(())
    })?;
    for n in t.tile_numbers().collect::<Vec<_>>() {
        f.set_tile(t, n, -BAND)?;
    }
    Ok(f)
}

/// The data every item reads, built once per child.
struct Data {
    t: Topology,
    f: Field<f32>,
    converted: Converted,
    sdf: Sdf,
    moved: Sdf,
    ball: Solid,
    beside: Solid,
    hermite: Produced,
    hollow: Sdf,
}

impl Data {
    fn new() -> Result<Self, Failure> {
        let (leaves, tiles) = sphere_regions();
        let t = sphere_topology(&leaves, &tiles)?;
        let f = sphere_field(&t)?;
        let ball = sphere(5, 50.0);
        let converted = convert(&ball, &Options::new(1.0))?;
        let data = hermite(&ball, &converted)?;
        let sdf = Sdf::from_converted(converted.clone())?;
        let mut shifted = sphere(5, 50.0);
        for v in &mut shifted.vertices {
            v[0] += 50.0;
        }
        let moved = convert(&shifted, &Options::new(1.0))?;
        let set = hermite(&shifted, &moved)?.set;
        let moved = Sdf::from_converted(moved)?;
        let beside = Solid::from_parts(moved.clone(), set);
        let ball = Solid::from_parts(sdf.clone(), data.set.clone());
        let hollow = shell(sdf.clone(), Some(&data.set), 4.0, &Offset::new())?;
        Ok(Self { t, f, converted, sdf, moved, ball, beside, hermite: data, hollow })
    }

    /// The moved analysis and morphology items (ADR-0063).
    fn items(&self) -> Vec<Item<'_>> {
        let (t, f) = (&self.t, &self.f);
        vec![
            repeated(
                "label",
                1,
                Box::new(|| {
                    Ok(f64::from(label(t, f, |v| v < 0.0, Connectivity::TwentySix)?.count()))
                }),
            ),
            repeated(
                "label_6",
                1,
                Box::new(|| Ok(f64::from(label(t, f, |v| v > 0.0, Connectivity::Six)?.count()))),
            ),
            repeated(
                "euler",
                1,
                Box::new(|| {
                    let chi = euler(t, f, |v| v < 0.0, Connectivity::TwentySix)?;
                    Ok(f64::from(i32::try_from(chi)?))
                }),
            ),
            repeated(
                "dilate",
                1,
                Box::new(|| {
                    Ok(dilate(t, &Morphology::new(Connectivity::TwentySix, STEPS))?.0.leaf_count()
                        as f64)
                }),
            ),
            repeated(
                "erode",
                1,
                Box::new(|| {
                    Ok(erode(t, &Morphology::new(Connectivity::TwentySix, STEPS))?.0.leaf_count()
                        as f64)
                }),
            ),
        ]
        .into_iter()
        .chain(self.sphere_items())
        .collect()
    }

    /// The items on colino's sphere: its labelling, its surface nets and its unions, each
    /// union timing the clone of its first operand too.
    fn sphere_items(&self) -> Vec<Item<'_>> {
        vec![
            repeated(
                "label_sphere_r50",
                1,
                Box::new(|| {
                    let c = &self.converted;
                    Ok(f64::from(
                        label(&c.topology, &c.field, |v| v < 0.0, Connectivity::TwentySix)?.count(),
                    ))
                }),
            ),
            repeated(
                "surface_nets_sphere_r50",
                1,
                Box::new(|| Ok(surface_nets(&self.sdf)?.triangles.len() as f64)),
            ),
            repeated(
                "union_spheres_r50",
                4,
                Box::new(|| {
                    let u = union(self.sdf.clone(), &self.moved, &Join::new())?;
                    Ok(u.grid().topology().leaf_count() as f64)
                }),
            ),
            repeated(
                "round_union_spheres_r50",
                4,
                Box::new(|| {
                    let u = union(self.sdf.clone(), &self.moved, &Join::new().with_round(2.0))?;
                    Ok(u.grid().topology().leaf_count() as f64)
                }),
            ),
            repeated(
                "dual_contour_sphere_r50",
                1,
                Box::new(|| {
                    let h = &self.hermite;
                    Ok(dual_contour(&h.set, &h.meta)?.triangles.len() as f64)
                }),
            ),
        ]
        .into_iter()
        .chain(self.offset_items())
        .collect()
    }

    /// The items offsetting colino's sphere from its Hermite data.
    fn offset_items(&self) -> Vec<Item<'_>> {
        vec![
            repeated(
                "offset_sphere_r50",
                1,
                Box::new(|| {
                    let o = offset(self.sdf.clone(), Some(&self.hermite.set), 4.0, &Offset::new())?;
                    Ok(o.grid().topology().leaf_count() as f64)
                }),
            ),
            repeated(
                "opening_sphere_r50",
                1,
                Box::new(|| {
                    let set = Some(&self.hermite.set);
                    let o = opening(self.sdf.clone(), set, 4.0, &Offset::new())?;
                    Ok(o.grid().topology().leaf_count() as f64)
                }),
            ),
            repeated(
                "shell_sphere_r50",
                1,
                Box::new(|| {
                    let set = Some(&self.hermite.set);
                    let o = shell(self.sdf.clone(), set, 4.0, &Offset::new())?;
                    Ok(o.grid().topology().leaf_count() as f64)
                }),
            ),
            repeated(
                "mass_sphere_r50",
                1,
                Box::new(|| Ok(mass_properties(&self.sdf, None)?.volume)),
            ),
            repeated(
                "mass_hermite_sphere_r50",
                1,
                Box::new(|| Ok(mass_properties(&self.sdf, Some(&self.hermite.set))?.volume)),
            ),
            repeated("voids_shell_r50", 1, Box::new(|| Ok(voids(&self.hollow)?.len() as f64))),
        ]
        .into_iter()
        .chain(self.solid_items())
        .collect()
    }

    /// The items giving a result's Hermite data too, each timing the clone of its first
    /// operand.
    fn solid_items(&self) -> Vec<Item<'_>> {
        let crossings = |s: Solid| s.hermite().crossings().len() as f64;
        vec![
            repeated(
                "solid_union_spheres_r50",
                1,
                Box::new(move || {
                    Ok(crossings(self.ball.clone().union(&self.beside, &Join::new())?))
                }),
            ),
            repeated(
                "solid_offset_sphere_r50",
                1,
                Box::new(move || Ok(crossings(self.ball.clone().offset(4.0, &Offset::new())?))),
            ),
            repeated(
                "solid_shell_sphere_r50",
                1,
                Box::new(move || Ok(crossings(self.ball.clone().shell(4.0, &Offset::new())?))),
            ),
        ]
    }
}
