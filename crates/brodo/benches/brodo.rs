//! Benchmark tier (TESTING.md §1) for brodo, on the shared harness (`harness/mod.rs`,
//! ADR-0019): `cargo bench -p brodo --bench brodo --all-features`, `--record` to record a
//! baseline, `--record NAME` one item's.
//!
//! The workload is a narrow-band sphere SDF of radius 80, the textbook |p| − r clamped to a
//! band of ±3: a leaf where the band passes, an inside tile where all of a leaf's region
//! lies below it. The file items read and write through the operating system's page cache,
//! which the harness's eviction buffer does not empty. The archive's and the `.vdb` items
//! need their features, so the benchmark runs with every feature (TESTING.md T10).

#![expect(
    unsafe_code,
    reason = "mapping a cache file is unsafe: the benchmark keeps its files unchanged while mapped (ADR-0036)"
)]

use std::path::PathBuf;

use brodo::Limits;
use brodo::accessor::ValueAccessor;
#[cfg(feature = "archive")]
use brodo::archive::{self, Encoding, EntryOptions, WriteOptions};
use brodo::cache::{self, CacheEntry, CacheFile};
use brodo::field::Field;
use brodo::frozen::freeze;
use brodo::gather::{GATHER_VOXELS, GhostWidth, gather, gather_wide};
use brodo::levels::{Levels, LevelsAccessor, coarser};
#[cfg(feature = "archive")]
use brodo::meta::Bounds;
use brodo::meta::GridMeta;
use brodo::parallel::par_update;
use brodo::topology::Topology;
use brodo::tree::{Coord, TileLevel};
#[cfg(feature = "vdb")]
use brodo::vdb::{self, Options, VdbEntry};

mod harness;
use harness::{Failure, Item, repeated};

/// The sphere's radius, and the band its SDF is clamped to.
const RADIUS: i32 = 80;
const BAND: f32 = 3.0;
/// Voxels read by the random-access items.
const LOOKUPS: usize = 100_000;
/// The box the region item reads: a fifth of the sphere's leaf bounds along each axis,
/// across the band where it crosses the positive x axis.
#[cfg(feature = "archive")]
const REGION: Bounds = Bounds::Box { min: [61, -19, -19], max: [99, 19, 19] };

fn out_dir() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/bench/brodo")
}

fn main() -> Result<(), Failure> {
    harness::run(env!("CARGO_MANIFEST_DIR"), "brodo", Data::new, Data::items)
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

/// The sphere's leaves as the finer of two levels, over the coarser leaves they refine, each
/// voxel's distance on both.
fn sphere_levels(leaves: &[Coord]) -> Result<(Levels, Vec<Field<f32>>), Failure> {
    let above: Vec<Coord> = leaves.iter().map(|v| coarser(*v, 1)).collect();
    let levels = Levels::of(vec![sphere_topology(&above, &[])?, sphere_topology(leaves, &[])?])?;
    let fields = (0..levels.count()).map(|l| sphere_field(levels.topology(l)?));
    let fields = fields.collect::<Result<Vec<_>, Failure>>()?;
    Ok((levels, fields))
}

/// Voxels spread over the sphere's box by a fixed linear congruential sequence.
fn random_voxels() -> Vec<Coord> {
    let side = 2 * (RADIUS + 16);
    let mut g = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = || {
        g = g.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        i32::try_from((g >> 33) % u64::try_from(side).unwrap_or(1)).unwrap_or(0) - side / 2
    };
    (0..LOOKUPS).map(|_| [next(), next(), next()]).collect()
}

/// The data every item reads, built once per child.
struct Data {
    leaves: Vec<Coord>,
    tiles: Vec<Coord>,
    t: Topology,
    f: Field<f32>,
    voxels: Vec<Coord>,
    levels: Levels,
    on_levels: Vec<Field<f32>>,
    entry: CacheEntry,
    file: PathBuf,
    /// The archive, exact and in 8 bits.
    #[cfg(feature = "archive")]
    archives: [PathBuf; 2],
    /// The `.vdb` file.
    #[cfg(feature = "vdb")]
    vdb: PathBuf,
}

impl Data {
    fn new() -> Result<Self, Failure> {
        let (leaves, tiles) = sphere_regions();
        let t = sphere_topology(&leaves, &tiles)?;
        let f = sphere_field(&t)?;
        let (levels, on_levels) = sphere_levels(&leaves)?;
        let entry = CacheEntry::new(&GridMeta::new("sdf", [1.0; 3], "voxel")?, &t, &f)?;
        let file = out_dir().join("sphere.cache");
        cache::write(&file, std::slice::from_ref(&entry), &cache::WriteOptions::new())?;
        #[cfg(feature = "archive")]
        let archives = Self::archives(&entry)?;
        #[cfg(feature = "vdb")]
        let vdb = out_dir().join("sphere.vdb");
        #[cfg(feature = "vdb")]
        vdb::write(&vdb, &[VdbEntry::new(&GridMeta::new("sdf", [1.0; 3], "voxel")?, &t, &f)?])?;
        Ok(Self {
            leaves,
            tiles,
            t,
            f,
            voxels: random_voxels(),
            levels,
            on_levels,
            entry,
            file,
            #[cfg(feature = "archive")]
            archives,
            #[cfg(feature = "vdb")]
            vdb,
        })
    }

    /// Writes the archives, and refuses to time a region that holds no leaf (PLANNING.md §3).
    #[cfg(feature = "archive")]
    fn archives(entry: &CacheEntry) -> Result<[PathBuf; 2], Failure> {
        let paths = [out_dir().join("sphere.archive"), out_dir().join("sphere-8bit.archive")];
        archive::write(&paths[0], &[(entry, EntryOptions::default())], &WriteOptions::new())?;
        archive::write(
            &paths[1],
            &[(entry, EntryOptions::new(Encoding::EightBit))],
            &WriteOptions::new(),
        )?;
        let region = archive::read_region(&paths[0], 0, REGION, &Limits::new(u64::MAX))?;
        if region.view::<f32>()?.leaves().next().is_none() {
            return Err(Failure::from(std::io::Error::other(
                "the region item's box holds no leaf",
            )));
        }
        Ok(paths)
    }

    /// The items of the Benchmark tier (TESTING.md §1).
    fn items(&self) -> Vec<Item<'_>> {
        let (t, f) = (&self.t, &self.f);
        let items: Vec<Item<'_>> = vec![
            repeated(
                "activation",
                1,
                Box::new(|| Ok(sphere_topology(&self.leaves, &self.tiles)?.leaf_count() as f64)),
            ),
            repeated(
                "random_access_accessor",
                1,
                Box::new(|| {
                    let mut acc = ValueAccessor::new(t, f)?;
                    Ok(self.voxels.iter().map(|v| f64::from(acc.get(*v))).sum())
                }),
            ),
            repeated(
                "random_access_value_at",
                1,
                Box::new(|| self.voxels.iter().map(|v| Ok(f64::from(f.value_at(t, *v)?))).sum()),
            ),
            repeated(
                "leaf_parallel_update",
                32,
                Box::new(|| {
                    let mut out = Field::new(t, 0.0_f32);
                    par_update(t, &mut out, |n, values| -> Result<(), Failure> {
                        for (o, v) in values.iter_mut().zip(f.leaf(t, n)?) {
                            *o = 2.0 * v + 1.0;
                        }
                        Ok(())
                    })?;
                    Ok(f64::from(out.background()))
                }),
            ),
        ];
        let items = items.into_iter().chain(self.levels_items());
        let items = items.chain(self.gather_items()).chain(self.file_items());
        #[cfg(feature = "archive")]
        let items = items.chain(self.archive_items());
        #[cfg(feature = "vdb")]
        let items = items.chain(self.vdb_items());
        items.collect()
    }

    /// A field read across two levels: each voxel of the finer one's leaves in order, and
    /// single voxels at random, most of them answered from level 0 (ADR-0068).
    fn levels_items(&self) -> Vec<Item<'_>> {
        let sum = |acc: &mut LevelsAccessor<'_, f32>, v: Coord| -> Result<f64, Failure> {
            Ok(f64::from(acc.get(1, v)?.1))
        };
        vec![
            repeated(
                "levels_accessor_leaves",
                1,
                Box::new(move || {
                    let mut acc = LevelsAccessor::new(&self.levels, &self.on_levels)?;
                    let fine = self.levels.topology(1)?;
                    let mut out = 0.0;
                    for n in fine.leaf_numbers() {
                        for v in fine.leaf_voxels(n)? {
                            out += sum(&mut acc, v)?;
                        }
                    }
                    Ok(out)
                }),
            ),
            repeated(
                "levels_accessor_random",
                1,
                Box::new(move || {
                    let mut acc = LevelsAccessor::new(&self.levels, &self.on_levels)?;
                    self.voxels.iter().map(|v| sum(&mut acc, *v)).sum()
                }),
            ),
        ]
    }

    /// The gathers: one ghost layer into an array, and three into a `Vec` (ADR-0015).
    fn gather_items(&self) -> Vec<Item<'_>> {
        let (t, f) = (&self.t, &self.f);
        vec![
            repeated(
                "gather",
                1,
                Box::new(|| {
                    let mut g = [0.0_f32; GATHER_VOXELS];
                    let mut sum = 0.0;
                    for n in t.leaf_numbers() {
                        gather(t, f, n, &mut g)?;
                        sum += f64::from(g[GATHER_VOXELS / 2]);
                    }
                    Ok(sum)
                }),
            ),
            repeated(
                "gather_w3",
                1,
                Box::new(|| {
                    let mut g = Vec::new();
                    let mut sum = 0.0;
                    for n in t.leaf_numbers() {
                        gather_wide(t, f, n, GhostWidth::Three, &mut g)?;
                        sum += f64::from(g[GhostWidth::Three.voxels() / 2]);
                    }
                    Ok(sum)
                }),
            ),
        ]
    }

    /// `freeze` and the cache profile's file I/O.
    fn file_items(&self) -> Vec<Item<'_>> {
        vec![
            repeated(
                "freeze",
                8,
                Box::new(|| Ok(freeze(&self.t, &self.f)?.as_bytes().len() as f64)),
            ),
            repeated(
                "cache_write",
                8,
                Box::new(|| {
                    cache::write(
                        &self.file,
                        std::slice::from_ref(&self.entry),
                        &cache::WriteOptions::new(),
                    )?;
                    Ok(0.0)
                }),
            ),
            repeated(
                "cache_read",
                16,
                Box::new(|| {
                    Ok(brodo::cache::read(&self.file, &Limits::new(u64::MAX))?.grids().len() as f64)
                }),
            ),
            repeated(
                "cache_map",
                256,
                Box::new(|| {
                    Ok({
                        // SAFETY: no process changes this benchmark's own files while they are mapped.
                        unsafe { CacheFile::map(&self.file) }
                    }?
                    .grids()
                    .len() as f64)
                }),
            ),
        ]
    }

    /// The archive profile's file I/O (ADR-0016).
    #[cfg(feature = "archive")]
    fn archive_items(&self) -> Vec<Item<'_>> {
        let [exact, _] = &self.archives;
        let written = out_dir().join("sphere-written.archive");
        let mut items = vec![repeated(
            "archive_write",
            1,
            Box::new(move || {
                archive::write(
                    exact,
                    &[(&self.entry, EntryOptions::default())],
                    &WriteOptions::new(),
                )?;
                Ok(0.0)
            }),
        )];
        for (name, encoding) in [
            ("archive_write_binary16", Encoding::Binary16),
            ("archive_write_8bit", Encoding::EightBit),
        ] {
            let path = written.clone();
            items.push(repeated(
                name,
                1,
                Box::new(move || {
                    archive::write(
                        &path,
                        &[(&self.entry, EntryOptions::new(encoding))],
                        &WriteOptions::new(),
                    )?;
                    Ok(0.0)
                }),
            ));
        }
        items.extend(self.archive_read_items());
        items
    }

    /// The archive profile's reads: whole, exact and in 8 bits, and a region (ADR-0016).
    #[cfg(feature = "archive")]
    fn archive_read_items(&self) -> Vec<Item<'_>> {
        let [exact, eight] = &self.archives;
        vec![
            repeated(
                "archive_read",
                8,
                Box::new(move || {
                    Ok(archive::read(exact, &Limits::new(u64::MAX))?.grids().len() as f64)
                }),
            ),
            repeated(
                "archive_read_8bit",
                8,
                Box::new(move || {
                    Ok(archive::read(eight, &Limits::new(u64::MAX))?.grids().len() as f64)
                }),
            ),
            repeated(
                "archive_region",
                8,
                Box::new(move || {
                    let region = archive::read_region(exact, 0, REGION, &Limits::new(u64::MAX))?;
                    Ok(region.view::<f32>()?.leaves().count() as f64)
                }),
            ),
        ]
    }

    /// OpenVDB's file I/O (ADR-0045, ADR-0047): a grid's entry made and written, and the
    /// file read whole.
    #[cfg(feature = "vdb")]
    fn vdb_items(&self) -> Vec<Item<'_>> {
        let (t, f) = (&self.t, &self.f);
        let written = out_dir().join("sphere-written.vdb");
        vec![
            repeated(
                "vdb_write",
                1,
                Box::new(move || {
                    let meta = GridMeta::new("sdf", [1.0; 3], "voxel")?;
                    vdb::write(&written, &[VdbEntry::new(&meta, t, f)?])?;
                    Ok(0.0)
                }),
            ),
            repeated(
                "vdb_read",
                1,
                Box::new(|| {
                    Ok(vdb::read(&self.vdb, &Options::new("voxel", Limits::new(u64::MAX)))?
                        .grids
                        .len() as f64)
                }),
            ),
        ]
    }
}
