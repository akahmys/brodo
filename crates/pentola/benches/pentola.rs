//! Benchmark tier (TESTING.md §1) for pentola, on brodo's harness (`harness/mod.rs`,
//! ADR-0019, ADR-0063): `cargo bench -p pentola --bench pentola --all-features`, `--record`
//! to record a baseline, `--record NAME` one item's.
//!
//! The workload is the same narrow-band sphere SDF of radius 80 and band ±3 that brodo's
//! benchmark uses, so the moved items are held to their brodo baselines.

use brodo::field::Field;
use brodo::parallel::par_update;
use brodo::topology::Topology;
use brodo::tree::{Coord, TileLevel};
use pentola::analysis::{Connectivity, euler, label};
use pentola::morphology::{dilate, erode};

#[path = "../../brodo/benches/harness/mod.rs"]
mod harness;
use harness::{Failure, Item, repeated};

/// The sphere's radius, and the band its SDF is clamped to.
const RADIUS: i32 = 80;
const BAND: f32 = 3.0;
/// The steps the morphology items dilate and erode by: two leaves' reach.
const STEPS: u32 = 9;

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
}

impl Data {
    fn new() -> Result<Self, Failure> {
        let (leaves, tiles) = sphere_regions();
        let t = sphere_topology(&leaves, &tiles)?;
        let f = sphere_field(&t)?;
        Ok(Self { t, f })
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
                Box::new(|| Ok(dilate(t, Connectivity::TwentySix, STEPS)?.0.leaf_count() as f64)),
            ),
            repeated(
                "erode",
                1,
                Box::new(|| Ok(erode(t, Connectivity::TwentySix, STEPS)?.0.leaf_count() as f64)),
            ),
        ]
    }
}
