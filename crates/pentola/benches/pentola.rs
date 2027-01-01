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
use brodo::topology::Topology;
use colino::convert::{Converted, Options, convert};
use colino::hermite::{Produced, hermite};
use pentola::analysis::{Connectivity, euler, label};
use pentola::contour::{dual_contour, surface_nets};
use pentola::csg::{Options as Join, union};
use pentola::mass::mass_properties;
use pentola::morphology::{Morphology, dilate, erode};
use pentola::offset::{Options as Offset, offset, opening, shell};
use pentola::sdf::Sdf;
use pentola::solid::Solid;
use pentola::voids::voids;

#[path = "../../colino/benches/ball/mod.rs"]
mod ball;
#[path = "../../brodo/benches/harness/mod.rs"]
mod harness;
#[path = "../../brodo/benches/sphere/mod.rs"]
mod level_set;
use ball::sphere;
use harness::{Failure, Item, repeated};
use level_set::{sphere_field, sphere_regions, sphere_topology};

/// The steps the morphology items dilate and erode by: two leaves' reach.
const STEPS: u32 = 9;

fn main() -> Result<(), Failure> {
    harness::run(env!("CARGO_MANIFEST_DIR"), "pentola", Data::new, Data::items)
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
