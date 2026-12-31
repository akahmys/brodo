# Architecture

The design as it is now. Why each part is this shape is in [docs/adr/](docs/adr/README.md);
a change to it goes through an ADR first (PLANNING.md §2). What is checked of it is in
[TESTING.md](TESTING.md) §1; what is still open is in [ROADMAP.md](ROADMAP.md) §3.

## 1. Purpose and scope

brodo holds, edits and stores sparse volumes in three dimensions (signed distance fields,
fluid fields, smoke, temperature) in pure Rust (ADR-0012), on one grid or on levels of
grids, the finer laid where a coarse one is not enough (§4.10, ADR-0068). It is a part published on its
own and knows nothing of its users.

| User | Use | What it needs from brodo |
| :--- | :--- | :--- |
| a CFD solver | time-stepping fields, stencils | shared topology, neighbour tables, double buffering, leaf-parallel writes, determinism |
| a shape kernel | building, combining and offsetting level sets | tiles, random access, dilation and pruning |
| a process exchanging fields | passing grids between processes | a zero-copy, memory-mappable file |
| `colino` | converting outside shapes | tiles, the SDF convention (§5.1) and the Hermite data format (§4.9) |
| `pentola` | checking a conversion's topology, and analysis and morphology of a field | topology editing, leaf-parallel updates, random access |
| a producer of Hermite data, such as one building from analytic shapes, and a reader building cut cells | writing and reading signs and edge crossings without knowing each other | the Hermite data format (§4.9) |
| a developer or agent checking a change | seeing a field | a slice as PNG, a field for ParaView (§6.1) |
| someone who receives a grid file and writes no Rust | seeing what it holds, a slice of it, or it converted for another tool | `mestolo` (§6.3) |

**Out of scope**: in `brodo`, operations on level sets and meshes, which are `pentola`'s
and `colino`'s (ADR-0064); redistancing; solvers,
discretisation and linear algebra, what a value becomes across levels of grids among them
(interpolation, averaging, fluxes); an application's own interface (choosing faces,
labelling, showing provenance), which belongs to the application, and a viewer of grids
(§6.2, ADR-0018).

Two-dimensional fields are kept on a grid one leaf thick: a leaf of 8³ is fixed
(ADR-0013), so a field one voxel thick in z still takes a leaf's eight layers. brodo has
no two-dimensional mode and is not expected to gain one (ADR-0012). An axisymmetric run is
a discretisation, its user's.

## 2. Crates and layers

| Crate | Contents |
| :--- | :--- |
| `brodo` | The sparse tree, `Topology`, `Field<T>`, `Grid<T>`, topology editing and `Remap`, `LeafManifest`, `ValueAccessor`, leaf-parallel updates and gather, `GridView`, the file profiles, the Hermite data format, levels of grids, OpenVDB files, checking output (slice PNG, VTK) |
| `colino` | The way meshes come in: `Mesh`, reading STL, OBJ and 3MF, a mesh's conversion to a narrow-band SDF and to Hermite data on brodo's tree, and writing a mesh as binary STL (ADR-0064) |
| `pentola` | Topology analysis (connected-component labelling, flood fill, Euler characteristic), morphology (dilation and erosion of topology and values), the topology report of a conversion, and operations on signed distance fields: their surfaces by surface nets and Dual Contouring, Booleans, offsets, openings, closings and shells, and mass properties and voids, on brodo's tree (ADR-0063, ADR-0064) |
| `mestolo` | A command that looks inside brodo's files: what they hold, a slice as PNG, a conversion to `.vdb` or `.vtu` (ADR-0050) |

The dependency order between crates is CODING.md Rule 11, listed in
`scripts/audit/project.py`.

## 3. Repository layout

```
./
├── AGENTS.md, ARCHITECTURE.md, ROADMAP.md, README.md
├── PLANNING.md, CODING.md, TESTING.md, AUDITING.md
├── PROVENANCE.md, CHANGELOG.md, SECURITY.md, LICENSE-MIT, LICENSE-APACHE
├── Cargo.toml, Cargo.lock, rust-toolchain.toml, clippy.toml, rustfmt.toml,
│   deny.toml, .betterleaks.toml, .gitignore, .gitattributes
├── .agents/hooks.json           # Antigravity: the guard hooks
├── .cargo/mutants.toml          # cargo-mutants: the equivalent mutants (TESTING.md T11)
├── .claude/settings.json        # Claude Code: the guard hooks
├── .github/workflows/           # GitHub Actions: the gate and the mutation run (ADR-0034)
├── docs/adr/                    # decision records
├── docs/formats.md              # the bytes of each file brodo writes
├── docs/logo/                   # the logo, light and dark, and the icons, as SVG and PNG
├── scripts/audit/               # the audit, and project.py, its settings
├── scripts/hooks/               # git and agent hooks
├── crates/brodo/, crates/colino/, crates/pentola/, crates/mestolo/
│                                # each crate's LICENSE-MIT and LICENSE-APACHE link to the root's
├── spikes/                      # throwaway prototypes, never in the build
├── fuzz/                        # cargo-fuzz targets, outside the workspace (ADR-0006)
├── target/, out/                # build and run output, git-ignored
```

## 4. `brodo`

### 4.1 The tree (ADR-0013)

- Four levels: a root `BTreeMap` keyed by coordinate → internal nodes of 32³ → internal
  nodes of 16³ → leaves of 8³ (512 voxels).
- Each node marks its children and tiles by bit masks. A child's offset among the children
  is the count of children before its mask's word, kept beside the mask as a `u16` a word,
  plus `count_ones` within the word; children are walked by `trailing_zeros` (ADR-0013).
- A **tile** stands for a uniform region in a child's place, without a leaf. The
  **background** is the value outside the tree.
- A leaf holds no per-voxel active state: all 512 voxels are active (ADR-0025).
- Activating a voxel creates its leaf, and the nodes above it, where none is; inside a
  tile it changes nothing. Splitting a tile turns each level on the path to the voxel into
  a node whose other children are tiles, down to one leaf.
- Nodes live in one arena (`Vec`) per kind, referred to by `u32` index. The concrete node
  types are generated by a macro.
- Voxel coordinates are three `i32`. The world transform (voxel size and affine map) is
  grid metadata.

### 4.2 Topology and fields (ADR-0014)

```rust
pub struct Topology { /* the tree, its stamp, its leaves and tiles numbered */ }
pub struct Field<T> {
    leaf_values: Vec<T>,   // leaf count × 512, outside the leaves
    tile_values: Vec<T>,   // one per tile
    background: T,
}
```

- Where a tile is belongs to the topology; its value belongs to each field.
- A topology numbers its leaves and its tiles in the Morton order of their origins, rebuilt
  at each `commit`; tiles never share an origin, so the order is total. Leaf numbers, and
  so the order of field values, follow it. A voxel is located through the tree, then
  numbered. `Topology::leaf_voxels` gives a leaf's voxel coordinates in the order of its
  values, x fastest, then y, then z; `TileLevel::edge` a tile's edge in voxels.
- A leaf or tile number is also made from its `u32`; one its topology did not give is
  refused where it is used. A field's background is set by `set_background`, its leaves'
  and tiles' values unchanged (ADR-0062).
- `Grid<T>` binds one `Topology` and one `Field<T>` for single-field use, with the merge
  rule chosen when it is made (the same-bits rule unless another is given). Its `edit`
  takes the edits as a closure, commits them and remaps the field in one step; if any part
  fails, the grid is unchanged. Its field is written through the grid (`par_update_leaves`,
  `leaf_mut`, `set_tile`), never handed out to be replaced, so that it is always the
  topology's (ADR-0014). A grid is made from a topology and a field on it, such as one
  thawed from a file, by `from_parts`, which refuses a field of another topology, and given
  up by `into_parts`; `replace` takes a new topology and the remap to it, a dilation's or
  an erosion's, its field remapped, and changes nothing if the remap is not from its
  topology to that one. Edits failing with the caller's own error are made by the steps
  `edit` joins, its topology's copy edited, committed and given to `replace` (ADR-0059).
- Topology changes (activation, removing a leaf, adding, splitting, merging and removing
  tiles)
  go through an editor (`TopologyEditor`) and take effect at `commit`, which
  returns a new topology and a `Remap` to it, and leaves the old topology usable; dilation
  and erosion (§8) are `pentola::morphology` functions returning such a pair. Every
  field on the old topology is remapped by it. Removing a leaf removes the nodes it leaves
  empty; in a tile it is refused (ADR-0025). Removing a tile, at any level, does the same
  (`remove_tile`), so that a region a tile held is the background again in one call; a
  leaf or tile the same edit puts there starts from the background (ADR-0059). Pruning is
  merging: `merge` turns the child
  holding a voxel into one tile, its values merged by the remap's rule; there is no
  whole-tree prune, which a caller builds from `merge`, `deactivate` and `remove_tile`. Every tile in a region becomes leaves by one
  `split_tile` per leaf origin in it that a tile holds, in one editor, so one `Remap`; there
  is no operation of its own until a benchmark shows the calls cost (ROADMAP.md §4, R8).
- Every topology carries a stamp unique in the process. A field records the stamp of the
  topology it was made or remapped for; using it with another topology, a remap included,
  is the typed error `StaleField`.
- `Remap` records, for each new leaf, where its values come from: an old leaf, the tile it
  was split from, or the background. For each new tile it records an old tile, the
  background, or the parts it merges: old leaves and old tiles, in one list for all merged
  tiles, each tile holding its range in it. A split leaf takes each field's own tile value.
  A region whose leaf the edit removed is the background to the commit: a leaf or tile the
  same edit puts there takes nothing of the removed values (ADR-0014).
- A `Remap` is also made between two unrelated topologies (`Remap::between`), so that a
  field is moved onto another topology by the same `Field::remap`: each new leaf voxel takes
  what the old topology holds there, or the background; each new tile the old tile
  covering it whole, the background where the old holds nothing in its region, or else
  the merge rule applied to what each leaf-sized region of it holds, empty regions counted
  together among its parts. A new root tile over anything but one old root tile or nothing
  is refused, as a merge into a root tile is (ADR-0014).
- Two topologies have a union (`Topology::union`) covering every voxel either covers and
  no other: every leaf of either, and a tile wherever either covers a region whole and
  neither holds finer content in it. The finer is kept: a tile holding the other's leaf or
  smaller tile is split down to it, as `split_tile` splits, each level on the way a node
  whose other places are tiles one level down. So each of its tiles is covered whole by a
  tile of an input or by nothing, and a field of either moves onto it by `Remap::between`
  without a merge. It is the same whichever input comes first (ADR-0014).
- A merge takes leaves and tiles at once, into a tile in a lower node (from a leaf) or in
  an upper node (from a lower node); a region that holds nothing refuses it, so a merge
  changes values, not which voxels are active. Merging into a root tile is not built.
- An edit that removes a leaf or a node leaves its arena entry unreachable; `commit`
  rebuilds the tree's arenas from what the root reaches, so nothing unreachable outlives
  a commit.
- A merged tile's value comes from a merge rule given to each field's remap, which sees
  each value with the number of voxels holding it, `Fn(&[(T, u32)]) -> Option<T>`; `None`
  refuses the merge, and so the commit's remap, with a typed error. brodo provides the
  rule that accepts only values with the same bits. Rules run only for merged tiles that
  exist after the commit, in tile order, so the error does not depend on the thread
  count.
- Values are updated and the topology edited in separate phases; while values change, the
  topology is read-only.

### 4.3 Leaf manifest (ADR-0014)

The leaf manifest is part of a topology, derived from its tree and rebuilt at each
`commit`; the tree is the only source of truth. It holds, in leaf-number order (§4.2),
what lies one leaf away from each leaf in each of the 26 directions: a leaf, a tile, or
the background. A leaf's row is 26 numbers of 4 bytes and a `u64` of what each numbers,
112 bytes; a background neighbour is told by that alone, its number never read (CODING.md
Rule 5). `Topology::neighbours` and `neighbour` make a row's `Location`s, a tile with its
level taken from the topology's tiles. Directions are numbered with x fastest, and an
`Offset`, `topology::Offset`, is made from its number or its step as from what gives them
(ADR-0062); the manifest's module is private (ADR-0014). A
neighbour beyond the `i32` coordinate range is the background.

### 4.4 Access and parallel work (ADR-0015)

- `ValueAccessor` borrows `&Topology` and `&Field<T>`, and `ValueAccessorMut` `&Topology`
  and `&mut Field<T>`; each caches the last node path for nearby access, and is held one
  per thread. They serve reads beyond the neighbour table. Their field's stamp is checked
  once, when one is made. Only `ValueAccessorMut` writes (`set`), and only voxels of
  leaves; a write to a tile's or the background's voxel is a typed error naming
  what holds it, since values change while the topology is read-only (§4.2).
- Leaf-parallel work runs on `rayon`, in the caller's pool: the global one, or the one a
  caller's `ThreadPool::install` or `RAYON_NUM_THREADS` sets, so that it shares its threads
  with a caller's own parallel loops (ADR-0015). No `rayon` type appears in brodo's API.
- The leaf-parallel update reads the old field by `&` and writes the new field by
  `&mut`, one 512-value chunk per leaf. Its function may fail; the error returned is that of
  the lowest-numbered failing leaf.
- A gather copies a leaf and one ghost layer from its 26 neighbours into a dense 10³
  array, filling missing neighbours with tile or background values; `gather_wide` copies
  one, two or three layers (`GhostWidth`) into a caller's `Vec` of (8 + 2w)³ values. A
  read beyond the window goes through `ValueAccessor`, faster than `Field::value_at`
  there (ADR-0015). Several fields of a leaf are gathered one call each.
- Reductions have a fixed-order mode whose result does not depend on the thread count: a
  partial result per leaf, in parallel, folded in leaf order.

### 4.5 Topology analysis and morphology

They are in the `pentola` crate (§8, ADR-0063).

### 4.6 Frozen view (ADR-0016)

- `freeze()` packs tree and values into one contiguous byte buffer, read as
  `GridView<'a>` without copying, through `zerocopy`.
- The header places each section by its offset from the start, in 32-byte blocks; a link
  between nodes is a number within its section: a node's first child and first tile, the
  rest found from its masks. Every structure is 32-byte aligned, little-endian, and laid out
  in `u32` words.
- Layout version 2: a header, the root table, upper nodes, lower nodes, leaf values and
  tile values, in that order; its bytes are in [docs/formats.md](docs/formats.md) §2. A
  reader checks every rule its writer keeps (§2.5, ADR-0052); version 1 is not read
  (ADR-0054).
- A node's masks number its children's places in Morton order, so that its children,
  being consecutive in that order, are found as its first child's number plus the set bits
  below the place; no list of child numbers is stored. Tile values follow the same rule.
- A view is made only from a buffer it has checked whole: alignment, magic number,
  version, value type, every section within the buffer, every node's children and tiles
  within their sections, padding, sections with no gap, nodes in Morton order, and each
  node's first child and first tile, so that every node, leaf and tile value is reached
  from one place. Another version is a typed error naming it.
- A view thaws into an owned `Topology` and `Field<T>` (`GridView::thaw`), or into a field
  on a topology holding its leaves and tiles (`thaw_on`), by walking its nodes once; the
  topology numbers them in its own order, so that one buffer gives one topology. Views whose root tables, nodes and
  counts agree hold one tree (`same_topology`) (ADR-0042).
- Where a view's leaves and tiles lie is read without thawing (`GridView::regions`), by
  the same walk: each leaf's origin by leaf number, each tile's level, origin and value by
  its place among the tile values, a `TilePlace`, as `ViewLocation` names them, not the
  thawed topology's tile number (ADR-0042's amendment of 2026-12-16); they are the leaves,
  tiles and values `thaw` gives, and no leaf value is copied (ADR-0042).

### 4.7 Files (ADR-0016)

| Profile | For | Content | Read by |
| :--- | :--- | :--- | :--- |
| **cache** | passing between processes, replaying frame caches | the `GridView` buffer, uncompressed | memory mapping, no copy |
| **archive** | storing, shipping | metadata, topology and value blocks in chunks of 512 leaves, each compressed by `lz4_flex`'s block format (ADR-0016) | decompressing chunks, in parallel, into a `GridView` (one copy) |

#### In every file

- Each format's module reads and writes in one shape (ADR-0055): `from_bytes(bytes, …)`
  reads bytes and `read(path, …)` a file, the limit last wherever reading makes more than
  its input; `to_bytes(…)` makes the bytes and `write(path, …)` a file. colino's mesh
  readers take the same shape (§5).
- A file's kind, a frozen grid, a cache file, an archive or a `.vdb`, is told by its first
  eight bytes, its magic number (`kind::FileKind::of`), whatever features are built; that
  the rest is of the kind is its reader's to check (ADR-0056).
- A file brodo writes at a path, a cache file, an archive, a `.vdb`, a `.vtu` or a PNG, is
  written whole: to a hidden file beside it, flushed and renamed over it, so that a reader,
  a mapping process among them, sees the old file or the new one; the directory must be
  writable, and a process killed while writing may leave the hidden file behind.
- Grids are found by name in every file brodo reads, every grid of the name in the file's
  order, since names may repeat: in a file read (`CacheFile::grids_named`), in an archive's
  listing (`Listing::grids_named`), and in a `.vdb` read for one name
  (`vdb::Options::with_name`), which skips each grid of another name unread (ADR-0016).

#### What a cache file or an archive holds

- A cache file holds a header (magic number, format version) and, per grid, its name, value
  type, voxel size and unit, affine transform, bounding box and free key-value metadata, the
  topology and the values; and entries of bytes, each a name, free pairs and bytes the
  profile does not read, for a format built on it, Hermite data's crossings among them
  (`CacheEntry::bytes`).
- A grid's metadata is a `GridMeta`, apart from `Grid<T>`, so that any topology and field
  can be written: a name, a voxel size per axis, a unit, a 3×4 affine transform from voxel
  to world coordinates, and free string pairs. The unit is a non-empty UTF-8 string brodo
  does not interpret; the voxel size and unit are always present. The bounding box is worked
  out from the topology when a file is written; a grid with no leaf or tile has an empty
  one, a variant of its own.
- A file read gives its grids and its entries of bytes each as a list in the file's order,
  `CacheFile::grids` and `CacheFile::bytes_entries`, a grid's facts, view and thawing
  reached from its `GridEntry` (ADR-0057).
- Names need not be unique among a file's entries, which their place tells apart; a `.vdb`,
  whose grids OpenVDB tells apart by name, refuses two of one (`VdbError::DuplicateName`).
- An entry read is written again as it was by `CacheEntry::copy` and
  `CacheEntry::copy_bytes`, its keys beginning `brodo.` kept and a grid's frozen buffer
  copied, not thawed, so that a Hermite set or an SDF passes between cache files and
  archives whole (ADR-0060).
- A bare frozen buffer, a file of its own, holds one grid's header, topology and values
  (docs/formats.md §2).
- A cache file's or an archive's grid thaws whole into its topology and an `AnyField` of the
  type the file states (`GridEntry::thaw`), refused if what thawing it is counted to make
  passes the limit given: each leaf its values' bytes and 1024 more, each tile 256
  (`GridEntry::thaw_size`). Its nodes are not counted, and make about twice the bytes they
  take in the file (`spikes/thawmemory/`, 2026-11-03; ADR-0050, ADR-0056).
- A cache file or an archive is also written one entry at a time, holding one entry's
  memory, each part once and in order: to any `Write`, a pipe among them
  (`cache::StreamWriter`, `archive::StreamWriter`), or at a path (`cache::Writer`,
  `archive::Writer`), replacing the file whole when finished, one dropped unfinished leaving
  the old file. Neither is told a count of entries, and neither writes version 2, whose
  directory comes first. Its bytes are those `to_bytes` gives for the same entries
  (ADR-0055, ADR-0067).

#### The cache profile

- The cache profile, format version 3: a header, each entry's metadata and payload, a grid's
  frozen buffer (§4.6), on block boundaries, then the directory and a last block holding the
  count of entries, so that a file is written front to back in one pass (ADR-0067); its
  bytes are in [docs/formats.md](docs/formats.md) §3.
- A reader checks the whole file, every grid's buffer and bounds included, before it
  answers, as docs/formats.md §3.4 states (ADR-0016, ADR-0052).
- Version 2, its directory after the header, is read too, and written by `to_bytes` and
  `write` when `WriteOptions` asks for it (`cache::Version`); version 1 is not read
  (ADR-0054).
- The version read is given as the type a writer is told it by, so that a file is written
  back at it: `CacheFile::version` a cache file's, `CacheFile::archive_version` an archive's
  for the cache file it is read into, and `archive::Listing::version` a listed archive's
  (ADR-0067's amendments of 2026-12-14).
- A cache file is read by copying it into an aligned buffer (`cache::read`) or by mapping it
  into memory without a copy (`CacheFile::map`, under the default feature `mmap`); both go
  through one parser. Mapping is brodo's only unsafe code, in one module (ADR-0008);
  `CacheFile::map` is an `unsafe fn`, its caller promising that the file stays unchanged
  while it is mapped.

#### The archive profile

- The archive profile, format version 3, under the feature `archive`, opted into: a header,
  each entry's metadata, its chunk table and its chunks on block boundaries, an entry of
  bytes cut every 256 KiB, then the directory and a last block holding the count of entries,
  as a cache file's (ADR-0067); its bytes are in [docs/formats.md](docs/formats.md) §8.
- Version 2, its directory after the header, is read too, and written on request as a cache
  file's is (`archive::Version`); version 1 is not read (ADR-0054).
- A reader decompresses the chunks in parallel into the cache file of the same entries and
  checks it as a cache file, so that an archive is read as a `CacheFile` (`archive::read`);
  at a path it reads one entry at a time, holding the cache file and one entry's compressed
  bytes, the last block and the directory first, a pipe or a device read whole (ADR-0016's
  amendment of 2026-11-28); it also checks the rest docs/formats.md §8.4 states, how each
  grid is cut into chunks among it, but not that a chunk's compressed bytes are brodo's
  compressor's.
- An archive carries no checksum (ADR-0016). It is written whole, as a cache file is.
- An archive's grid of a floating value type may store its leaf values quantised, the writer
  choosing per grid (`archive::EntryOptions`' `archive::Encoding`): as IEEE 754 binary16,
  byte-shuffled, or as 8 bits over each component's range across its leaf values, each read
  back within the bound docs/formats.md §8.5 states; the background and the tiles stay
  exact.
- A value the encoding cannot hold is refused at write (ADR-0016).
- A grid read from an archive, whole or as a region, gives the encoding it was written with,
  and a cache file's grid `Exact` (ADR-0062).
- One grid's region, a box of voxels, is read from an archive without its other leaf chunks
  (`archive::read_region`): the grid's first and tile chunks and the leaf chunks holding a
  leaf that meets the box are decompressed, each into a buffer of its own, and checked as
  docs/formats.md §8.6 states; a chunk not decompressed is not checked.
- A region's `RegionView` answers every voxel within the box and refuses one outside it,
  whatever the chunks held cover, so that what it answers does not follow from how the grid
  is cut (ADR-0016).
- A region read at a path reads only the header, the last block, the directory, every entry's
  metadata and chunk table, and the chunks it decompresses, one call each in parallel,
  within the length the file reports, its limit bounding the bytes read; the padding of a
  part it does not read is not checked.
- An archive is listed without decompressing a chunk (`archive::list`): each grid's number,
  metadata, bounds, value type and encoding, and each entry of bytes' name, pairs and
  length, from its directory and metadata, checked as docs/formats.md §8.7 states; a grid
  found there is read alone as the region of its bounds (ADR-0016). Listed at a path, it
  reads only the header, the last block, the directory and every entry's metadata and chunk
  table.

#### OpenVDB files

- OpenVDB files (`.vdb`), under the feature `vdb`, are written by brodo itself, grids of
  `f32`, `f64`, `[f32; 3]` and `[f64; 3]` on its tree, as one file OpenVDB 14 reads with
  brodo's values where brodo samples them (docs/formats.md §9, ADR-0045, ADR-0046); every
  leaf voxel and tile is written active, the unit, voxel size and free pairs but
  `brodo.sdf.version` are not, a vector grid states no vector type and is of `class`
  `unknown` whatever its pairs, and two grids of one name are refused. Grids of `u8` and
  `u32` are not written, OpenVDB having no grid of either.
- `.vdb` files are read back, with those OpenVDB 12 to 14 writes by default, as
  docs/formats.md §9.7 states (ADR-0047): each float, double and vector grid with its name,
  transform, voxel size, string metadata and a unit the caller gives; every leaf voxel's
  value, active or not, and each tile that is active or whose value's bits differ from the
  background's.
- A float grid whose `class` is `level set` is read as stating the SDF convention
  (docs/formats.md §5), `class` replaced by `brodo.sdf.version` = `2`, when its three voxel
  sizes lie within 16 ε (`f64::EPSILON`) of each other, relative to the least, its
  background is positive and finite, every leaf value lies within ±background, none NaN, and
  every tile kept is ±background; any other grid keeps `class`, a double level set among
  them, so that an SDF brodo writes reads back stating the convention. That the values are
  signed distances, negative inside, is not checked, and is taken from OpenVDB's convention
  for level sets.
- Other grids, half-float and instanced ones among them, are skipped and their names
  returned; a file §9.7 does not take is refused.
- The limits `vdb::from_bytes` and `vdb::read` take in their `vdb::Options` bound what
  reading makes, besides the file's bytes, counted before it is made: a leaf twice its
  values' bytes and 1024 more, a tile kept 256, a lower node 2560 and an upper node 18 432;
  a grid skipped nothing. A node's values are taken one by one as they are read, but for the
  bytes they decompress into, at most a node's 32 768 values', 768 KiB for `[f64; 3]`, held
  while it is read and not counted (ADR-0047's amendment of 2026-12-16). `vdb::read`'s
  limits bound the file's length too.
- What a file makes stays within its count, its least margin on upper nodes, where it makes
  617 MB against 696 MB counted (`spikes/vdbmemory/`'s cases, measured 2026-11-03;
  ADR-0047).

### 4.8 Value types

A field holds any type implementing brodo's `Value` trait: `Copy`, `Send` and `Sync`, with
a comparison by bits for merge rules, and nothing of its bytes. `Value` is open: a field,
its parallel update, gathers, accessors and analyses take a type of a user's own. Frozen grids and cache files hold only `Stored` types, a sealed
trait over `Value` that brodo implements for `f32`, `f64`, `u8`, `u32`, `[f32; 3]` and
`[f64; 3]`, each named by a type code brodo assigns and laid out as bytes by `zerocopy`
behind the seal, so that zerocopy is in no public bound (docs/formats.md §1.1, ADR-0029). A
stored type is named at run time by `ValueType`, which gives its code and its name and is
what a file's accessors and errors name a type by; a field of a type chosen at run time, a
grid read from a file whose type its reader did not choose, is an `AnyField`, one variant a
type (ADR-0056), from which `Field<T>::try_from` takes a field of `T`, giving the
`AnyField` back otherwise (ADR-0062).

### 4.9 Hermite data (ADR-0032, ADR-0051)

A format any producer writes and any reader reads without knowing the producer: a sign at
each lattice point and, on each edge whose ends differ, where a surface crosses it, its
normal there and its group (Ju et al. 2002). The producer's methods are its own; colino's
are in ADR-0030.

- Lattice: point v at the corner of voxel v, the image of v under the grid's transform,
  the sampling lattice of an SDF on the same topology shifted by −h/2. Point v owns its
  +x, +y and +z edges.
- A set, `brodo::hermite::Hermite`, is a sign field on a topology (`u8`, 1 inside, 0
  outside) and its crossings, held only on the edges that hold one (`Crossings`): per
  leaf and axis a mask of the points whose edge holds one, and each crossing's fraction
  (`f32`), normal (`[f32; 3]`) and group (`u32`), with a table naming each group, group 0
  `""`. A producer builds the crossings leaf by leaf (`Crossings::builder`), and a reader
  asks for one by leaf, `tree::Axis` and place.
- An edge has a crossing exactly when the stored signs of its ends differ, tiles' and the
  background's included; its owner is then a leaf point. The fraction is the crossing's
  place from the edge's lower end, in [0, 1]; the normal is of unit length within 1e-6,
  its component along the edge, where not zero, pointing from the inside end outward; the
  signs' background is 0.
- A set is checked whole when made and when read; a broken rule is a typed error naming
  the point, the axis and the rule. Of several broken rules, which is named is not
  promised.
- In a cache file, of version 3 or 2, a set is its sign grid and an entry of bytes holding its
  crossings, told apart by keys beginning `brodo.hermite.` in their free pairs, the sign
  grid holding the group table ([docs/formats.md](docs/formats.md) §4.1). A set of an
  earlier version, its keys beginning `hermite.`, is refused by its version, not read
  (ADR-0053). A reader reads a set in place, without a copy, the sign grid's nodes walked
  from its root table, each reached once and every leaf reached, and an entry's masks held
  to the sign grid's leaves (§4.2).
- A producer's own information, such as edges it found no surface for, is not in the
  format; it reports it beside the set.
- On levels of grids (§4.10) a set is `HermiteLevels`: signs and crossings a level, and one
  table of groups (ADR-0068). Level 0 keeps the rules above. A finer level is judged over its
  region, the closed blocks over the refined octants, whose upper faces' points and edges
  belong to the leaves past them. A point there in no leaf has the sign of the level above, at
  half its coordinates rounded down; an edge has a crossing exactly when its ends' signs, read
  so, differ, and its owner is then a leaf point; and a point two levels have has one sign. An
  edge that leaves the region for a point in no leaf is not judged, but for its crossing's own
  values. A leaf past the refined octants is not refined itself. In a file the set has keys of
  its own, beginning `brodo.hermite_levels.`, on a set of levels of the same name
  ([docs/formats.md](docs/formats.md) §12), and `HermiteLevelsView` finds it and checks it
  whole, in place; a reader of sets alone does not find it.

### 4.10 Levels of grids (ADR-0068)

A finer grid laid where a coarse one is not enough, as ordinary grids, each of half the
voxel size of the one above it. The tree, the topology, a field and a grid's bytes are as
for a grid alone.

- Level 0 is the coarsest. Corners are aligned: voxel v covers voxels 2v to 2v + 1 of the
  next level along each axis. An octant, 4³ voxels of a leaf numbered x + 2y + 4z by its
  half along each axis, is what one leaf of the next level covers. A refined leaf stays in
  its level.
- `brodo::levels::Levels` is a topology a level and, for each level but the finest, a mask
  a leaf of its refined octants. The mask says what is refined: an octant may be marked with
  no leaf over it, where the next level holds only its background, and a leaf may lie past a
  marked octant's upper sides, for the lattice points and edges there (§4.9). `is_full` says
  that neither is so, as for a field given at every voxel of its region. A leaf elsewhere, a
  tile on a level but level 0, and a leaf refined where the next level's coordinates leave
  the `i32` range are refused. Of several faults, which is named is not promised.
- A leaf's children and parent are asked for by number. `faces` lists where a level's leaves
  lie against a coarser level's, each voxel face of the finer side once, however many steps
  apart the two are; it asks for a full set. Levels side by side may differ by more than one
  step, and `is_graded` says whether any do, over an edge or a corner too.
- `Levels::edit` changes the refined region: octants are refined and coarsened on any level
  and level 0 itself edited, and one commit gives the new set and a `Remap` a level (§4.2).
  A new leaf's values are the background until its user fills them. The number of levels
  stays. The cost follows the whole set, not what changed.
- What a value becomes across a level's edge, interpolated, averaged or as a flux, is its
  user's.
- `LevelsAccessor` reads a field on levels, one `Field` a level, by voxel: one in no leaf of
  its level is read from the level above, at half its coordinates, each rounded down, and so
  on up to level 0, whose tile or background answers last. A finer level's background is
  never read, and the level that answered is given with the value. It only reads, keeps the
  leaf that answered last, and is held one per thread.
- In a cache file, of version 3 or 2, or an archive, a set is one grid or more a level and
  an entry of bytes holding the masks, told apart by keys beginning `brodo.levels.`
  ([docs/formats.md](docs/formats.md) §11). `LevelsView` finds a set and checks it whole, in
  place. A writer refuses metadata holding a key beginning `brodo.`: a finer level is no SDF
  by §5.1's convention, nor a Hermite set alone, its region's edge breaking both; Hermite
  data on levels are written by `HermiteLevels` (§4.9).

## 5. `colino` (ADR-0017, ADR-0064)

### 5.1 Conversion

- Input: STL (binary and ASCII), OBJ, 3MF, in that order, each under a default feature a
  user may leave out (`stl`, `obj`, `threemf`; ADR-0036) and read into a `Mesh` of `f64`
  vertices, `u32` triangles, a group per triangle (ADR-0030) and the file's unit, if any,
  under limits its caller sets, with no default (ADR-0026), from bytes (`from_bytes`) or a file (`read`), as
  §4.7's readers are shaped (ADR-0055); or of any of them, its format told from its bytes
  (`any`: a ZIP header is 3MF, a binary STL's length or a first word `solid` is STL, and
  anything else OBJ), a format whose reader the build leaves out refused. Badly oriented, holed and degenerate meshes are
  accepted as they are; `Mesh::welded` joins vertices at equal positions, never within a
  tolerance. A 3MF package is read through `rawzip`, `miniz_oxide` and `quick-xml`, its
  model as a stream; the mesh holds every build item placed by its transforms. STEP and
  other boundary representations are not read: a user working with B-reps triangulates
  with its own kernel and passes a `Mesh`, its faces' names as triangle groups (ADR-0030,
  ADR-0031).
- Output of a mesh: binary STL, under the feature `stl`, as bytes (`to_bytes`) or a file
  (`write`), replaced whole as brodo's files are (§4.7), its bytes docs/formats.md §10's
  (ADR-0055, ADR-0064).
- Grid: the caller's voxel size, on the world's lattice unless given another origin; each
  voxel sampled at its centre (ADR-0027).
- Distance: to the nearest triangle, through a BVH of axis-aligned boxes, worked in `f64`
  to within the rounding of the coordinates over the sine of a triangle's sharpest angle,
  at most √ε of the triangle's size for the thinnest (ADR-0027), and stored as the nearest
  `f32`; an outside voxel whose distance rounds to zero holds +0.
- Sign: inside where the generalised winding number is 1/2 or more, by Barill et al.'s
  far-field approximation (β = 2, second order) or the exact sum, by default; or, as an
  option that does not depend on orientation, where most of the three lines through the
  point along the axes cross the mesh an odd number of times, a line with an odd count not
  voting and a tie outside, a line exactly on an edge or a corner counted as if moved by
  (ε, ε²). A point on the mesh, at distance exactly 0 from a triangle with area, is inside
  whichever is asked for, as in Hermite data, a triangle with none holding no surface, and an inside voxel whose distance rounds to zero holds
  −`f32::MIN_POSITIVE`, so that `v < 0` finds it. Both are worked in `f64`: the
  approximation holds for a mesh whose size lies between 10⁻⁷⁵ and 10⁷⁵, the exact sum
  between 10⁻¹⁰⁰ and 10¹⁰⁰. The winding number holds where parts
  pass into each other or walls are doubled; parity holds where faces are turned, at a
  point across a hole at most one of its three lines passes through, and in cavities; within a missing cap's sag a line across finds nothing
  (ADR-0027).
- Output: leaves only in a band of ±N voxels around the surface (N = 3 by default), values
  signed distances clamped to ±N·h. A leaf-sized cell is a candidate when it overlaps a
  triangle's box grown by N voxels and its centre lies within (N + 4√3)·h of the triangle,
  its centre's distance to a corner being 4√3·h; it stays a leaf when one of its voxels
  lies within the band; negative tiles inside, each region classified once,
  from the root region down, by its centre's sign; the positive background outside. Beyond
  the band of an open mesh, where the inside is not defined, the boundary the signs give
  across a hole follows the regions, as coarse as the tiles there. The same mesh and
  options give the same topology and the same field bytes whatever the thread count. No
  dense grid: memory follows the band's volume. These are brodo's SDF convention, version
  2, which the grid's `extra` names under the key `brodo.sdf.version`
  (`brodo::meta::SDF_KEY`, ADR-0039, ADR-0053) so that any producer can claim it.
- Resuming: a conversion is rebuilt from a grid read back from a file, its topology, field
  and metadata, with the sign and accuracy it was made with, which the file does not
  record; a grid not marked as this convention's version is refused, and that the
  distances, sign and accuracy are the conversion's is taken on the caller's word.
- Hermite data: a set in brodo's format (§4.9) on the conversion's topology, its signs
  found by the conversion's sign and its crossings found by a watertight edge test, with the count
  of crossed edges no triangle was hit on beside it, whose crossing is the nearest triangle's:
  of triangles whose distances to the edge are equal within their rounding, which is taken
  is not promised. An edge whose inside end lies on the mesh takes, of the triangles with
  area holding that end, the one whose normal lies most along the edge, so that at the
  mesh's edges and corners its normal is of the face the edge leaves through (ADR-0030).
- A region alone, for a level of grids (§4.10, ADR-0068): `region::Source` builds a mesh's
  tree once, for the whole's conversion and Hermite data and for any region's. A region is
  given by its leaves and holds those of them the band has, and those past their upper sides,
  where the points and edges of its upper faces belong (§4.9). Its distances, signs and
  crossings are bit for bit those of the whole converted and cut to those leaves, for a closed
  mesh, consistently oriented where the sign is the winding number's; the sign past the leaves
  is found as theirs is. It holds no tile, and a place of the region in no leaf is inside or
  outside as the level above says, so its field is not marked as an SDF of brodo's convention,
  and its signs and crossings are a level's part of `HermiteLevels`, whose rule checks them.
- It reports changes; it does not repair a shape or choose where a grid is refined.

## 6. Visualisation (ADR-0018)

### 6.1 Checking output

In `brodo`, each behind a cargo feature:

- **A slice as PNG** (`brodo::slice`, feature `slice-png`, opted into, ADR-0036), along x, y or z
  at a given position, one voxel to a pixel. Signed distances take a diverging colour map
  centred on zero, with the zero contour drawn one pixel wide, two where neighbours of
  equal size and opposite sign meet, across leaves and tiles alike; other scalars a sequential one. The colour range is given by the caller, never inferred, and refused unless it is
  finite and not empty. A tile's voxels take its
  value's colour, hatched; the background is a flat grey; a value that is not a number is
  magenta; with no per-voxel mask (ADR-0025), nothing else is inactive. The same input gives
  the same bytes. The encoder is `png`, pure Rust. The slices kept as golden images are
  written to `out/slices/` for a look by
  `cargo test -p brodo --test slice_images -- --ignored`.
- **A field for ParaView** (`brodo::vtk`, feature `vtk`, opted into, ADR-0036), written from the
  published file-format documentation and, for VTK_VOXEL's cell type, VTK's public Python
  API, never from VTK's source, as one ASCII UnstructuredGrid (`.vtu`): a
  VTK_VOXEL cell per leaf voxel, a tile one cell of its region's size, in index space,
  points shared and `Float64`, values as cell data (ADR-0018, B-012): a scalar field as
  `Scalars`, a field of `[f32; 3]` or `[f64; 3]` as three-component `Vectors`, one field
  per file. A NaN, or a NaN component, is written as `NaN`; an infinity is refused, since
  VTK reads `-inf` back as `+inf`. The same input
  gives the same bytes. The files read back in VTK are written to `out/vtk/brodo/` by
  `cargo test -p brodo --test vtk_reference -- --ignored`, and checked by
  `out/vtk-venv/bin/python -I spikes/vtk/check.py out/vtk/brodo`. Binary data waits for
  its header's documentation.

### 6.2 No viewer

brodo builds no viewer (ADR-0018). A grid is seen as a slice in PNG or a field in ParaView
(§6.1), through `mestolo` (§6.3), or as `.vdb` in the tools that read it (§4.7); an
application shows grids in its own interface (§1).

### 6.3 `mestolo`

A program, `mestolo`, and the library it is a thin user of, in an application crate of its
own (ADR-0050), for someone who receives a cache file, an archive or a `.vdb` and writes no
Rust. It uses no GPU and no window.

- **Input**: a file's kind is told by its first bytes; a bare frozen grid and any other
  file are refused by name. `-` is standard input, a file named `-` being `./-`. A
  regular file is read at its path, and a pipe, a device or standard input whole from the
  handle that gives its first bytes, refused once they are read where they name no kind
  read (ADR-0050's amendments of 2026-12-14 and 2026-12-16). Every file
  is read whole through brodo's readers, under a
  limit of 4 GiB that `--limit` changes, which bounds the file and what reading makes as
  each reader's does (§4.7); a cache file is read, not mapped. A cache file's or an
  archive's grids are then thawed by `GridEntry::thaw`, what thawing each is counted to
  make (§4.7) counted first against the same limit, all the grids' together. A `.vdb`'s grids take the unit `unstated`, OpenVDB stating
  none, and its grids brodo does not read are listed as skipped.
- **`info`** writes to standard output, one fact a line, the file's kind, a cache file's
  or an archive's format version as the file states it, a cache file's or an archive's
  entries of bytes by name and length, and each set of Hermite data it holds (§4.9) by its
  name, in the order of the first entry naming it, with its crossings and its groups'
  names, or, a set refused, why; then each grid's facts indented under its name: its value
  type, an archive's grid its encoding, `exact`, `binary16` or `8bit`, unit, voxel size, transform, the bounds of its leaves and tiles,
  their counts, the voxels they cover, all and those in leaves and in tiles, its
  background, the least and greatest of each component over its leaf voxels and tiles, a
  NaN never among them and of equal values the first in leaf order, then tile order, and
  its free pairs. Every string the file holds, a name, the unit and each pair's key and
  value, is written quoted and escaped as Rust's `{:?}` escapes it, so that none moves a
  terminal or makes a line; an error naming one escapes it too. A line once written keeps
  its name, its form and its place after the lines before it; a later MINOR may add a line,
  or a value a line did not take, so that a reader finds a fact by its name (ADR-0050's
  amendment of 2026-12-16).
- **`slice`** draws a plane of a scalar grid as PNG by §6.1's slice, across the grid's
  bounds in the plane's two other axes, refusing an image above 2²⁶ pixels and a plane
  beyond the bounds along its axis, one at either end drawn. A level set,
  by brodo's `brodo.sdf.version` or OpenVDB's `class` of `level set`, takes the diverging map
  saturated at its background's magnitude; another grid the sequential map from its least
  finite value to its greatest, an infinity drawn at the range's end. `--component x|y|z|magnitude` draws a component of a vector
  grid, or its length found without overflow, as a grid of those values of `f64`, leaves,
  tiles and background, takes the sequential map; a vector grid without it, and a scalar
  grid with it, are refused. `--range MIN,MAX`, finite and the first below the second,
  draws the sequential map over that range, a level set's included. `--region
  U0,V0,U1,V1` draws those of the plane's two other coordinates, inclusive, in place of the
  bounds, beyond them as background, the image's size refused as above.
- **`convert`** writes, in the format `--as` names or else by the output's name, `.vdb`
  or `.vtu`: every grid or the one `--grid` names as `.vdb` (§4.7), refused naming every
  grid of a type it does not hold, `u8` and `u32`, with its value type, and then, writing
  every grid of a `.vdb`, every grid of it brodo does not read; or, by
  `--skip-unsupported`, every grid it holds, each other named on standard output, with its
  value type or as not read, once the file is written, and none left refused,
  `--skip-unsupported` for `.vtu` a command line refused; one grid as
  `.vtu` (§6.1); or, by
  `--as cache` or `--as archive`, a cache file or an archive (§4.7), a
  cache file's or an archive's entries copied as they were, its grids and then its
  entries of bytes, and a `.vdb`'s grids as read, or the one grid `--grid` names, those
  brodo does not read refused or, by `--skip-unsupported`, named as for `.vdb`. An
  archive stores the leaf values of its grids of a floating value type in the encoding
  `--encoding` names, `exact`, `binary16` or `8bit`, `exact` unless given, its other grids
  and its entries of bytes exact, a value the encoding cannot hold refused with the grid's
  place; `--encoding` without `--as archive` is a command line refused. A cache file or
  an archive is of the format version `--format-version 2|3` names, 3 unless given, not
  the input's; without `--as cache` or `--as archive` it is a command line refused.
- **Output**: a file at the output's path, or a path naming no file, is refused before the
  input is read, unless `--force` is given for the first; the file is written by brodo's
  writers, whole (§4.7). `-o -` writes it to standard output instead, a cache file or an
  archive of version 3 one entry at a time by its `StreamWriter` and any other made whole
  first; `convert` then needs `--as`, `--force` with it is a command line refused, and
  `--skip-unsupported`'s names go to standard error. A
  command line refused, none given among them, exits with status 2, a command failing
  with 1, its error on standard error, and standard output closed by its reader, as by
  `head`, ends it quietly with status 0, but where a file is written to it, cut short,
  which fails with 1, and standard error closed loses the error's message and not its
  status; `help` writes the usage to standard output, `help` with a command's name, or
  `-h` or `--help` among its arguments before `--` and not as an option's value, that
  command's usage, `help` with another argument, or more than one, being a command line
  refused; and `--version` or `-V` `mestolo` and its version, any argument after it a
  command line refused (ADR-0050).
- **Library**: `parse` gives a `Command`, each command's variant holding a
  `#[non_exhaustive]` struct of its input, output and options, `Info`, `Slice` and
  `Convert`, so that an option added is not a break; `run` writes to two writers, the
  second taking what `convert` names beside a file `-o -` writes to the first, and
  refuses a `Command` whose options do not go together as `parse` refuses its command
  line, whoever made it (ADR-0050).

## 7. Compatibility

- A promise breaks only in a release raising MAJOR (TESTING.md V2), and users
  depend on a version from crates.io, `brodo = "3"`, within which cargo resolves one copy
  for every crate of a program; brodo, colino, pentola and mestolo share one version (TESTING.md
  V1), and `rust-version` rises only with MAJOR or MINOR (V7; ADR-0011, ADR-0040).
- The `GridView` layout and each file profile have their own format version (TESTING.md
  V6); a release reads its own and the one before it (ADR-0038).

## 8. `pentola` (ADR-0063)

Topology analysis and morphology on `brodo`'s sparse tree, the topology report of a
`colino` conversion, and operations on signed distance fields: their surfaces, Booleans,
Dual Contouring, offsets and shells, mass properties, and solids holding their Hermite data
through them (§8.3 to §8.8).

### 8.1 Analysis and morphology

- Connected-component labelling on the sparse tree, tiles included, with 6- or
  26-connectivity, of the voxels whose value meets a condition (`Fn(T) -> bool`), applied
  alike to leaf voxels, tiles and the background; no per-voxel mask is needed. Flood fill
  is the component of a seed, built on the labelling. Each component says whether it
  reaches the unbounded background outside the tree, and the outside's label is named.
  Labels are read a voxel, a leaf's 512 or a tile at a time.
- The units joined are the components of each leaf's voxels, found first for every leaf
  in parallel on a mask of the voxels meeting the condition, tiles, the empty places of
  lower and upper nodes, as runs along x within each node, and those of the root, and the
  outside (ADR-0013 and its amendment of 2026-12-16). Empty regions at the root are runs within the root's keys' bounding box,
  grown by one region: of keyless z, of keyless y within a keyed z, and of x between a
  keyed row's keys, each one unit, so enclosed background stays apart from the outside and
  no spread of keys is refused. Adjacency between regions of different sizes is found by
  descending the levels with an explicit stack, never voxel by voxel over a large region.
  Components are numbered in the order of their first unit, the outside first, a leaf's
  components in the order of their first voxels, x fastest, so labels do not depend on
  anything but the input, and a component holding the outside is component 0.
- The Euler characteristic χ of the voxels meeting a condition (ADR-0024): of the closed
  unit cubes under 26-connectivity, of the open ones under 6. Each lattice vertex owns
  the cells on its positive side, so χ sums a table of its 2×2×2 pattern; a vertex
  touching a leaf is summed by the leaf holding the first of its voxels, per leaf in
  parallel; elsewhere only the edges of the tiles meeting the condition are walked. A set
  holding the background is unbounded and refused.
- Dilation and erosion (ADR-0025), by k steps, 6- or 26-connected. Of a topology, on
  whole leaves: dilating adds a leaf at every background cell within reach of a leaf or
  tile, eroding removes every leaf within reach of the background, beyond the `i32` range
  the background as everywhere (§4.3), splitting a larger tile where it must; each returns
  its `Remap`. Of values on a fixed topology: a max or a min over the neighbourhood, k
  times, written to leaf voxels only, by a total order: a NaN above every number for a
  max and below for a min, of two NaNs the one of larger bits, numbers by IEEE 754's
  total order, −0 below +0. The 26-neighbourhood's cube is taken along x, then y, then
  z; the 6-neighbourhood's cross is folded whole.

### 8.2 Topology report

| Layer | Content | Method |
| :--- | :--- | :--- |
| 1. Global invariants | β₀, β₁, β₂ of the solid (φ < 0) and of its complement (φ ≥ 0) in the 3-sphere | β₀: components; β₂: complement components not reaching the outside; β₁ = β₀ + β₂ − χ |
| 2. Labelled connectivity | whether user-labelled regions lie in one complement component | flood fill |
| 3. Local risk | places thinner, or gaps narrower, than two voxels | from the mesh: a ray along each sampled point's normal, both ways; places with their boxes |

- Connectivity: the solid 26, its complement 6. The complement's β₀ is counted and held
  by tests to duality with the solid's β₂; its β₁ and β₂ are the solid's by duality, since
  under this pairing each lattice vertex adds as much to the complement's χ as to the
  solid's: β₁ the solid's, and β₂ the solid's components less one where there is a solid,
  and, by convention, 1 where there is none (ADR-0028).
- Reference for layer 1: the input's V − E + F when, welded, it is a closed 2-manifold,
  the solid's χ being half the surface's; otherwise none, the report saying why. Layer 3's
  check stands in for it where it is thin, for any input.
- Layer 2's regions are named points in world coordinates, finite or refused, each answered
  with its complement component, whether that reaches the outside, or the solid.
- Layer 3 samples points h/2 apart on every triangle and measures, along the triangle's
  normal both ways, the distance to the nearest other triangle: a side whose midpoint is
  inside by the conversion's sign is a wall that thick, otherwise a gap that wide. Points
  below 2h, of one kind and within 2h of each other, are one place, reported with its
  kind, its box, its least thickness or width and its count of points (ADR-0028). It
  samples, so a thin place between samples, or whose sides do not face along the normal,
  can be missed. Each place is checked in its box, grown by 2h and aligned to the voxels:
  the solid at h, the conversion's, and at h/2, the voxel centres the conversion's sign puts
  inside, compared by χ and by the solid's and the rest's components; differing, the
  conversion has likely changed the topology there, and agreeing does not show it has
  not. A box of more than 2²⁶ voxels at h/2 is not
  checked, and says so (ADR-0028).
- The report is of a conversion (§5.1) and its mesh. It is a structure serialisable with `serde` behind the feature `serde`: what may
  have changed, where it may lie (layer 3), and by how much.

### 8.3 Signed distance fields and their surfaces (ADR-0064)

- An `Sdf` is a `Grid<f32>` and its `GridMeta` by brodo's SDF convention (docs/formats.md
  §5): the metadata marked with its version, its transform one voxel size h along each axis
  and a translation, its background, the band's half-width, finite and positive, every
  value finite and every tile, wholly inside, below zero; a colino conversion is one. That
  its values are distances is taken on the caller's word (ADR-0064's amendment of
  2026-12-16).
- Surface nets give its zero set as a colino `Mesh` in world coordinates and the metadata's
  unit: a vertex in each cell between eight voxel centres where φ changes sign, the mean
  of its edges' crossings, φ interpolated linearly; and two triangles for each edge
  between voxel centres where φ changes sign, counter-clockwise seen from φ ≥ 0. Only
  edges from a leaf's voxels are met, the convention keeping tiles a band deep; a mesh
  whose vertices outgrow `u32`, or a cell past brodo's coordinates, is refused.

### 8.4 Booleans (ADR-0064)

- Union, difference and intersection of two `Sdf`s: at every voxel the smaller value, the
  larger of the first's and the second's negated, and the larger; the first operand is
  consumed, its metadata kept, and the second's leaves and tiles joined into it, a leaf
  where either has one and a tile or the background where the Boolean's value is one.
- Hard by default, or blended by a rolling ball of radius r, the union's value
  r − |(r, r) − (a, b)| where both lie within r, the smaller elsewhere; or chamfered by a
  bevel at c1 and c2, the union's value the least of a, b and
  (c1·a + c2·b − c1·c2) / √(c1² + c2²); a difference and an intersection by the union of
  negated values. A blend's value is clamped to the band; its topology is the hard
  Boolean's.
- Refused: a join's length not finite and positive; operands of different transforms,
  units or bands; a join reaching past the band, r for a round and
  c1·c2 / (c1 + c2 − √(c1² + c2²)) for a bevel; a tile of the root's size. An upper node's
  tile is split into leaf-sized tiles first.

### 8.5 Dual Contouring (ADR-0064, ADR-0068)

- Hermite data's surface (§4.9) as a closed colino `Mesh` by Dual Contouring (Ju et al.
  2002), in world coordinates by the metadata's transform, one voxel size along each axis
  and a translation, and in its unit: a vertex in each cell around a crossed edge, where
  its crossings' planes meet best, so that a sharp edge or corner the normals describe is
  kept; two triangles for each crossed edge, counter-clockwise seen from outside, split on
  the diagonal whose normals agree better.
- Its repair moves each vertex of a triangle with no area, or of two that cross, towards
  its cell's mass point, a bounded number of times. Where a vertex lies, how far it is
  moved and that none are left crossing are not promised; a cell the surface passes
  through twice has one vertex, so the mesh need not be a manifold there.
- Without the repair, when its settings ask so, every vertex stays where its planes meet
  best and a crossed edge's quad is split on either diagonal, triangles that cross or have
  no area left: a mesh to measure distances from, the repair moving the surface off the
  planes the data gives.
- Both triangles of a crossed edge are in its crossing's group, repaired or not, and the
  mesh has the set's group names; when every crossing is in group 0, it has neither.
- Refused: metadata brodo refuses, and a transform not one voxel size along each axis and a
  translation; the metadata's `extra` is not read.
- Of Hermite data on levels (§4.9), `dual_contour_levels` gives one closed mesh, each place
  at the finest level that covers it, however many levels lie between two places side by
  side. Its cells are each level's that are covered and not refined. An edge makes a polygon
  of the cells round it where one is of its own level and none finer: two triangles, or one
  where a coarse cell has the edge in its face. A set of one level gives the mesh of the set
  alone, bit by bit.
- A cell beside finer ones has its vertex by the crossings of its own twelve edges, which its
  level keeps, and by the finer ones on its faces only where it has none. Where a region
  ends, a manifold, a mesh free of folds, and a vertex near both walls of a gap narrower than
  a voxel are not promised.
- The metadata given are level 0's. Refused besides: a surface leaving a refined region
  through the plane where the finer level's coordinates end, which would be left open.

### 8.6 Offsets, openings, closings and shells (ADR-0064)

- An offset of an `Sdf` by r, outwards when positive: at every voxel s·d − r clamped to
  the band, d the distance from the voxel's centre to a mesh of the operand's surface
  and s the operand's sign there, on its metadata. The mesh is Dual Contouring's of
  Hermite data, without its repair, when it is given (§8.5), taken on the caller's word
  to be the SDF's surface on its lattice, so that a sharp edge or corner is kept;
  surface nets' otherwise (§8.3), its sharp edges cut. An offset by zero gives each
  voxel its distance to that mesh, and changes no voxel's side: d of an inside voxel is
  at least `f32::MIN_POSITIVE`, since a zero is outside (§8.3).
- The leaf-sized regions within |r|, the band and a voxel's diagonal of the operand's
  leaves are made leaves, the background's outwards and the tiles' inwards, up to the
  options' most, found by stepping from the leaves through regions of that kind alone, so
  that the work follows the regions made; then each
  leaf holding no voxel within the band is made a tile inside or left to the background.
- An opening by r is the offsets by −r and by r, a closing the two the other way round.
  Between them the first's surface is meshed again: by Dual Contouring, without its repair,
  of its Hermite data, found from the operand's as §8.8 has an offset's, when they were
  given; by surface nets otherwise.
- A shell of thickness t: at every voxel max(d, −d − t), d the signed distance as an
  offset finds it, the operand's value kept within a thousandth of t inside its surface;
  the regions an inward offset by t makes leaves are made so, and every tile left farther
  in, the cavity, is removed.
- The search for a surface's nearest point is the user's too: made over any mesh, it gives
  the point nearest a given one, its distance and its triangle, of triangles at one
  distance the lowest-numbered, or, bounded by a distance, nothing where the surface lies
  farther. An offset and a shell may take one in place of Hermite data, taken on the
  caller's word to be over the operand's surface. They look no farther than |r|, or t, and
  the band, past which a value is clamped whatever its distance.
- Refused: a distance not finite, a radius or a thickness not finite and positive, more
  regions made leaves than the options allow, and what meshing refuses.

### 8.7 Mass properties and voids (ADR-0064)

- An `Sdf`'s volume, centroid and inertia tensor about the centroid at unit density.
  Given Hermite data, taken on the caller's word to be its surface on its lattice, they
  are integrated over Dual Contouring's closed mesh by the divergence theorem, a signed
  tetrahedron from a point to each triangle, so that sharp edges are kept. Otherwise each
  leaf voxel counts the share clamp(½ − φ/h, 0, 1) of its cube, a plane's at φ from its
  centre, a tile by the same share of its value, the background nothing, each cube with
  its own second moment; a voxel on a convex edge counts more than lies inside it, so a
  sharp part's inertia comes out a few per cent over. One holding nothing inside is
  refused.
- Its surface's area: of Dual Contouring's mesh of Hermite data when given, repaired unless
  its settings ask otherwise (§8.5), taken on the caller's word to be its surface on its
  lattice, and of its surface nets mesh otherwise.
- Its closed voids: the components of the voxels with φ ≥ 0 under 6-connectivity (§8.1)
  that do not reach the unbounded background, each with its voxels, of leaves and the
  background alike, their volume, the box they fill and a voxel's centre in it, in the
  components' order; a void of the background alone, walled by leaves of inside voxels, is
  one.

### 8.8 Solids: Hermite data through the operations (ADR-0064)

- A `Solid` is an `Sdf` and its surface's Hermite data, taken on the caller's word to be of
  one surface on one lattice. Its Booleans, offset, opening, closing and shell give the
  values §8.4's and §8.6's functions give of the SDF, those of §8.6 given the data, and the
  result's Hermite data on its topology, so that Dual Contouring of a result keeps its
  sharp edges, and a further operation takes it.
- A hard Boolean's points are inside as its operands' are, joined by the operation, and its
  crossings are its operands': of two on an edge, the farther from the inside end for a
  union and the nearer otherwise, a normal of a solid taken away turned round. Where a
  blend's term gives the surface, a round's or a bevel's, the point's side and the crossing
  are those of §8.4's value of the distances to the operands' surfaces (§8.5's mesh,
  unrepaired), and the normal is that value's gradient.
- An offset's points and crossings are those of s·d = r, d the distance to the operand's
  surface and s the side its Hermite data give, changing along an edge at the operand's own
  crossing; its normals are along the line to the nearest point. An offset by zero keeps the
  operand's data. A shell's outer wall keeps the operand's crossings, and its inner one's
  are the inward offset's.
- Each crossing is in the group of the operand's face it is, or is measured from, a blend's
  in the nearer operand's. The result has the first operand's group names and then the
  second's others, a name both hold being one group.
- A surface that crosses an edge more than once has one crossing there, or none where the
  edge's ends are on one side; which is not promised.
- A crossing is found within an `f32`'s rounding, and where two crossings of an edge lie at
  one place, two faces are equally near, or a blend's term meets an operand's value, the
  normal and group are either's; where within the rounding, and which of the two, is not
  promised.
- Refused, besides what §8.4 and §8.6 refuse: a result whose Hermite data would break their
  format (docs/formats.md §4), as an SDF and data of two surfaces may give.
