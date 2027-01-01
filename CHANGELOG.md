# Changelog

Each version, newest first, with the milestones it closed and every change that breaks a
user (TESTING.md V2, V3). Format versions of the `GridView` layout and the file profiles
are recorded here when they change (V6).

## 3.2.0 (2027-01-01)

Closes P18: local refinement, a region of a grid laid finer as levels of ordinary grids,
from the relation between levels to a closed surface across them; and the workspace
refactored whole, every output unchanged (ADR-0068; TESTING.md V2). It adds to the API and
breaks none of it, and so raises MINOR. What existed in 3.1.1 gives the same values and
writes the same bytes, and the commands of mestolo are as in 3.1.1. The cache, archive and
Hermite formats keep their versions; the two formats of levels are new, each at version 1.

### Added

- brodo's levels of grids, `brodo::levels`: grids each of half the voxel size of the one
  above, the finer laid where a coarse one is not enough, with a leaf's children and parent,
  the faces between levels, and a change of the refined region giving a remap for each level
  (ADR-0068).
- `brodo::levels::LevelsAccessor`: a field on levels read by voxel, from the nearest level
  above where its own holds no leaf, with the level that answered (ADR-0068).
- Levels of grids in a cache file or an archive, format version 1 (docs/formats.md §11),
  under keys beginning `brodo.levels.`; the cache and archive profiles do not change.
- Hermite data on levels of grids, `brodo::hermite::HermiteLevels`, a finer level given only
  where the one above is refined and checked by a rule of its own, and its format, version 1
  (docs/formats.md §12), under keys beginning `brodo.hermite_levels.`. A set alone keeps its
  rules and its bytes.
- pentola's `contour::dual_contour_levels`: the surface of Hermite data on levels as one
  closed mesh, joined across the levels without a gap (ADR-0068).
- colino's `region`: a mesh's region converted alone, its distances and its Hermite data, for
  a finer level of grids, with the bits of the whole converted and cut to it. A
  `region::Source` builds the mesh's tree once for every level, and for the whole's
  conversion and Hermite data (ADR-0068).
- brodo's `error::LevelsError`; `HermiteError` gains `Levels` and `OnLevel`, and `Rule`
  gains `Shared` and `Refined`.

## 3.1.1 (2026-12-26)

Closes no milestone: fixes of 3.1.0, and less time and memory for pentola's offsets and
shells (issues 42 and 43; TESTING.md V2). Nothing breaks a user, and no format version
changes. The API of the four crates and the commands of mestolo are as in 3.1.0.

### Changed

- pentola's offsets, openings, closings and shells given Hermite data take less time and
  memory (issue 42): colino's tree of a mesh's triangles holds each vertex once and is
  built in parallel, the same for any number of threads, and Dual Contouring holds less
  while it makes its mesh. On 3000 cubes, a mesh of 2 916 000 triangles, a shell takes
  1.4 s for 3.7 and 712 MB at its peak for 1022 (2026-12-26, Apple M5). No value changes
  by it.
- A mesh of over some 2³¹ triangles may be refused by colino's conversion and pentola's
  `Nearest::new` as having too many vertices, and Hermite data of more than 2³² − 1
  crossings by Dual Contouring as `MeshTooLarge`.
- pentola's Booleans copy their second operand only where it holds a tile to split: 40 %
  less time for a ball of radius 20 voxels less one of 200, up to 4 % for others measured
  (2026-12-26). No value changes by it.

### Fixed

- A crossing of a `Solid`'s Hermite data on an edge running along the surface could have
  its normal turned into the solid by rounding: 4 of 20302 on a cylinder of 200 sides
  offset by five voxels (issue 43). **Those normals change**; the crossings' places and
  groups, the SDF and the other normals do not. Affects 3.1.0.
- pentola's `Nearest::nearest`, and `within` unbounded, gave a point with an infinite
  coordinate the mesh's first triangle, at an infinite distance, and tested every triangle
  for a point not finite. Both now give nothing at once for one. Affects 3.1.0.

## 3.1.0 (2026-12-25)

Closes P17: a solid's Hermite data follow it through pentola's Booleans, offsets, openings,
closings and shells, so that a result keeps its sharp edges and its faces' names; and Dual
Contouring and the nearest-point search are opened further (issues 38 to 41; TESTING.md
V2). It adds to the API and breaks none of it, and so raises MINOR. Some values of pentola's
offsets, openings, closings and shells change, as below. The API of brodo and colino and the
commands of mestolo are as in 3.0.0, and no format version changes.

### Added

- pentola's `dual_contour` gives both triangles of each crossed edge its crossing's group,
  and the mesh the set's group names, so that a mesh's named faces are found again on its
  Dual Contouring mesh (issue 41; ADR-0064's second amendment of 2026-12-24). A set whose
  crossings are all in group 0 gives the mesh it gave.
- pentola's `contour::Options` and `dual_contour_with`: Dual Contouring without its repair,
  its vertices left where the crossings' planes meet, for a mesh to measure distances from;
  and `mass::surface_area_with`, the area of the mesh those settings give (issue 40;
  ADR-0064's third amendment of 2026-12-24). `dual_contour` and `surface_area` are
  unchanged.
- pentola's `nearest::Nearest`, a search made once over a mesh for the point of it nearest a
  given one, its distance and its triangle, bounded by a distance or not; and
  `offset::offset_from` and `shell_from`, which take one in place of Hermite data (issue 39;
  ADR-0064's amendment of 2026-12-25). `SdfError` gains `Mesh`.
- pentola's `solid::Solid`, an SDF and its Hermite data together: its Booleans, hard,
  rounded and bevelled, offset, opening, closing and shell give both, so that
  `dual_contour` of a result keeps its sharp edges and the names of its faces (ADR-0064's
  second amendment of 2026-12-25). `SdfError` gains `Hermite`.

### Changed

- pentola's `offset`, `opening`, `closing` and `shell`, given Hermite data, measure from its
  Dual Contouring mesh without the repair, which moved the surface off the planes the data
  gives: **their values change** where the repair moved a vertex or split a quad the other
  way (issue 40). Of 108 cases on turned boxes, the largest error against the closed form
  falls in 19, in 14 of them from 0.16 to 0.29 voxels to 10⁻⁷, and rises in 5, from 0.294
  to 0.324 at most. Without Hermite data nothing changes.
- pentola's `offset`, `opening`, `closing` and `shell` look for the surface no farther than
  their values need (issue 39): on a sphere of radius 50 voxels, 2.2 to 2.7 times faster
  (`cargo bench -p pentola`, 2026-12-25). No value changes by it.

### Fixed

- pentola's `offset` keeps a voxel inside whose centre the surface's mesh passes through:
  its distance is at least `f32::MIN_POSITIVE`, as colino's conversion gives it, where it
  was −0.0, which reads as outside (issue 38; ADR-0064's amendment of 2026-12-24). A
  `shell`'s wall takes the same distance. No other value changes.
- pentola's `opening` and `closing`, given Hermite data, were wrong by up to about a voxel
  for a radius below about a third of one: between their two offsets the surface was looked
  for on the operand's other side (ADR-0064's second amendment of 2026-12-25). **Their
  values change** there, and by a rounding, at most 2.4e-7 of the values compared, at a
  radius of half a voxel or more. Without Hermite data nothing changes.

## 3.0.0 (2026-12-16)

Closes P16: settings are taken as structs, by reference; a leaf's table of neighbours is
smaller; values are dilated and eroded along each axis in turn; and cache files and
archives are written front to back, needing no count of entries (issues 33 to 35 and 37;
TESTING.md V2). It breaks users, by the changes below, and so raises MAJOR. The cache and
archive profiles are at format version 3, version 2 still read and written on request
(docs/formats.md §3, §8; V6); a frozen grid's bytes after its tile values must be zero, as
brodo always wrote them, so the `GridView` layout keeps version 2.

### Breaking

- Every setting is taken as a struct (issue 33; ADR-0035's amendment of 2026-12-13):
  - brodo's readers take a `brodo::Limits`, made by `Limits::new(bytes)`, for the
    `limit: u64` of `cache::read`, `archive::read`, `from_bytes`, `list`, `read_region`
    and `region_from_bytes`, and `GridEntry::thaw`; pentola's `Sdf::from_entry` too.
  - `vdb::read` and `vdb::from_bytes` take a `&vdb::Options`, made by
    `Options::new(unit, limits)`; `vdb::read_named` and `vdb::from_bytes_named` are
    removed, a grid chosen by `Options::with_name`.
  - `cache::to_bytes`, `cache::write` and `cache::Writer::create` take a
    `cache::WriteOptions`; `archive::to_bytes`, `archive::write` and
    `archive::Writer::create` an `archive::WriteOptions`, each grid paired with an
    `archive::EntryOptions` and `Writer::push` taking one. `archive::to_bytes_with`,
    `archive::write_with` and `Writer::push_with` are removed.
  - pentola's `dilate`, `erode`, `dilate_values` and `erode_values` take a
    `morphology::Morphology`, made by `Morphology::new(connectivity, steps)`.
- A leaf's table of neighbours holds 112 bytes, not 208 (issue 34; ADR-0014's amendment
  of 2026-12-13), a topology about a third smaller (`spikes/manifest/REPORT.md`):
  - `Topology::neighbours` returns `[Location; 26]` by value, not `&[Location; 26]`.
  - `Topology::manifest` and `manifest::LeafManifest` are removed; `Topology::neighbour`
    gives what lies in one direction, as `LeafManifest::neighbour` did.
- pentola's `dilate_values` and `erode_values` take the extreme by a total order (issue
  35; ADR-0025's amendment of 2026-12-13): a NaN above every number when dilating and
  below when eroding, of two NaNs the one of larger bits, −0 below +0. A voxel among
  whose neighbours are several NaNs, or both zeros, may end with another of them than
  before; no other value changes. 26-connected passes take the extreme along each axis
  in turn, about 3.6 times faster (`spikes/valuesep/REPORT.md`).
- Cache files and archives are written at format version 3, their directory last and
  the count of entries in a last block after it, so that a file is written front to back
  in one pass (issue 37; ADR-0067; docs/formats.md §3, §8):
  - `cache::Writer::create` and `archive::Writer::create` take no count of entries;
    `CacheError::EntryCount` is removed. A writer given fewer entries than it once
    stated is no longer refused: it writes the entries it was given.
  - `cache::StreamWriter` and `archive::StreamWriter` write to any `Write`, a pipe
    among them, with no seek; `finish` gives the writer back.
  - Version 2 is still read. `to_bytes` and `write` write it when asked, by
    `WriteOptions::new().with_version(Version::Two)` (`cache::Version`,
    `archive::Version`); a writer taking entries one by one refuses it,
    `CacheError::Streamed(2)`.
  - A reader of an older brodo refuses a file of version 3,
    `CacheError::UnsupportedVersion(3)`: write version 2 for one.
- `mestolo help` refuses what it does not take (ADR-0050's amendment of 2026-12-14): an
  argument naming no command, `help look`, is refused as `UnknownCommand` and a second
  argument as `Extra`, each with status 2, where both wrote the whole usage and
  succeeded. `help help`, `help -h` and `help --help` write the whole usage.
- `mestolo::run` refuses a `Command` a caller made whose options do not go together, as
  `parse` refuses its command line, by the same errors, where it ignored them: an encoding
  other than `exact` without the archive format, a format version other than 3 without a
  profile, `-o -` with `force` or, for `convert`, without a format, and `HelpOn` naming no
  command (ADR-0050's amendment of 2026-12-15).
- `mestolo convert --skip-unsupported` is refused as `SkipNotVdb`, status 2, where the
  file written is not a `.vdb`, by `--as` or by the output's name, where it was ignored
  (ADR-0050's amendment of 2026-12-15).
- `mestolo --version` and `-V` refuse an argument after them as `Extra`, status 2, where
  they wrote the version and ignored it (ADR-0050's amendment of 2026-12-15).
- The version read is given as the type a writer is told it by, so that a file is written
  back at it (ADR-0067's amendments of 2026-12-14): `CacheFile::version` gives an
  `Option<cache::Version>`, none for a `CacheFile` that `archive::read` or
  `archive::from_bytes` made, where it gave a `u32`, 3 for every archive; the new
  `CacheFile::archive_version` gives such a one's `archive::Version`, and
  `Listing::version` an `archive::Version`. `Version::number` gives the number.
- Settings are taken by reference and are not `Copy` (ADR-0035's amendment of
  2026-12-14), so that one holding memory can be added without a break: every function
  taking a `brodo::Limits`, a `cache::WriteOptions`, an `archive::WriteOptions`, an
  `archive::EntryOptions`, a `colino::mesh::Limits` or a `pentola::morphology::Morphology`
  takes it as `&`, as `vdb::Options`, `colino::convert::Options`, `csg::Options` and
  `offset::Options` already were; the last two, with these six, lose `Copy`. An archive's
  entries stay paired with their `EntryOptions` by value, `&[(&CacheEntry, EntryOptions)]`.
- `colino::mesh::Limits` has no `Default` (ADR-0026's amendment of 2026-12-14): a caller
  chooses its limits, `Limits::new(1 << 26, 1 << 26, 1 << 32)` for those `default` gave.
- `brodo::field::Value` has no zerocopy trait among its bounds (ADR-0029's amendment of
  2026-12-14): zerocopy is in no public bound, and a release of it no longer needs a major
  release of brodo. A value type of your own derives no zerocopy trait; generic code that
  read a `T: Value`'s bytes names zerocopy's traits itself.
- pentola's `label` and `flood_fill` take `meets: impl Fn(T) -> bool + Sync`, as `euler`
  does (ADR-0035's amendment of 2026-12-14), so that labelling may later ask it from
  several threads.
- A view names leaves by the topology's numbers and tiles by their place (ADR-0042's
  amendments of 2026-12-14 and 2026-12-16): `ViewLocation::Leaf` holds a `LeafNumber`;
  `GridView::leaf`, `RegionView::leaf` and `HermiteView::crossing` take a `LeafNumber` and
  `RegionView::leaves` gives one, each where it took or gave a `u32`.
  `ViewLocation::Tile` holds a `view::TilePlace`, the tile's place among the view's tile
  values and its entry in `ViewRegions::tiles`, where it held a `u32`: the thawed
  topology numbers its tiles in another order, that of their origins.
- `brodo::hermite::Crossing` is `#[non_exhaustive]`, made by `Crossing::new(fraction,
  normal, group)` where it was made by a literal; its fields are still read and set
  (ADR-0035's amendment of 2026-12-16).
- `Offset` and `DIRECTIONS` are `brodo::topology::Offset` and `brodo::topology::DIRECTIONS`;
  the module `brodo::manifest` is private (ADR-0014's amendment of 2026-12-14).
- mestolo (ADR-0050's amendment of 2026-12-14):
  - `-` names standard input as the input and standard output as `-o`, where it named a
    file `-`: name such a file `./-`.
  - `info` writes `version: N` after `kind:` for a cache file and an archive. From
    3.0.0 a line keeps its name, its form and its place after the lines before it, and a
    later MINOR may add one: find a fact by its name (ADR-0050's amendment of 2026-12-16).
  - `mestolo::run` takes a second writer, for the grids `convert` names beside a file it
    writes to the first by `-o -`.
  - `args::Convert` holds a `format_version`, and `MestoloError` gains
    `VersionNotProfile`, `StandardOutputFormat` and `ForceStandardOutput`.
  - `convert` of every grid of a `.vdb` holding grids brodo does not read, to any format
    but `.vtu`, is refused, as the new `MestoloError::NotRead`, where they were left out
    without a word; `--skip-unsupported` leaves them out and names each, and is taken with
    `--as cache` and `--as archive`, `SkipNotVdb` refusing it for `.vtu` alone.
    `--skip-unsupported` leaving no grid is refused, as the new `NoneLeft`, where an
    empty `.vdb` was written (ADR-0050's amendment of 2026-12-16).
  - `-h` or `--help` as an option's value, as in `-o -h`, is the value, where it asked for
    the usage.
- colino:
  - Hermite data's crossing at an inside end lying on more than one face, at the mesh's
    edges and corners, takes the face whose normal lies most along the edge, where it took
    the lowest-numbered: its normal, group and the set's bytes change there
    (ADR-0030's amendment of 2026-12-16).
  - A point on a triangle with no area, and on none with area, is signed as any point off
    the mesh, in the conversion and in Hermite data, where it was inside
    (ADR-0027's amendment of 2026-12-16).
  - A 3MF model part whose root is of another namespace, with no `resources` or `build`
    or with two of either, or with an attribute of an undeclared prefix, is refused as
    `ReadError::Model`, where it read, the first as an empty mesh
    (ADR-0026's amendment of 2026-12-16).
- pentola (ADR-0064's amendment of 2026-12-16):
  - `Sdf::from_parts`, `from_entry` and `from_converted` refuse a value that is not finite,
    or a tile not below zero, as the new `SdfError::Values`, where they took it.
  - A void's box holds the background's regions of it, where it was its leaves' and
    tiles' alone.
  - An offset makes leaves of the regions a voxel's diagonal farther from the operand's
    leaves, its values unchanged where they were made before.

### Added

- `brodo::hermite::Crossing::new`.
- `archive::Listing::version`, the listed archive's format version, and
  `CacheFile::archive_version`.
- mestolo writes to standard output by `-o -`, a cache file or an archive one entry at a
  time, `convert` then needing `--as`, and reads standard input as `-`.
- `mestolo convert --format-version 2|3`, with `--as cache` or `--as archive`, writes that
  version, 3 unless given: 2 for a reader of brodo before 3.0.0.

### Fixed

- A frozen grid whose bytes after its tile values, to its last block, are not zero is
  refused as `Inconsistent("padding")`, in a cache file, an archive and a view, where it
  was read, so that one grid has one buffer; brodo never wrote another (docs/formats.md
  §2.5 rule 7; ADR-0038's amendment of 2026-12-16).
- `cache::read` and the readers sharing its way of reading a source that holds more than
  its length says, a pipe or a device, grow the room they read into no further than the
  limit and a block, where it doubled past it, three times the limit at most, and give
  back the room grown past what they read.
- A file whose name is near the longest a name may be, 255 bytes, is written: its hidden
  file is then named `.<process id>.<n>.tmp`, where a name longer than the longest failed.
- A cache file or an archive written entry by entry refuses, at `push`, an entry after
  which the last block would have no place a block number names, where `finish` refused
  the file once every entry was written.
- An archive at a path cut short inside its header is refused as `Inconsistent("length")`,
  as its bytes are, by `list` and `read_region`, where they named `Truncated("header")`.
- `HermiteView::crossing` gives none for a leaf the set has not or a place past 511, as
  `Crossings::get` does, where it was refused as `OtherTopology`; `CrossingsBuilder::leaf`
  refusing a leaf for its count leaves the builder as it was.
- `HermiteError::UnsupportedVersion` writes the version a file states escaped, as every
  string a file holds is written.
- A `.vdb` grid of a voxel size near the ends of an `f64`'s range, 10⁻³⁰⁰ or 10³⁰⁰, is
  read back with it, where its squares overflowed or underflowed and it was refused or
  read changed; a transform whose voxel centre is not finite is refused when written, as
  `VdbError::TooLarge("transform")`, where a file no reader takes was written. A node's
  values are taken one by one as they are read (ADR-0047's amendment of 2026-12-16).
- A sequential colour map over a range wider than an `f64` holds, from `-f64::MAX` to
  `f64::MAX`, draws its values across the range, where every one drew alike and some as
  black.
- colino's conversion holds each candidate cell once a thread, where it held it once for
  each triangle near it: a mesh of many small triangles took memory in proportion to the
  triangles times the band's cells around each. The bytes are unchanged.
- colino reads an OBJ file whose lines end at a lone `\r`, where it read it as one line.
- pentola finds a closed void of the background alone, walled by leaves of inside voxels,
  where `voids` gave none.
- pentola's offset steps from the leaves through the regions it makes, its work following
  them: an inward offset of a large solid took time as its size to the fifth power, and
  one of an operand at the least corner of brodo's coordinates did not end.
- pentola's labelling holds a node's empty places as runs along x: 512 lone leaves are
  labelled in half the time and a third of the memory (ADR-0013's amendment of
  2026-12-16).
- A bevel's reach is worked without a difference of near values: where one length was far
  below the other, it lost its digits and the band's check refused or passed wrongly.
- mestolo's `convert` writes its file before naming the grids `--skip-unsupported` left
  out, so that standard output closed by its reader no longer loses the file.
- mestolo's `slice` takes its automatic colour range from finite values, where an infinity
  drew every value alike.
- mestolo ends with its own status where standard error is closed, where it panicked.
- mestolo's `run` refuses a slice's range or region, made by its caller, as `parse` does,
  and `--skip-unsupported` for `.vtu` before looking at the output.
- mestolo refuses a pipe or a device whose first bytes name no kind once it has read
  them, where it read to its limit first, for ever from `/dev/zero`.
- mestolo reads a pipe or a device, `/dev/stdin` among them, as it reads a file, where it
  refused one as "the file's length is inconsistent", having read its first bytes and then
  opened it again.
- `mestolo slice` draws a grid whose values are all one value too large for a range of one
  about it, such as 10¹⁷, about the floats either side, where it was refused as a bad
  colour map.
- pentola's `Sdf::from_entry` refuses a grid not of `f32` values or not marked as an SDF
  before thawing it, where it thawed it first, so that one past the limit was refused as
  `Cache`.
- pentola's `mass_properties` without Hermite data sums an SDF of no leaf about its first
  tile, not the origin, so that a tile far from the origin keeps its inertia.
- colino's `threemf::from_bytes` refuses a package longer than `limits.bytes`, as
  `threemf::read`, `any::from_bytes` and the other readers do, where it checked only each
  part it expanded.
- colino's `stl::write` replaces its file whole, by a hidden file renamed over it, as
  brodo's writers do, where it wrote in place, so that a write failing partway left the
  old file cut short (ADR-0055's amendment of 2026-12-15).
- colino's ASCII STL reader keeps no more than three corners of a facet's loop while it
  counts them, so that one loop of many vertices holds no more than a triangle's.

## 2.0.1 (2026-12-12)

Closes no milestone: a fix of 2.0.0 alone (TESTING.md V2). Nothing breaks a user, and no
format version changes.

- `colino::stl::from_bytes` and `read` refused an ASCII STL text cut short with
  `ReadError::Unexpected` at word `usize::MAX`, 18446744073709551615, a place no text
  has. The place is now the one after the text's last word, the count of its words, as
  `Unexpected`'s documentation says. Affects 0.3.0 to 2.0.0.

## 2.0.0 (2026-12-11)

Closes P15: topology analysis, morphology and the topology report move to a fourth crate,
`pentola`, which gains operations on signed distance fields; colino's tree cuts by
surface area; mestolo's `info` and command options change (TESTING.md V2). It breaks
users, by the moved paths and the changes below, and so raises MAJOR. No format version
changes; colino writes binary STL, docs/formats.md §10.

### Breaking

- Topology analysis and morphology moved from `brodo` to a fourth crate, `pentola`
  (ADR-0063): `brodo::analysis::*` is now `pentola::analysis::*`,
  `brodo::morphology::*` is now `pentola::morphology::*`, and
  `brodo::error::AnalysisError` is now `pentola::error::AnalysisError`. Users of these
  modules add a dependency on `pentola`.
- `AnalysisError::TooSpread` is removed (issue 32; ADR-0013, ADR-0063): it has not been
  returned since 1.2.0.
- The order of the crates is `brodo`, `colino`, `pentola`, `mestolo`, and the topology
  report moved from `colino` to `pentola` (ADR-0064): `colino::report::*` is now
  `pentola::report::*`, `colino::surface::*` is now `pentola::surface::*`, and
  `colino::error::ReportError` is now `pentola::error::ReportError`. colino's `serde`
  feature is now `pentola`'s, and its `torus` and `vent` examples are `pentola`'s.
- colino's `bvh`, `distance`, `intersect` and `winding` modules left its public API
  (ADR-0064): they serve the conversion and are kept for `pentola` under `#[doc(hidden)]`,
  promising nothing. `colino::winding::Accuracy` is now `colino::convert::Accuracy`.
- mestolo's `Command::Info`, `Slice` and `Convert` each hold a `#[non_exhaustive]`
  struct, `mestolo::args::Info`, `Slice` and `Convert`, built by `new` (issue 31,
  ADR-0050): the slice's options left `Output`'s `drawing`, and `--skip-unsupported` and
  `--encoding` left `Output`, for `Slice` and `Convert`; `Drawing` is removed. The
  command line is unchanged.
- mestolo's `info` writes a line for each set of Hermite data, `hermite: "<name>", <n>
  crossings, groups <names>`, or `refused: <why>`, and an archive's grids an `encoding:`
  line after their type (issue 30, ADR-0050).

### Added

- brodo lists the sets of Hermite data a file holds, `HermiteView::names`, and counts a
  set's crossings, `HermiteView::len` and `is_empty` (ADR-0050); a set read in place is
  made a `Hermite`, which pentola's operations take, by `HermiteView::to_hermite`.
- pentola reads a cache file's or an archive's grid as an SDF, `Sdf::from_entry`, refused
  as `pentola::error::EntryError`, and gives an SDF as an entry to write, `Sdf::entry`
  (ADR-0064).
- colino writes a mesh as binary STL, `colino::stl::to_bytes` and `write`, under the
  `stl` feature, its bytes docs/formats.md §10's; a vertex it cannot write is refused by
  the new `colino::error::WriteError` (ADR-0064).
- pentola takes a narrow-band SDF as `pentola::sdf::Sdf`, from a colino conversion or from
  a grid and its metadata, and gives its zero set as a mesh by surface nets,
  `pentola::contour::surface_nets`; what it refuses is `pentola::error::SdfError`
  (ADR-0064).
- pentola joins two SDFs by `pentola::csg::union`, `difference` and `intersection`, hard,
  blended by a rolling ball or chamfered by a bevel (`pentola::csg::Options`), refused
  as `SdfError` on different lattices, a join past the band or a root-sized tile
  (ADR-0064).
- pentola gives Hermite data's surface as a mesh by Dual Contouring with its repair,
  `pentola::contour::dual_contour`, keeping the sharp edges and corners the crossings'
  normals describe (ADR-0064).
- pentola offsets an SDF, `pentola::offset::offset`, opens and closes it, `opening`
  and `closing`, and hollows it to a wall, `shell`, by the distance to Dual Contouring's mesh of its Hermite data when given
  and to its surface nets mesh otherwise (`pentola::offset::Options`); more regions than
  allowed are refused as `SdfError::OverBudget` (ADR-0064).
- pentola measures an SDF, `pentola::mass::mass_properties` giving its volume, centroid
  and inertia, from Dual Contouring's mesh of its Hermite data when given, and
  `surface_area` its surface's area, and finds its closed voids,
  `pentola::voids::voids` (ADR-0064).

### Changed

- mestolo ends quietly, with status 0, when its standard output is closed by its reader,
  as by `head`, where it reported a broken pipe and failed (ADR-0050).
- colino's tree over a mesh's triangles cuts each node by the surface area heuristic,
  binned by 16 per axis, where it cut at the median (issue 29, ADR-0027): a conversion
  and Hermite data of thin triangles take less time, building the tree more. Distances
  and crossings are unchanged; a sign by winding number may differ where the number lies
  near 1/2, on an open mesh, and with it the bytes of the grid or Hermite data written.

## 1.5.0 (2026-12-08)

Closes P14: faster and smaller across brodo and colino without breaking a user or
changing the bytes of a written file (TESTING.md V2). No format version changes.

- colino's `convert` finds signs only for the leaves it keeps in the band, the bytes it
  writes unchanged (issue 18).
- brodo's nodes find a child from a table of counts before each mask word: random access
  takes less than half its time, and an upper node 1 KiB more memory (issue 19).
- brodo's `gather` and `gather_wide` copy each row of a leaf as a run, the values the same:
  `gather` in a fifth of its time and three ghost layers in half (issue 21).
- colino's `hermite` and `convert` repeat less work, the bytes they write unchanged: a
  sign asks only whether a triangle lies at distance 0, a query's stack is not allocated,
  and the candidate cells are found in parallel (issue 22).
- colino's parity sign finds the crossings of each line through a leaf once for the eight
  voxels on it, the bytes written unchanged: a conversion by parity in two thirds of its
  time and its Hermite data in half (issue 23).
- brodo's `label` finds each leaf's components first, every leaf in parallel, and joins
  those, the labels and their numbering unchanged: labelling in a little over half its
  time, and with a sixth less memory while it runs (issue 25).
- brodo's archive finds an 8-bit grid's ranges in parallel and binary16 codes by bit
  arithmetic, the bytes it writes unchanged; `archive::read` at a path reads one entry at
  a time, holding the cache file and one entry's compressed bytes rather than the whole
  archive, about half the memory on archives of many grids (issue 24). A damaged archive
  breaking a rule of structure and stating a cache file beyond the limit may now be
  refused for its size rather than its structure.
- brodo's `euler` counts a leaf's inner vertices without asking which leaf holds them and
  finds a tile's edge voxels from the regions of the last, `dilate` and `erode` find each
  cell so too, and `vdb::read` reads a leaf's values into its field without copying them
  on the way, the results unchanged: the Euler characteristic and a `.vdb` read each in
  about seven eighths of their time (issue 26). A damaged `.vdb` file whose leaves or
  tiles brodo's tree refuses may now be refused for them rather than for its leaf buffers.
- colino's approximate winding number takes a far node's expansion from moments contracted
  once per node: a conversion by the winding number in a little over half its time on
  meshes of many triangles, and the approximation holding for meshes between 10⁻⁷⁵ and
  10⁷⁵ in size rather than 10⁻⁴⁵ and 10⁶⁰. The sum is rounded otherwise, so a voxel whose
  centre lies within rounding of a winding number of 1/2 may take the other sign than
  1.4.0 gave it; none did on the cases measured (B-028, issue 27).

## 1.4.0 (2026-11-18)

Closes P13: an archive's region and listing read from only the bytes they need, components'
labels read a leaf at a time, a conversion rebuilt from a grid read back, one reader for
any mesh format, and mestolo's `convert` choosing an archive's encoding and `slice`
drawing a component, a range and a region, without breaking a user (TESTING.md V2). It
holds 1.3.1's fix. No format version changes.

- `archive::read_region` and `archive::list`, with the `archive` feature, read from the
  file only its header, directory, every entry's metadata and chunk table, and the chunks
  they decompress, not the file whole: a leaf's region of a 2.16 GB archive in 0.6 ms
  against 337 ms (`spikes/chunkread/`, 2026-11-16). Their `limit` bounds the bytes read
  rather than the file's length, and the padding of a part they do not read is not
  checked, so a file they refused before may be answered; a file that reports a length it
  does not hold, as a pipe does, is refused as truncated rather than by its limit
  (docs/formats.md §8.6 and §8.7, ADR-0016).
- `Labels::leaf`, `Labels::tile` and `Labels::outside`: a leaf's 512 labels in the order
  of `Field::leaf`'s values, a tile's label, and the label of the outside, so that a
  sweep of every label need not look each voxel up (ARCHITECTURE.md §4.5; issue 5).
- colino's `Converted::from_parts`: a conversion rebuilt from a grid read back from a file,
  with the sign and accuracy it was made with, for `hermite` and `report` to take; a grid
  without the SDF convention's mark is refused as the new `ConvertError::NotSdf`
  (ARCHITECTURE.md §5.1; issue 9).
- colino's `any::read` and `any::from_bytes`: a mesh file of any format colino reads, its
  format told from its bytes (`any::format_of`, `any::Format`) and read by its own reader;
  a format whose reader the build leaves out is refused as the new `ReadError::NotBuilt`
  (ARCHITECTURE.md §5.1, ADR-0055; issue 10). `any.rs` is fuzzed by the new target `any`.
- mestolo's `convert --as archive --encoding exact|binary16|8bit`: an archive's grids of a
  floating value type stored in the encoding named, its other grids and entries of bytes
  exact; `--encoding` without `--as archive` is refused as the new
  `MestoloError::EncodingNotArchive`, exiting with status 2, and `args::Output` gains
  `encoding` (ARCHITECTURE.md §6.3; issue 12).
- mestolo's `slice --component x|y|z|magnitude`, `--range MIN,MAX` and `--region
  U0,V0,U1,V1`: a component of a vector grid drawn, the sequential map's range fixed, and
  a part of the plane drawn. A component of a scalar grid is refused as the new
  `MestoloError::ComponentOfScalar`, and `args::Output` gains `drawing`, of the new
  `args::Drawing` and `args::Component` (ARCHITECTURE.md §6.3, ADR-0050; issue 11).

## 1.3.1 (2026-11-18)

Closes no milestone: a fix of 1.3.0 alone (TESTING.md V2, SECURITY.md). Nothing breaks a
user, and no format version changes.

- `archive::from_bytes` and `archive::read` took time growing as the square of an
  archive's entries, each entry's chunks found by a scan of every entry's: an archive of
  many small entries, within any `limit`, held a read for minutes or hours, 16,000 entries
  of one byte, 2 MB, taking 242 ms where 1,000 took 1 ms. A read now takes time in
  proportion to the entries and chunks, the same 16,000 in 9 ms. Affects 0.7.0 to 1.3.0.
  Published as advisory GHSA-rh8f-f6hf-2c95.

## 1.3.0 (2026-11-12)

Closes P12: grids picked by name and archives listed without decompressing, fields moved
between topologies and their union, files written one entry at a time, `.vdb` vector
grids, and leaves spread far apart labelled, without breaking a user (TESTING.md V2). No
format version changes.

- `archive::list` and `archive::list_from_bytes`, with the `archive` feature: an archive's
  grids and entries of bytes listed from its directory and metadata, as `Listing`,
  `ListedGrid` and `ListedBytes`, decompressing no chunk (docs/formats.md §8.7, ADR-0016;
  issue 2).
- `CacheFile::grids_named` and `Listing::grids_named`: every grid of a name, in the file's
  order (issue 2).
- `Remap::between`: the remap between two unrelated topologies, so that `Field::remap`
  moves a field onto another topology, voxels absent from the source taking the
  background and tiles over mixed content merged by the caller's rule (ADR-0014; issue 7).
- `Topology::union`: a topology covering every voxel two topologies cover, the finer
  kept, each input's field moved onto it by `Remap::between` without a merge (ADR-0014;
  issue 8).
- `cache::Writer` and `archive::Writer`, the latter with the `archive` feature: a file
  written to a path one entry at a time, made for a count of entries and replacing the
  file whole when finished, its bytes those `to_bytes` gives; with them `CacheError`
  gains `EntryCount` and `WriterFailed` (ADR-0055; issue 4).
- `vdb::read_named` and `vdb::from_bytes_named`, with the `vdb` feature: the grids of one
  name read from a `.vdb`, every other grid skipped unread (docs/formats.md §9.7; issue 2).
- `.vdb` grids of `[f32; 3]` and `[f64; 3]`, with the `vdb` feature: written by
  `VdbEntry::new` as OpenVDB's `Tree_vec3s_5_4_3` and `Tree_vec3d_5_4_3`, and read as
  `AnyField::F32x3` and `F64x3`, which a `.vdb` read gave among `VdbFile::skipped` before;
  mestolo's `convert` writes them to `.vdb`, and refuses or, with `--skip-unsupported`,
  leaves out `u8` and `u32` alone (docs/formats.md §9, ADR-0046, ADR-0047; issue 3).
- `analysis::label`, and so `flood_fill`, no longer refuse leaves spread far apart:
  the root's empty regions are found as runs between its keys rather than on a grid that
  was refused past 2²² cells, labels unchanged where it was not. `AnalysisError::TooSpread`
  is no longer returned (ADR-0013; issue 6).

## 1.2.0 (2026-11-10)

Closes P11: a view's leaves and tiles read without thawing, and two fixes to reading an
archive, without breaking a user (TESTING.md V2). No format version changes.

- `GridView::regions` and `ViewRegions`: a view's leaves' origins, by leaf number, and its
  tiles' levels, origins and values, by their place among the tile values, read without
  thawing (ADR-0042).
- `CacheError::BytesDecompress` and `CacheError::BytesChunks`, with the `archive` feature:
  an archive's entry of bytes whose chunk does not decompress, or that is not cut as the
  format cuts it, named by its place among the entries of bytes (ADR-0057).
- Fixed: `CacheError::Grid`, `Decompress` and `Chunks` name a grid by its place among the
  file's grids, as `GridEntry::index` numbers it, from a whole read as from a region's,
  where a whole read counted entries of bytes before it; 1.0.0's note that the index is
  the entry's place in the directory was superseded by ADR-0057 (issue 14).
- Fixed: `HermiteView::find` refuses a set as of an earlier version, by its key
  `hermite.set`, only on an entry holding no `brodo.hermite.set`; a set of this version
  carrying `hermite.set` as a free key no longer makes another set of that name refused
  (docs/formats.md §4.2, rule 1; issue 15).

## 1.1.0 (2026-11-09)

Closes P10, rounding off 1.0: what brodo, colino and mestolo lacked against their
promises, added without breaking a user (TESTING.md T14, V2). No format version changes.

- `Field::set_background`; `LeafNumber::new`, `TileNumber::new`, `Offset::from_index` and
  `Offset::from_delta`; `Field<T>` taken from an `AnyField` by `TryFrom` (ADR-0062).
- `GridEntry::encoding` and `Region::encoding`, an archive grid's value encoding, with the
  `archive` feature (ADR-0062).
- mestolo's `--version` and `-V`, `help <command>` and a command's `-h` or `--help`;
  `convert --skip-unsupported`; `Command::HelpOn`, `Command::Version` and
  `Output::skip_unsupported` (ADR-0050).
- colino's `Limits` implements `Default`: 2²⁶ triangles and vertices, 4 GiB (ADR-0026).

## 1.0.0 (2026-11-08)

Closes P9, the first release on crates.io (ADR-0061): the formats settled, the public API
reviewed and reshaped, the rules for versions after 1.0, and the packages. From this
version the promises follow semantic versioning (TESTING.md V2).

Format versions (TESTING.md V6): Hermite data is at version 3 and the SDF convention at
version 2, their keys moved under `brodo.` (ADR-0053); the frozen layout and the cache and
archive profiles stay at version 2, and version 1 of them is no longer read nor written
(ADR-0054). No earlier version of any is read, the owner setting V6's rule aside before
1.0. Every change below breaks a user.

- `cache::to_bytes_version`, `cache::write_version`, `archive::to_bytes_version`,
  `archive::write_version` and `FrozenGrid::with_version` are gone, with
  `FreezeError::Version`, `CacheError::BytesAtVersion1` and `FormatError::Shared`; a file
  or buffer of version 1 is refused with `UnsupportedVersion(1)`.

- Keys beginning `brodo.` are reserved: `CacheEntry::new` refuses one but
  `brodo.sdf.version`, and `CacheEntry::bytes` and `Hermite::entries` every one, with
  `ReservedKey`; `CacheEntry::with_reserved_keys` and
  `CacheEntry::bytes_with_reserved_keys` still write one. Keys beginning `hermite.` are
  free.
- `SDF_KEY` is `brodo.sdf.version` and `SDF_VERSION` is `2`; a grid holding `sdf.version`
  is no longer taken for an SDF, by `mestolo slice` or by the `.vdb` writer's `class`.
- A Hermite set's keys are `brodo.hermite.version` (`3`), `brodo.hermite.set`,
  `brodo.hermite.field` and `brodo.hermite.group.<id>`. A set of version 1 or 2 is
  refused by `HermiteView::find` with `UnsupportedVersion`. `Hermite::entries_v1`, `FIELDS`,
  `VERSION_1`, `HermiteView::version` and `HermiteError::OtherMeta` are gone.
- `analysis::Connectivity` is `#[non_exhaustive]`: a `match` on it ends in a wildcard arm.
- `morphology::Ordered` is sealed: brodo's scalar value types are its only ones.
- `SliceError::Encode` holds a `std::io::Error`, the PNG encoder's error inside it, in
  place of `png::EncodingError`, so that the encoder's crate is not a public dependency.
  zerocopy 0.8 is one: `field::Value`'s bounds are its traits.
- colino no longer turns on brodo's `mmap`, which it does not use: a program that maps
  cache files and reached `mmap` through colino names it on brodo.
- `tree::LeafId` and `tree::Probe` are no longer public, and `Activation::Existing`,
  `Activation::Created` and `Deactivation::Removed` carry no id: a leaf's id meant nothing
  once the edit was committed, which numbers leaves as `LeafNumber`.
- `vdb::VdbValue` and `vtk::VtkValue` are markers: their constants and methods, what
  writing a value needs, are brodo's own.
- `mestolo`'s library promises `run`, `USAGE`, `args` and `error`; its other modules are
  hidden and promise nothing (ADR-0050).
- `tree::Axis`, always built, is the axis of index space: `slice::Axis` is it, and
  `Crossings::get`, `HermiteView::crossing` and `HermiteError::Violation` take or hold it
  in place of a `usize`.
- `hermite::NO_CROSSING`, `hermite::Expanded` and `Hermite::expand`, a dense view of a set
  held sparsely, are gone. An edge whose ends' signs differ and that holds no crossing is
  refused for `Rule::NoCrossing`, not `Rule::Fraction`.
- Every format reads and writes in one shape, `from_bytes`, `read`, `to_bytes` and
  `write` (ADR-0055): `CacheFile::read` and `CacheFile::from_bytes` are `cache::read` and
  `cache::from_bytes`; `archive::read_region` and `archive::region_from_bytes` take the
  limit last, after the grid's index and the extent; `vtk::write_vtu`, which wrote to a
  `Write`, is `vtk::to_bytes(t, f, name)` and `vtk::write(path, t, f, name)`;
  `slice::encode_png` is `slice::to_bytes`, beside the new `slice::write`, and
  `SliceError` gains `Io`. A `.vtu` and a PNG written to a path are written whole, as a
  cache file is.
- colino's `stl::read`, `obj::read` and `threemf::read`, which took bytes, are
  `from_bytes`; `read` now takes a path, refusing a file longer than `Limits::bytes`
  before reading it. `ReadError` gains `Io` and no longer derives `Clone`, `PartialEq` or
  `Eq`, nor is `UnwindSafe` or `RefUnwindSafe`, since the `std::io::Error` it may hold is
  neither.
- A stored value type is named by `field::ValueType` (ADR-0056): `Stored::TYPE_CODE` is
  `Stored::VALUE_TYPE`; a grid's and a region's `value_type` return a
  `ValueType`; `FormatError::WrongValueType` holds two, and a header of the type asked for
  but another size is `Inconsistent("header")`; `CacheError::NotQuantised` holds an
  `Option<ValueType>`, `None` for an entry of bytes.
- `vdb::VdbField` is gone: `VdbGrid::field` is a `field::AnyField`, which holds a field of
  any stored type. `GridEntry::thaw` and `GridEntry::thaw_size` thaw a grid of the type its
  file states within a limit, refused as `CacheError::ThawTooLarge`. `kind::FileKind::of`
  tells a file's kind by its first bytes.
- mestolo's `MestoloError::ValueType`, `NotScalar` and `NotWritten` name a `ValueType`.
- A cache file's grids are reached as its entries of bytes are (ADR-0057):
  `CacheFile::grids` gives a `GridEntry` for each, with `index`, `meta`, `bounds`,
  `value_type`, `view`, `thaw_size` and `thaw`; `CacheFile::grid_count`, `meta`, `bounds`,
  `value_type` and `view`, which took a grid's number, are gone. `grids().len()` counts
  them.
- `CacheEntry::with_reserved_keys` and `CacheEntry::bytes_with_reserved_keys` are
  `#[doc(hidden)]`: they stay for brodo's own formats and for tests, and promise nothing.
- Errors are of one shape, in one place (ADR-0058): `HermiteError::Version` and
  `VdbError::Version` are `UnsupportedVersion`, and every version error says "version N is
  not read by this build"; `GridError` and `AnalysisError` are `brodo::error::GridError`
  and `brodo::error::AnalysisError`; `brodo::euler::euler` is `brodo::analysis::euler`.
- `SliceError`, `VdbError` and `VtkError` are built only with `slice-png`, `vdb` and
  `vtk`, and `CacheError`'s `Decompress`, `Chunks`, `UnknownEncoding`, `NotQuantised` and
  `Unrepresentable` only with `archive`.
- `manifest::LeafManifest` no longer implements `Default`: one belonging to no topology
  meant nothing (ADR-0059). A topology's is `Topology::manifest`.
- `vdb::from_bytes` and `vdb::read` read a float grid of `class` `level set` meeting
  ARCHITECTURE.md §4.7's conditions as stating the SDF convention: its free pairs hold
  `brodo.sdf.version` = `2` in place of `class`, an SDF brodo wrote among them (ADR-0047,
  amended). Code that took such a grid for a level set by `class` finds `SDF_KEY`.
- `mestolo` run with no argument exits 2, the usage on standard error: `args::parse` of
  none is `MestoloError::NoCommand`, where it was `Command::Help`. `mestolo help` still
  writes the usage and exits 0 (ADR-0050, amended).
- `mestolo slice` refuses a plane beyond the grid along its axis, as
  `MestoloError::OutsideGrid`, where it drew the background.
- `MestoloError::NotWritten` holds every grid `.vdb` does not hold, each its name and
  value type, where it held the first.
- `Command::Convert` has `format`, the format `--as` names: `mestolo convert --as cache`
  and `--as archive` write a cache file or an archive, a cache file's or an archive's
  entries copied as they were.

A file of version 1, written by 0.8 or earlier or by 0.9.0 on request, is first read by
0.9.0 and written again by it, at version 2. A file of version 2 then converts with this
release alone, its grids and entries of bytes still read as a cache file
(`GridEntry::view`, `GridView::thaw`, `CacheFile::bytes_entries`), and written again with
each key renamed:

- a Hermite set of version 2: the sign grid and the entry of crossings, each `hermite.*`
  key renamed `brodo.hermite.*` and `brodo.hermite.version` set to `3`, written with
  the hidden `CacheEntry::with_reserved_keys` and `CacheEntry::bytes_with_reserved_keys`;
- a Hermite set of version 1, ten dense grids in a cache file 0.9.0 wrote again: its grids
  thawed, every leaf value other than fraction −1, normal zero and group 0 given to
  `Crossings::builder` leaf by leaf, the set made by `Hermite::new` with the sign grid and
  the `hermite.group.<id>` names, and written by `Hermite::entries`;
- an SDF: `sdf.version` renamed `brodo.sdf.version`, its value `2`, the grid written again.

The three crates are set to be published to crates.io (TESTING.md V8, ADR-0040): each
package holds its sources, examples, README and both licences, its tests and benchmarks
left out. Nothing a user builds against changes. A vulnerability is reported privately,
as SECURITY.md says.

## 0.9.0 (2026-11-04)

Closes P8: `mestolo`, a command that looks inside brodo's files without Rust (`info`,
`slice`, `convert`; ADR-0050); a limit on what reading a `.vdb` makes (ADR-0047); and
version 2 of the frozen layout, the cache and archive profiles and Hermite data, its
crossings held sparsely (ADR-0051, ADR-0052). Every change below breaks a user.

Format versions (TESTING.md V6): the frozen layout, the cache profile, the archive profile
and Hermite data are each at version 2, written; version 1 of each is read, and written on
request. A reader of an earlier release refuses a file of version 2 (docs/formats.md §2.5,
§3, §4.1, §8; ADR-0051, ADR-0052).

- `freeze`, `cache::to_bytes`, `cache::write`, `archive::to_bytes` and the archive's other
  writers write version 2. Version 1 is written by `FrozenGrid::with_version(1)`,
  `cache::to_bytes_version`, `cache::write_version`, `archive::to_bytes_version` and
  `archive::write_version`.
- A version 2 reader refuses what version 1 took: nonzero padding or background bytes
  beyond the value's size, a gap between sections, nodes out of Morton order, a node with
  no child or tile, a first child or tile other than the count before it, and a cache
  file's bounds other than its grid's.
- `Hermite` holds its crossings sparsely. `Crossings` is now that sparse type, built by
  `Crossings::builder`, its three dense fields gone; `Hermite::new` takes it in place of
  the three axes; `Hermite::axes` and `HermiteView::axes` are gone, and `CrossingsView`
  with them, for `Hermite::crossings`, `Hermite::expand` and `HermiteView::crossing`.
  `Hermite::entries` writes version 2, a sign grid and an entry of bytes;
  `Hermite::entries_v1` writes the ten grids of version 1. `hermite::VERSION` is `"2"`.
- `CacheError::Grid`'s and `CacheError::Decompress`'s `index` is the entry's place in the
  directory, entries of bytes counted.

- `vdb::from_bytes` takes a `limit`, as `archive::from_bytes` does: a caller passes a
  third argument. With `vdb::read`'s, it bounds what reading makes, counted as
  ARCHITECTURE.md §4.7 states, and more is refused as `VdbError::FileTooLarge`; a file
  `vdb::read` took at a limit of its length may now need a larger one (ADR-0047).

## 0.8.2 (2026-11-02)

Closes no milestone: what a survey of the whole repository found fixed by patch rather
than at its cause, fixed at its cause (ROADMAP.md §2, "0.8.2"). One change breaks a user,
the first below; the owner kept the version a PATCH all the same, an exception to
TESTING.md V2.

- `CacheFile::map` refuses a file of no bytes as `CacheError::Truncated("header")`, as
  `CacheFile::read` and `from_bytes` do; 0.8.1 gave `Inconsistent("length")`. A caller
  matching the old variant for an empty file breaks.
- `vdb::from_bytes` and `vdb::read` refuse a Blosc chunk stating no bytes as
  `VdbError::Malformed("Blosc chunk")`; 0.8.1 gave it as unsupported.
- `brodo::slice::render` draws the zero contour on a tile's voxel too, where it is nearer
  zero than a leaf's voxel of the other sign beside it, so that the line does not break
  at a leaf's edge (ARCHITECTURE.md §6.1, ADR-0018). An image with such a meeting changes.
- `colino::distance::on_triangle` gives the nearest point whatever the triangle's size,
  10⁻¹⁰⁰ to 10¹⁰⁰ tested, where 0.8.1 found a point above a face of a triangle 10⁻¹⁰⁰ wide
  on an edge (ADR-0027).
- Hermite data: an edge whose inside end lies on the mesh takes the normal and group of
  the triangle holding that end, not of one farther along (ADR-0030).
- `colino::bvh::Bvh::nearest` keeps its promise of a scan's answer with a margin derived
  from the rounding of a distance, as the segment queries' margins now are (ADR-0030).
- The repository's checks: both guards on every tool, the guard reading the shell as the
  shell splits it, and each commit not yet pushed, or pushed, held to the commit-msg check
  in the audit (ADR-0003, ADR-0034); every text file passed to betterleaks whatever its
  name (ADR-0003); Rust read by a lexer, every exception's part held, and Rule 8 refusing
  any untyped error (ADR-0002); doctests listed (ADR-0021); `.cargo/mutants.toml` read by
  its shape (ADR-0023); one list of the files, the headings and the rule files (ADR-0001).
- The READMEs, rewritten for a user: what the crates are for, where to start, their
  features, how the code is written, by its owner with AI coding agents, and why pull
  requests are not accepted.

## 0.8.1 (2026-11-02)

Closes no milestone: the review of the whole repository after P7. Nothing breaks a user.

- `vdb::from_bytes` and `vdb::read` refuse a Blosc chunk whose block does not start at its
  byte 20, after its start entry, or with bytes after its values, as docs/formats.md §9.8
  states; 0.8.0 read past them.
- The documentation of `vdb::from_bytes` states how much memory reading makes, and that of
  `vdb::read` that its `limit` bounds the file, not what reading makes (ARCHITECTURE.md
  §4.7, ADR-0047).
- A topology edit that removed a leaf and merged its lower node's region into an upper-level
  tile, where an old tile held the region, gave the new tile the old tile's value, or the
  background, without the merge rule; the removed leaf's region now counts as the
  background, as ARCHITECTURE.md §4.2 states (ADR-0014).
- `archive::read_region` and `region_from_bytes` refuse the leaf chunks beyond `limit`
  before making room for them; 0.8.0 made it first, a multiple of `limit`. They
  refuse an upper node, lower node or leaf the walk of the box reaches twice as
  `FormatError::Shared`, a new rule of docs/formats.md §8.6; 0.8.0 walked a shared node
  again for each entry naming it.
- `morphology::dilate_values` and `erode_values` refuse a field of another topology when
  `k` is 0, and `analysis::Flood::contains` when the seed met no condition; 0.8.0 answered.
- `colino::distance::on_triangle` gave, for a triangle whose corners lie nearly on a line,
  a point farther than its nearest edge's, so a distance too large, by up to 0.13 of the
  triangle's size; the distance is now within the rounding of the coordinates over the sine
  of the triangle's sharpest angle, at most √ε of its size (ARCHITECTURE.md §5.1, ADR-0027).
- `colino::intersect::crossing`, and so Hermite data and the parity count, crossed a
  triangle whose corners lie on a line where a segment passed through the line, against
  its documentation; Hermite data was then refused for a normal of no length. A triangle
  with edges below about 10⁻⁸¹ or above about 10⁷⁷ got such a normal too (ADR-0030).
- `colino::report::report` refuses a region whose point is not finite, as the new
  `ReportError::Region`; 0.8.0 placed it outside the grid (ADR-0028).
- The README shows the logo, kept with the icons in `docs/logo/`.
- `scripts/audit/formats.py`, the reader written from docs/formats.md, reads an archive's
  region as §8.6 says, compared with the crates in the gate's tests (ADR-0037).
- The documentation of `colino::error::ReportError::Mesh` names groups that do not fit the
  triangles, and ARCHITECTURE.md §6.1 the zero contour drawn two pixels wide where values of
  equal size and opposite sign meet.
- The repository's guards and checks read what they missed: commands that got round the
  commit hooks, terminal and browser tools, sources named after `:` or `=`, Rules 8, 9 and
  19 and T1 written over several lines or under `cfg_attr`, output directories deeper than
  the root, a mutation run whose baseline failed, was missing or whose list was empty, and
  a commit message's ADR not staged or named only in `git commit -v`'s diff, strings over
  lines, and SVGs and a README's HTML links (ADR-0002,
  ADR-0003, ADR-0007, ADR-0021, ADR-0023, ADR-0034).

## 0.8.0 (2026-11-02)

Closes P7: OpenVDB's `.vdb` files, brodo's float and double grids written as OpenVDB reads
them back, and read from the files brodo and OpenVDB 12 to 14 write by default.

- OpenVDB files, under the new feature `vdb`: `vdb::VdbEntry::new` takes an `f32` or `f64`
  grid with its metadata, and `vdb::to_bytes` and `vdb::write` give one `.vdb` file at file
  version 225, which OpenVDB 14.0.0 reads back with every value the same, as
  docs/formats.md §9 states (ADR-0046). The new `VdbError` refuses two grids of one name.
- Reading OpenVDB files: `vdb::from_bytes` and `vdb::read` read the float and double grids
  of a `.vdb` file at file version 224 or 225, uncompressed, with active-mask or with Blosc's
  LZ4, as brodo and OpenVDB 12 to 14 write them by default, into a `VdbFile` of `VdbGrid`s,
  each with its `GridMeta`, `Topology` and a `VdbField` of `f32` or `f64`, and the names of
  the grids skipped: of another type, saved as half floats, or instanced. Inactive leaf
  voxels keep their values; inactive tiles holding the background are left out. Zip, other
  maps and other Blosc codecs are refused, as docs/formats.md §9.7 states (ADR-0047). The
  feature `vdb` depends on `lz4_flex`.

## 0.7.0 (2026-10-31)

Closes P6: brodo's archive profile, its grids compressed by `lz4_flex` in chunks of 512
leaves, their floating values exact, in binary16 or in 8 bits, read back within their
stated bounds, whole or one grid's region at a time.

- The archive profile, under the new feature `archive`: `archive::write` and `to_bytes`
  store grids with their metadata, each frozen buffer in chunks of 512 leaves compressed
  by `lz4_flex`'s block format, and `archive::read` and `from_bytes` read one back as the
  `CacheFile` of the same grids, checked whole first, as docs/formats.md §8.4 states
  (ADR-0016). Archive format version 1. `CacheError` gains `Decompress` and `Chunks`;
  `BadMagic` and `UnsupportedVersion` now name no profile in their messages.
- Quantised values in the archive: `archive::write_with` and `to_bytes_with` take each
  grid's `archive::Encoding`, exact, binary16 byte-shuffled, or 8 bits over its range, for
  floating value types, its leaf values read back within docs/formats.md §8.5's bounds
  (ADR-0016). Archive format version 1 gains the value encoding code; exact archives keep
  their bytes. `CacheError` gains `UnknownEncoding`, `NotQuantised` and `Unrepresentable`.
- Reading a region of an archive: `archive::read_region` and `region_from_bytes` read one
  grid's box of voxels, decompressing only its first chunk, its tile chunk and the leaf
  chunks the box needs, as an `archive::Region` whose `RegionView` answers within the box;
  a chunk not decompressed is not checked (docs/formats.md §8.6, ADR-0016). `FormatError`
  gains `OutsideRegion`.

## 0.6.0 (2026-10-28)

Closes P5: colino's sign without orientation, by parity, and its topology report's third
layer, the places thinner or gaps narrower than two voxels; the costs a review found,
each measured and kept where it helped; and the promises users rely on, each in its home
and held by tests to it, not to the code.

- `brodo::tree::Tree` is no longer public: a topology is built and read through
  `Topology` and `TopologyEditor`, and the tree's own leaf numbers and orders bound the
  code to no user (ADR-0036). How colino's `bvh`, `distance`, `intersect` and `winding`
  work, as their modules tell it, is not promised; what their functions give is.
- A grid whose type code no value type has is refused as the new
  `FormatError::UnknownValueType`, not as `WrongValueType { expected: 0, .. }`; code
  matching that needs the new variant. docs/formats.md §6 now says what may change within
  a format version, and §2.6 what a reader rebuilding the tree also refuses (ADR-0038).
- A cache file whose bounds' least corner passes its greatest along an axis is refused,
  `CacheError::Inconsistent("bounds")` (docs/formats.md §3.4, rule 4). This refuses files
  version 1 accepted; brodo writes none.
- colino's topology report has its third layer: `Report::thin`, the places thinner, or
  gaps narrower, than two voxels, each a `Thin` with its kind (`ThinKind::Wall` or `Gap`),
  box, least thickness or width and count of points, found from the mesh along its
  triangles' normals, and checked by its box's `Invariants` at h and at h/2 (`Thin::check`,
  a `Check`: `Same`, `Changed` or `Unchecked`) (ADR-0028). A mesh lying farther than 2³¹
  voxels from the world's origin is refused, the new `ReportError::TooFar`.
  `Report::located` is now true.
  colino depends on `rayon` outside its tests, for the layer's points.
- colino converts, and gives Hermite data, by a sign that does not depend on the
  triangles' orientation as an option: `Options::with_sign(Sign::Parity)`, a parity count
  along the three axes; the winding number stays the default (`Sign::Winding`). `Options`
  and `Converted` gain a field `sign`, and Hermite data follows its conversion's
  (ADR-0027).
- Labelling holds 4 bytes a voxel for its labels rather than 8 beside the union-find's
  parents; a component number reaching `u32::MAX` is refused as too large.
- A frozen view thaws into an owned topology and field, `GridView::thaw`, or into a field
  on a topology holding its leaves and tiles, `GridView::thaw_on`, refusing another with
  the new `FormatError::OtherTopology`; `GridView::same_topology` is public. Thawing walks
  the view's nodes once, so its cost follows the buffer, and refuses a view whose nodes,
  leaves or tile values are reached twice, `FormatError::Shared`, or a leaf never reached,
  `FormatError::Inconsistent` (ADR-0042, R12).
- `euler` sums the tiles' edge vertices in parallel, keeping no set of them: on a sphere
  of radius 400 voxels converted by colino, 1.8 to 2.7 s against 4.5 to 5.5 s, and 532 MB
  at most against 857 MB, the old and new code run in turn on a loaded machine
  (2026-10-27).
- Less memory, with the same output (2026-10-27, old and new run in turn): colino's
  conversion frees each step's topology and field as the next is made, 103 to 105 MB at
  most against 142 MB on a sphere of radius 200 voxels; `cache::write` writes the file part
  by part and `CacheFile::read` reads it straight into aligned blocks, 888 MB against
  1.30 GB to write and 412 MB against 822 MB to read a file of 410 MB.
- Faster, with the same output: Hermite data's unhit edges, labelling, `commit`'s leaf
  manifest and `freeze`; Hermite data holds no work field over every leaf (ROADMAP.md §2,
  P5's costs).

### Fixed

- colino's 3MF reader refuses a component naming the object it belongs to, as naming no
  object defined before it (`ReadError::NoObject`); such a file made the reader run for
  ever, or until memory ran out.
- `CacheFile::read` reads no more than its limit and one byte: a device, a pipe or a file
  growing after its length was read had passed the length's check and been read whole,
  `/dev/zero` until memory ran out.
- The Hermite check takes a point beyond the `i32` range as the background, as the rest of
  brodo and docs/formats.md §4.2 do, rather than the range's other end: a set at both ends
  of a range was judged by voxels 2³² apart.
- The Hermite check of a tile's faces costs what the nodes beside them hold, not the faces'
  area: a root tile's faces had been checked 8 × 8 patch by patch, 1.5 million points, so
  that a small file of root tiles asked for much work.
- colino's OBJ and 3MF readers look up a group's name once, not once a face or a placement:
  a long name over many faces took time following their product.
- colino's OBJ reader takes its statements one at a time: it held them all, about 49 bytes
  for each byte read, 3.3 GB at most for 64 MB of empty lines against 69 MB now
  (2026-10-27, `/usr/bin/time -l`, release).
- colino's third layer leaves a place unchecked when its box at h/2 holds more voxels than
  an `i64` counts, rather than overflowing the count.
- colino's report refuses a transform not aligned with the axes, `ReportError::Transform`,
  whether or not a point is placed: the third layer read only its diagonal.
- A commit that removes a leaf and adds a root tile over it no longer fails a debug
  assertion; the tile holds the background, as in a release build.
- `slice::render` refuses a range wider or higher than a `u32` counts, or whose image does
  not fit in memory, with the new `SliceError::TooLarge`, rather than `EmptyRange` or a
  panic.
- colino's conversion refuses a voxel size below `f32`'s normal range, or a band's
  half-width beyond `f32`, `ConvertError::BadOption`: the field's distances could not hold
  them.
- A tree refuses a node or a leaf that would make its arena's count beyond a `u32`,
  `TreeError::ArenaFull`, so that numbering every leaf never overflows.
- `label` refuses a topology whose voxels and tiles a `u32` does not number before making
  any unit, `AnalysisError::TooLarge`, rather than overflowing the walk's unit numbers.
- colino's 3MF reader refuses a vertex number beyond a `u32`, rather than clamping it.
- colino's third layer starts each ray off its own triangle by 2⁻⁴⁰ of the coordinates
  it works with, rather than 10⁻⁹ of the mesh's size: far from the origin the start was
  lost to rounding and the ray crossed its own face, and on a large mesh it could pass
  over walls thinner than the start.
- colino refuses a mesh whose triangles reach a vertex that is not finite, the new
  `MeshError::NotFinite`: a mesh made by hand with a NaN converted without an error, and
  the BVH's sort lost its total order.
- `write_vtu` refuses a field of another topology when the topology is empty, as it does
  otherwise, `FieldError::StaleField`.
- colino's Hermite data from a conversion with a leaf at the end of the `i32` range takes
  the background beyond it, sign 0, rather than overflowing.
- Morphology ends for the largest k: value dilation and erosion stop once a pass changes
  nothing; erosion looks at a cell's surroundings nearest first, stopping at the first
  background cell, rather than listing every cell within reach, and removes no more for k
  beyond the box's widest side; and a dilation whose new leaves a `u32` could not number
  is refused before any is made, `TreeError::ArenaFull`, though one that needs more memory
  than there is is not.
- `CacheFile::map`'s safety contract holds from the call on, the check's reads among
  those the file must not change under.
- `euler` returns the lowest-numbered leaf's error whatever the thread count, as
  `par_update` does; `par_update` states that a failure undoes nothing.

### Breaking

- A Hermite set whose sign grid shares a node, a leaf or a tile value between entries is
  refused, `FormatError::Shared` (docs/formats.md §4.2, rule 11): checking such a set
  walked the shared nodes once per entry, a small file asking for much work, and checked
  a shared leaf at one origin only. This refuses files version 1 accepted; brodo writes
  none (ADR-0038).
- A Hermite set whose fields hold more leaves or tiles than its signs is refused,
  `HermiteError::OtherTopology` (docs/formats.md §4.2, rule 3): the values beyond the
  signs' were reached by no node and checked by nothing. This refuses files version 1
  accepted; brodo writes none (ADR-0038).
- A voxel centre on the mesh, at distance exactly 0, is inside whichever sign is asked
  for, as in Hermite data, where the winding number turned on a rounded zero's sign; an
  inside voxel whose distance rounds to zero holds −`f32::MIN_POSITIVE`, not −0, so that
  `v < 0` finds it and parts sharing a face are one solid (ADR-0027).
- `Mesh::check_groups` refuses a group after 0 named `""` or by an earlier group's name,
  the new `MeshError::BadGroupName`, as Hermite data does: such a mesh converted and was
  refused only once its Hermite data was made.
- A Hermite set made with the group table `[""]` keeps it empty, as a file reads it back.
- `cache::write` writes a hidden file beside the path, `.<name>.<process id>.<n>.tmp`, n
  counting the process's writes, and renames it over the path once flushed: written in
  place, a file another process mapped changed under it, and a failed write lost the old
  file.
- `FreezeError::Inconsistent` is removed: nothing made it.
- `Converted` records the accuracy its winding numbers were found at, the new field
  `accuracy`, which `hermite` and the report's third layer follow: `hermite(mesh, c)` takes
  no accuracy of its own, and the third layer no longer uses β = 2 whatever the conversion
  used (ADR-0027).
- colino's OBJ reader takes a `g` naming no group as none: the triangles after it take the
  last `o`'s name, where they took group 0 (ADR-0030).
- `Grid::parts_mut` is removed: a grid's field is written through `Grid::par_update_leaves`,
  whose closure takes the topology, a leaf's number and its values, `Grid::leaf_mut` and
  `Grid::set_tile`, so that it cannot be replaced by another topology's (ADR-0014).
- A Hermite set has metadata of its own, `Produced::meta`: the conversion's lattice and
  unit, named `hermite`, without `sdf.version`. `Hermite::entries` refuses metadata
  stating the SDF convention, the new `HermiteError::ClaimsSdf`, and `CacheEntry::new`
  refuses a key beginning `hermite.`, the new `CacheError::ReservedKey`;
  `CacheEntry::with_reserved_keys` writes one on purpose (ADR-0030).
- A leaf or tile an edit puts where the same edit removed a leaf starts from the background
  (ADR-0014): a leaf made again had taken the removed leaf's values, and a lower or upper
  tile had merged them, refusing values not all equal.
- colino's ASCII STL reader takes a solid's name as the rest of its line (ADR-0030): a
  name may now hold `facet` or `endsolid`, which it refused, but a name written on the
  line after `solid` is refused, and the words after `endsolid` end with its line.
- `Value` no longer carries `TYPE_CODE`: a type of a user's own implements `Value` with
  `same_bits` alone, and serves in a field, its parallel update, gathers and analyses. The
  code moves to the new `brodo::field::Stored: Value`, sealed, implemented for brodo's six
  value types alone; `freeze`, `FrozenGrid::view`, `GridView`, `CacheEntry::new` and
  `CacheFile::view` take a `Stored` type, so that a cache file of a user's type, which no
  build read, and a user's type under brodo's code, read as brodo's, can no longer be
  written (ADR-0029). `VtkValue` is `Stored` with its VTK names.

## 0.5.0 (2026-10-25)

Closes P4: the public API shaped to grow without breaking users, what a user does not need
neither built nor reached, and the file formats specified in one document, held by a reader
written from it alone.

- `docs/formats.md` states the bytes of the frozen layout, the cache profile and Hermite
  data, the SDF convention, the media type names `application/vnd.brodo.cache` and
  `application/vnd.brodo.hermite`, and the version policy; where it and the code differ,
  the document is right (ADR-0037, ADR-0038, ADR-0041).
- colino's SDFs carry `sdf.version` = `1` in `GridMeta::extra`, naming brodo's SDF
  convention (`brodo::meta::SDF_KEY`, ADR-0039); a cache file written from one gains the
  pair.
- `CacheFile::map` is an `unsafe fn`: its caller promises, in its own `unsafe` block, that
  the file is not changed while mapped (ADR-0036).
- `CacheFile::read` takes a byte limit and refuses a longer file by its length before
  reading it, with the new `CacheError::FileTooLarge` (ADR-0036).
- brodo's features `slice-png` and `vtk` are off by default: a user drawing slices or
  writing VTK names them (ADR-0036). Mapping a cache file is behind the feature `mmap`, on
  by default.
- colino's readers are features, `stl`, `obj` and `threemf`, all on by default; with
  `default-features = false`, a user names those it needs (ADR-0036).
- Error enums, and enums that may gain variants (`Accuracy`, `ColorMap`, `Reference`,
  `Place`, `Rule`), are `#[non_exhaustive]`: a `match` over one outside its crate needs a
  wildcard arm (ADR-0035).
- Structs a user only reads (`Converted`, `Produced`, `Report`, `Region`, `Surface`,
  `Image`) and structs a user builds (`Options`, `Limits`, `Mesh`, `GridMeta`, `Slice`) are
  `#[non_exhaustive]`: built through `Options::new`, `Limits::new`, `Mesh::new`,
  `GridMeta::new`, `Slice::new` and `Image::new`, then set by a public field or a `with_…`
  method; a struct expression no longer builds them outside their crate (ADR-0035).

## 0.4.0 (2026-10-25)

Closes P3: a group per triangle read from OBJ, STL and 3MF; Hermite data as a brodo format
any producer writes, with its check; and colino producing it from a mesh, crossings found
by a watertight segment-triangle test.

- brodo has a README, the front page of its documentation, its example a doctest.
- `colino::mesh::Mesh` gains `groups` and `group_names`, a group per triangle, and
  `check_groups` and `group`; `welded` keeps each triangle's group and refuses groups that
  do not fit (ADR-0030). A `Mesh` written field by field needs the two fields, or
  `..Mesh::default()`. `MeshError` gains `GroupCount`, `UnnamedGroup` and
  `GroupZeroNamed`: a `match` over it needs the new arms.
- `colino::obj::read` reads `g` and `o` as groups: the last `g`'s names, else the last
  `o`'s (ADR-0030).
- `colino::stl::read` reads each ASCII solid as a group, named by its words; binary STL
  has none (ADR-0030).
- `colino::threemf::read` reads each object holding a mesh as a group, named by its `name`,
  else its `id` as written; every placement shares it (ADR-0030).
- `brodo::hermite::{Hermite, Crossings, HermiteView, CrossingsView}`: Hermite data as a
  format any producer writes, checked whole when made and read, written to a cache file as
  ten grids told apart by `hermite.` keys in `GridMeta::extra`, format version 1
  (ADR-0032); `brodo::error::{HermiteError, Rule}`.
- `colino::intersect::{crossing, nearest}`: where a segment crosses a triangle, by Woop et
  al.'s watertight test in `f64` with ties decided exactly, and the point of a segment
  nearest a triangle; `Bvh::near_segment` and `Bvh::corners` (ADR-0030).
- `colino::hermite::{hermite, Produced}` and `colino::error::HermiteError`: a mesh's Hermite
  data on its conversion's topology, as `brodo::hermite`'s set, with the count of crossed
  edges no triangle was hit on (ADR-0030); `Bvh::len` and `Bvh::is_empty`. A badly oriented
  mesh whose winding number changes sign beyond the band is refused with
  `HermiteError::SignOutsideBand`.

## 0.3.0 (2026-10-22)

Closes P2: `colino`, triangle meshes read from STL, OBJ and 3MF into a narrow-band signed
distance field by the generalised winding number, and a report of the solid's topology;
in `brodo`, the Euler characteristic, dilation and erosion.

- colino has a README, the front page of its documentation, and two examples: a torus
  checked against its exact distance, and a vented box whose vent closes at a coarser
  voxel size.
- `brodo::gather::{gather_wide, GhostWidth}`: a leaf and one, two or three ghost layers
  copied into a caller's `Vec` (ADR-0015). `GhostWidth` is `#[non_exhaustive]`: a `match`
  over it needs a wildcard arm.
- `brodo::vtk::VtkScalar` is renamed `VtkValue` and gains `COMPONENTS`; `write_vtu` also
  writes `[f32; 3]` and `[f64; 3]` fields, as three-component `Vectors` (ADR-0018). Code
  naming `VtkScalar` needs the new name; a scalar field's bytes are as before.
- `[f64; 3]` is a value type, type code 6, frozen and cached under layout and format
  version 1 (ADR-0029). brodo 0.2.0 refuses a grid of it, naming the code; files of every
  other type keep their bytes.
- `brodo::slice::render` refuses a colour map whose range is not finite or is empty, with
  the new `SliceError::BadColorMap`; it drew such a range in no colour of its own. A
  `match` over `SliceError` needs the new arm.
- The cache reader refuses a file with bytes its writer never puts: a gap, non-zero
  padding or unused words, anything after the last grid, a metadata key twice or out of
  order. Files brodo wrote still read; cache format version stays 1.
- `brodo::euler::euler`: the Euler characteristic of the voxels meeting a condition, under
  6- or 26-connectivity (ADR-0024), with the new `AnalysisError::Unbounded`. A `match`
  over `AnalysisError` needs the new arm.
- `Tree::deactivate` and `TopologyEditor::deactivate` remove a leaf, and the nodes it
  leaves empty, returning a `Deactivation`; inside a tile they refuse with the new
  `TreeError::InTile` (ADR-0025). A `match` over `TreeError` needs the new arm.
- `brodo::morphology::{dilate, erode}`: a topology dilated or eroded by k steps, 6- or
  26-connected, on whole leaves, with its `Remap` (ADR-0025).
- `brodo::morphology::{dilate_values, erode_values}`: a max or min over each leaf voxel's
  6 or 26 neighbours, k times, for the scalar types (`Ordered`), a NaN winning; tiles and
  the background unchanged.
- `colino::mesh::{Mesh, Limits}` with `Mesh::welded`, and `colino::stl::read` for binary
  and ASCII STL (ADR-0026); `colino::error::{ReadError, MeshError}`.
- `colino::obj::read` for Wavefront OBJ: vertices and faces, polygons as fans (ADR-0026).
- `colino::threemf::read` for 3MF packages: every build item placed (ADR-0026).
  `Limits` gains `bytes`, which every reader checks: a `Limits` written field by field
  needs it.
- `colino::distance` and `colino::bvh::Bvh`: the nearest point of a triangle, and the
  nearest triangle of a mesh, the lowest-numbered of equals (ADR-0027).
- `colino::winding::{Winding, Accuracy, solid_angle}`: the generalised winding number,
  exact or by Barill et al.'s approximation (ADR-0027).
- `colino::convert::{convert, Options, Converted}` and `colino::error::ConvertError`: a
  mesh into a narrow-band signed distance field with inside tiles and its metadata
  (ADR-0027).
- `colino::surface::Surface`: a mesh's vertices, edges and faces, and why it is not a
  closed 2-manifold if it is not (ADR-0028).
- `colino::report::{report, Report, Betti, Reference, Region, Place, Pair}` and
  `colino::error::ReportError`: the topology report's first two layers, the solid's and
  the complement's Betti numbers, χ against the input's when it is a closed 2-manifold,
  and the components of named points (ADR-0028).
- colino's feature `serde`, off by default: the report and `Surface` derive `Serialize` and
  `Deserialize` (ADR-0028).

## 0.2.0 (2026-10-17)

Closes P1: `brodo`, a sparse volume with fields sharing a topology, leaf-parallel work,
a frozen view and cache files read in place, topology analysis, and checking output.

- `brodo::tree`: the sparse tree, with activation, tiles and their split; `brodo::error`.
- `brodo::topology` and `brodo::field`: topologies numbered in Morton order, their editor and
  `Remap`, and fields that refuse a stale topology. `Tree::leaves` and `Tree::tiles`.
- `brodo::manifest`: each leaf's 26 neighbours, built with its topology at each commit.
- `brodo::parallel` and `brodo::gather`: the leaf-parallel update, the fixed-order reduction,
  and the gather of a leaf with one ghost layer.
- `brodo::grid`: `Grid<T>`, one topology and one field, edited and remapped in one step.
- Merging: `Tree::merge` and `TopologyEditor::merge` into lower- and upper-level tiles,
  `TileSource::Merged` with `Remap::parts`, `brodo::field::Value`, `MergeRule` and
  `uniform`; `Grid::with_rule`. Commits rebuild the tree's arenas.
- `Field::remap` takes the merge rule its merged tiles' values come from, such as
  `uniform`.
- Field values are bounded by `brodo::field::Value`, which requires `Copy + Send + Sync`
  and `zerocopy`'s `FromBytes`, `IntoBytes`, `Immutable` and `KnownLayout`.

- `brodo::accessor`: `ValueAccessor` and `ValueAccessorMut`, reading and writing by voxel
  from the regions last visited; writes go to leaves only (`FieldError::NotALeaf`).

- `brodo::frozen` and `brodo::view`: `freeze` packs a topology and a field into one 32-byte
  aligned buffer, read in place by `GridView` after it checks the buffer whole.
- Frozen layout version 1 (TESTING.md V6); readers accept version 1 only (ADR-0016).
- `brodo::meta` and `brodo::cache`: `GridMeta` and `Bounds`, and the cache profile's files
  of grids with their metadata, written by `cache::write` and read and checked whole by
  `CacheFile`.
- Cache format version 1 (TESTING.md V6); readers accept version 1 only (ADR-0016).
- `CacheFile::map`: a cache file read by memory mapping, without a copy; the caller keeps
  the file unchanged while it is mapped (ADR-0008).

- `brodo::analysis`: connected-component labelling (`label`) and flood fill (`flood_fill`)
  on a condition on values, with 6- or 26-connectivity, tiles and the background
  included, each component saying whether it reaches the outside.

- `brodo::slice` (feature `slice-png`, on by default): a slice of a scalar field drawn as an
  image, with a diverging or sequential colour map over a range the caller gives, and
  encoded as PNG.
- `Topology::leaf_voxels`: a leaf's voxel coordinates in the order of its values;
  `TileLevel::edge`: the edge, in voxels, of a tile's region.
- `brodo::vtk` (feature `vtk`, on by default): `write_vtu` writes a scalar field as one
  ASCII VTK UnstructuredGrid of voxel cells, for ParaView; infinities and names needing
  XML escapes are refused (`VtkError`).

## 0.1.0 (2026-10-16)

Closes P0: the repository with its rules, the `brodo` and `colino` crates (empty), and the
design. No API and no format yet.
