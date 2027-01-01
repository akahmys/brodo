//! The narrow-band sphere SDF brodo's and pentola's benchmarks time, included by `#[path]`
//! into pentola's, so that an item moved from one to the other reads the same data.

use brodo::field::Field;
use brodo::parallel::par_update;
use brodo::topology::Topology;
use brodo::tree::{Coord, TileLevel};

use crate::harness::Failure;

/// The sphere's radius, and the band its SDF is clamped to.
pub const RADIUS: i32 = 80;
const BAND: f32 = 3.0;

/// The sphere's leaf and tile origins.
pub fn sphere_regions() -> (Vec<Coord>, Vec<Coord>) {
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

/// The topology of those leaves and tiles.
pub fn sphere_topology(leaves: &[Coord], tiles: &[Coord]) -> Result<Topology, Failure> {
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

/// The SDF on the topology `t`, its tiles inside.
pub fn sphere_field(t: &Topology) -> Result<Field<f32>, Failure> {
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
