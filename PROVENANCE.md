# Provenance

What each source file under `crates/*/src/` drew on, and for what (AGENTS.md S3). Only
papers, public documentation and permissively licensed code (S1, S2) may appear here.
Every file also draws on the public API documentation of the dependencies its crate's
`Cargo.toml` names, at the versions `Cargo.lock` pins; a row names what else it draws on.

## References

| Key | Reference |
| :--- | :--- |
| Museth 2013 | K. Museth, "VDB: High-Resolution Sparse Volumes with Dynamic Topology", ACM Transactions on Graphics, 2013 |
| Jacobson 2013 | A. Jacobson et al., "Robust Inside-Outside Segmentation using Generalized Winding Numbers", ACM Transactions on Graphics, 2013 |
| Barill 2018 | G. Barill et al., "Fast Winding Numbers for Soups and Clouds", ACM Transactions on Graphics, 2018 |

## OpenVDB, read for the `.vdb` format

What was read of OpenVDB, at a tag from `v12.0.0` on, and for what (AGENTS.md S1,
ADR-0044). Its code is neither copied nor translated; the format is written in
docs/formats.md.

| Tag | Commit | File | For |
| :--- | :--- | :--- | :--- |
| `v12.0.0` | `269300808a4651daa65836214fc20f78e1c0eb7f` | `LICENSE`, `README.md`, `RE-LICENSE_NOTE.txt` | The licence (ADR-0044) |
| `v12.0.0` | `269300808a4651daa65836214fc20f78e1c0eb7f` | The archive built, not read; the installed `openvdb/version.h`'s line stating file version 224, shown by the compiler | OpenVDB 12.0.0 as a reader and writer in `spikes/vdbread/`, and of vector grids in `spikes/vdbvec/` |
| `v13.0.0` | `7c03e1f084873cd1b3422c7ff7aec6ee681b3b38` | The archive built, not read; `LICENSE` the same bytes as at `v14.0.0` by SHA-256, and `RE-LICENSE_NOTE.txt` the same as at `v12.0.0`; `openvdb/openvdb/io/Archive.cc`, `Archive::setGridCompression` | OpenVDB 13.0.0 as a reader and writer in `spikes/vdbread/`, and of vector grids in `spikes/vdbvec/`; why zip is dropped on level sets and fog volumes |
| `v14.0.0` | `ecae2bda85744412b0cd47e1b8e1e4e76beb7b88` | `LICENSE`, `README.md`, `RE-LICENSE_NOTE.txt` | The licence (ADR-0044) |
| `v14.0.0` | `ecae2bda85744412b0cd47e1b8e1e4e76beb7b88` | Homebrew's installed library built against, not read; the installed `math/Mat4.h`'s line declaring `Mat4::postRotate`, of an `Axis` and an angle, shown by the compiler | OpenVDB 14.0.0 making level sets in `spikes/vdbclass/` (ADR-0047's amendment of 2026-11-06), and as a reader and writer of vector grids in `spikes/vdbvec/` |
| `v14.0.0` | `ecae2bda85744412b0cd47e1b8e1e4e76beb7b88` | Under `openvdb/openvdb/`: `COPYRIGHT`; `io/` `File.cc`, `Archive.h`, `Archive.cc`, `GridDescriptor.cc`, `Compression.h`, `Compression.cc`, `Codec.h`, `Codec.cc`, `io.h`; `codecs/` `ScalarCodec.h`, `TopologyCodec.h`, `impl/ScalarLeafCodec.h`; `Grid.cc`, `MetaMap.cc`, `Metadata.h`, `Metadata.cc`, `version.h.in`; `math/` `Maps.h`, `Maps.cc`, `Transform.cc` in part; `util/NodeMasks.h` in part; `tree/` `Tree.h`, `RootNode.h`, `InternalNode.h`, `LeafNode.h` in part | The layout a writer emits for float and double grids at file version 225 (`spikes/vdb/`, ADR-0045) |

## Code copied from other crates

None (AGENTS.md S2): no file under `crates/*/src/` carries another project's licence or
copyright notice (`grep -rniE 'copyright|spdx|licen[cs]e' crates/*/src` finds none,
2026-11-02).

## Files

| File | Draws on | For |
| :--- | :--- | :--- |
| `crates/brodo/src/accessor.rs` | ARCHITECTURE.md §4.4, ADR-0015 only | value accessors: reads and leaf-only writes from a cached path |
| `crates/brodo/src/accessor/tests.rs` | what `accessor.rs` draws on | `accessor.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/archive.rs` | ARCHITECTURE.md §4.7, ADR-0016, ADR-0051, ADR-0052, ADR-0062; the LZ4 project's `lz4_Block_format.md`, for the block format docs/formats.md §8.3 names | the archive profile's constants, encodings and how a frozen buffer is cut into chunks; its parts are the files of `archive/` |
| `crates/brodo/src/archive/tests.rs` | what `archive.rs` draws on | `archive.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/archive/check.rs` | ARCHITECTURE.md §4.7, ADR-0016, ADR-0051 | the checks of an archive's structure: its header, its directory and each entry's parts |
| `crates/brodo/src/archive/list.rs` | ARCHITECTURE.md §4.7, ADR-0016 | an archive's listing, from its directory and metadata |
| `crates/brodo/src/archive/read.rs` | ARCHITECTURE.md §4.7, ADR-0016; the LZ4 project's `lz4_Block_format.md`, for the block format docs/formats.md §8.3 names | an archive read whole into a cache file, from bytes or a path an entry at a time |
| `crates/brodo/src/archive/region.rs` | ARCHITECTURE.md §4.7, ADR-0016 | one grid's region of an archive, read from only the chunks it needs, and its view |
| `crates/brodo/src/archive/source.rs` | ARCHITECTURE.md §4.7, ADR-0016; the standard library's `FileExt` on Unix and Windows, for reading at an offset | an archive's bytes as a reader holds them, whole or read in parts |
| `crates/brodo/src/archive/write.rs` | ARCHITECTURE.md §4.7, ADR-0016, ADR-0052, ADR-0062; the LZ4 project's `lz4_Block_format.md`, for the block format docs/formats.md §8.3 names | an archive written, entry by entry, to bytes or a path |
| `crates/brodo/src/quantise.rs` | docs/formats.md §8.5, ADR-0016; IEEE 754-2019 §3.6, for binary16's format and §4.3.3, for rounding to nearest, ties to even | an archive's quantised leaf values: binary16, byte-shuffled, and 8 bits over a range |
| `crates/brodo/src/quantise/tests.rs` | what `quantise.rs` draws on | `quantise.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/cache.rs` | ARCHITECTURE.md §4.7, ADR-0016, ADR-0051, ADR-0057, ADR-0060, ADR-0062 only | the cache profile: its entries, a file read and each grid reached in it; its writing and reading are the files of `cache/` |
| `crates/brodo/src/cache/encode.rs` | ARCHITECTURE.md §4.7, ADR-0016, ADR-0051, ADR-0052 only | a cache file's metadata encoded, and its header and directory made |
| `crates/brodo/src/cache/parse.rs` | ARCHITECTURE.md §4.7, ADR-0016, ADR-0051, ADR-0052 only | a cache file's bytes checked whole and indexed, its metadata decoded |
| `crates/brodo/src/cache/read.rs` | ARCHITECTURE.md §4.7, ADR-0016, ADR-0051, ADR-0052 only | a cache file read from bytes or a path within a limit |
| `crates/brodo/src/cache/read/tests.rs` | what `cache/read.rs` draws on | `cache/read.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/cache/write.rs` | ARCHITECTURE.md §4.7, ADR-0016, ADR-0051, ADR-0052 only | a cache file written: header, entries with their buffers aligned, and directory, to bytes, a path replaced whole or any `Write` |
| `crates/brodo/src/cache/write/tests.rs` | what `cache/write.rs` draws on | `cache/write.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/error.rs` | ADR-0058 only | the crate's error types; those of reading its files are the file of `error/` |
| `crates/brodo/src/error/format.rs` | ADR-0058 only | the errors of reading a frozen grid's bytes, a grid's metadata and a cache file |
| `crates/brodo/src/error/levels.rs` | ARCHITECTURE.md §4.10, ADR-0068 only | why a set of levels was refused |
| `crates/brodo/src/frozen.rs` | ARCHITECTURE.md §4.6, ADR-0016, ADR-0052, ADR-0054, ADR-0060 only | the frozen layout, version 2, version 1 refused, and `freeze` |
| `crates/brodo/src/gather.rs` | ARCHITECTURE.md §4.4, ADR-0015 only | the gather of a leaf and one, two or three ghost layers |
| `crates/brodo/src/field.rs` | ARCHITECTURE.md §4.2, §4.8, ADR-0014, ADR-0056, ADR-0062 only | fields: values by leaf and tile number, the stamp check, the remap and merge rules; the values they hold are the file `field/value.rs` |
| `crates/brodo/src/field/tests.rs` | what `field.rs` draws on | `field.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/field/value.rs` | ARCHITECTURE.md §4.8, ADR-0029, ADR-0056, ADR-0062 only | the open `Value` trait and the sealed `Stored` one, the `ValueType` naming each stored type and the `AnyField` holding a field of one |
| `crates/brodo/src/grid.rs` | ARCHITECTURE.md §4.2, ADR-0014, ADR-0059 only | a grid: one topology and one field, edited in one step |
| `crates/brodo/src/grid/tests.rs` | what `grid.rs` draws on | `grid.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/kind.rs` | ARCHITECTURE.md §4.7, ADR-0056; docs/formats.md §2.1, §3.1, §8.1 and §9.1 for each file's first bytes | a file's kind told by its magic number, and each format's magic number |
| `crates/brodo/src/kind/tests.rs` | what `kind.rs` draws on | `kind.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/hermite.rs` | ARCHITECTURE.md §4.9, ADR-0032, ADR-0051; Ju, Losasso, Schaefer and Warren (2002), *Dual Contouring of Hermite Data*, for Hermite data as signs on a lattice and a crossing and normal on each edge whose ends differ | the Hermite data format: a sign grid and its crossings held sparsely, its cache entries; its check and its reading in place are the files of `hermite/` |
| `crates/brodo/src/hermite/check.rs` | ARCHITECTURE.md §4.9, ADR-0032, ADR-0051; Ju, Losasso, Schaefer and Warren (2002), for a crossing on each edge whose ends differ | a Hermite set checked against the format's rules, in memory or read in place: each leaf's points and edges, and the faces of tiles and the background |
| `crates/brodo/src/hermite/levels.rs` | ARCHITECTURE.md §4.9, §4.10, ADR-0068, `spikes/refine/`; docs/formats.md §12.1 | Hermite data on levels of grids: signs and crossings a level, and their cache entries |
| `crates/brodo/src/hermite/levels/check.rs` | ARCHITECTURE.md §4.9, ADR-0068, `spikes/refine/`; docs/formats.md §12.2; Ju, Losasso, Schaefer and Warren (2002), for a crossing on each edge whose ends differ | Hermite data on levels checked against their rules, in memory or read in place: a finer level over the blocks of its refined octants, signs read from the levels above where it has no leaf |
| `crates/brodo/src/hermite/levels/view.rs` | ARCHITECTURE.md §4.9, ADR-0068; docs/formats.md §12 | Hermite data on levels read in place from a cache file |
| `crates/brodo/src/hermite/view.rs` | ARCHITECTURE.md §4.9, ADR-0032, ADR-0051 only | a Hermite set read in place from a cache file: its entries found, its crossings read from their bytes, the whole checked when found |
| `crates/brodo/src/levels.rs` | ARCHITECTURE.md §4.10, ADR-0068, `spikes/refine/` only | levels of grids: topologies each of half the voxel size of the one above, the masks of refined octants, a leaf's children and parent, and whether a set is full and steps by one |
| `crates/brodo/src/levels/accessor.rs` | ARCHITECTURE.md §4.10, ADR-0068, `spikes/refine/`; docs/formats.md §12.1, for the rule | a field on levels read by voxel, from the nearest level above that holds it |
| `crates/brodo/src/levels/check.rs` | ARCHITECTURE.md §4.10, ADR-0068, `spikes/refine/`; docs/formats.md §11.2 | a set of levels checked against its rules, in memory or read in place |
| `crates/brodo/src/levels/edit.rs` | ARCHITECTURE.md §4.10, ADR-0068, `spikes/refine/`, ADR-0014 | a change of the refined region, every level committed at once with a remap for each |
| `crates/brodo/src/levels/faces.rs` | ARCHITECTURE.md §4.10, ADR-0068, `spikes/refine/` only | the faces between levels |
| `crates/brodo/src/levels/file.rs` | ARCHITECTURE.md §4.10, ADR-0068, `spikes/refine/`; docs/formats.md §11.1 | a set of levels' cache entries |
| `crates/brodo/src/levels/tests.rs` | what `levels.rs` draws on | `levels.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/levels/view.rs` | ARCHITECTURE.md §4.10, ADR-0068, `spikes/refine/`; docs/formats.md §11 | a set of levels read in place from a cache file |
| `crates/brodo/src/lib.rs` | none | crate root |
| `crates/brodo/src/limits.rs` | ADR-0035 only | the limits a reader takes, as a struct |
| `crates/brodo/src/manifest.rs` | ARCHITECTURE.md §4.3, ADR-0014, ADR-0062 only | the leaf manifest: 26 directions and each leaf's neighbours |
| `crates/brodo/src/manifest/tests.rs` | what `manifest.rs` draws on | `manifest.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/mapping.rs` | ARCHITECTURE.md §4.7, ADR-0008 only | mapping a file read-only: brodo's one unsafe operation |
| `crates/brodo/src/meta.rs` | ARCHITECTURE.md §4.7, ADR-0016 only | a grid's metadata and bounding box |
| `crates/brodo/src/parallel.rs` | ARCHITECTURE.md §4.4, ADR-0015 only | the leaf-parallel update and the fixed-order reduction |
| `crates/brodo/src/parallel/tests.rs` | what `parallel.rs` draws on | `parallel.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/topology.rs` | ARCHITECTURE.md §4.2, ADR-0014, ADR-0059, ADR-0062 only; Morton order as bit interleaving | topologies: stamps, Morton numbering, locating a voxel, union; its editing is the file of `topology/` |
| `crates/brodo/src/topology/tests.rs` | what `topology.rs` draws on | `topology.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/topology/edit.rs` | ARCHITECTURE.md §4.2, ADR-0014, ADR-0059 only | a topology's editor, its commit, and the `Remap` from the old topology's leaves and tiles to the new one's |
| `crates/brodo/src/topology/edit/tests.rs` | what `topology/edit.rs` draws on | `topology/edit.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/view.rs` | ARCHITECTURE.md §4.6, ADR-0016, ADR-0032, ADR-0042 only | `GridView`: reading a frozen grid in place and walking its leaves and tiles; its checking is the file of `view/` |
| `crates/brodo/src/view/tests.rs` | what `view.rs` draws on | `view.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/view/check.rs` | ARCHITECTURE.md §4.6, ADR-0016, ADR-0052 only | a frozen grid checked whole, or its nodes without its leaf values, against every writer rule |
| `crates/brodo/src/view/check/tests.rs` | what `view/check.rs` draws on | `view/check.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/slice.rs` | ARCHITECTURE.md §6.1, ADR-0018 only | a slice of a scalar field drawn and encoded as PNG |
| `crates/brodo/src/slice/tests.rs` | what `slice.rs` draws on | `slice.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/vdb.rs` | ARCHITECTURE.md §4.7, ADR-0045, ADR-0046, ADR-0047; docs/formats.md §9, from OpenVDB `v14.0.0`'s files listed above, read and not copied; `spikes/vdb/`, and OpenVDB's output in `spikes/vdbvec/` | grids of `f32`, `f64`, `[f32; 3]` and `[f64; 3]` written as OpenVDB's `.vdb` file at file version 225, and `vdb_read.rs`'s reader re-exported |
| `crates/brodo/src/vdb_read.rs` | ARCHITECTURE.md §4.7, ADR-0047 and its amendments of 2026-11-06 and 2026-11-10; docs/formats.md §9.7 and §9.8, from OpenVDB `v14.0.0`'s `io/Compression.h`, read and not copied, and OpenVDB's output in `spikes/vdbread/`, `spikes/vdbclass/` and `spikes/vdbvec/` | the float, double and vector grids of OpenVDB files at file version 224 or 225 read: header, descriptors, metadata, transform and grids; its bytes read in order, its metadata and transform, its nodes and compression are the files of `vdb_read/` |
| `crates/brodo/src/vdb_read/nodes.rs` | ARCHITECTURE.md §4.7, ADR-0047 and its amendments of 2026-11-06 and 2026-11-10; docs/formats.md §9.7, and OpenVDB's output in `spikes/vdbread/`, `spikes/vdbclass/` and `spikes/vdbvec/` | a grid's topology, nodes and values read, each counted against the limit |
| `crates/brodo/src/vdb_read/compression.rs` | ARCHITECTURE.md §4.7, ADR-0047; docs/formats.md §9.8, from OpenVDB `v14.0.0`'s `io/Compression.h`, read and not copied; c-blosc's public `README_CHUNK_FORMAT.rst`, for a Blosc chunk; the LZ4 project's `lz4_Block_format.md`, its blocks decoded by `lz4_flex` | a node's values as stored: uncompressed, with active-mask, or with Blosc's LZ4 |
| `crates/brodo/src/vdb_read/cursor.rs` | ARCHITECTURE.md §4.7, ADR-0047; docs/formats.md §9 | a file's bytes read in order, each value refused where the file ends before it |
| `crates/brodo/src/vdb_read/meta.rs` | ARCHITECTURE.md §4.7, ADR-0047; docs/formats.md §9.7, and OpenVDB's output in `spikes/vdbread/` | a grid's metadata and transform read |
| `crates/brodo/src/vtk.rs` | ARCHITECTURE.md §6.1, ADR-0018 only; VTK's published XML file-format documentation, its `NumberOfComponents` and `Vectors` included; VTK_VOXEL's number from VTK's public Python API | a field, scalar or of three components, written as one ASCII `.vtu` of voxel cells |
| `crates/brodo/src/vtk/tests.rs` | what `vtk.rs` draws on | `vtk.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/tree.rs` | ARCHITECTURE.md §4.1, ADR-0013, ADR-0059; Museth 2013, for a shallow, wide tree of fixed levels with tiles | the sparse tree: levels, nodes, arenas, probing, iteration, compaction; its parts are the files of `tree/` |
| `crates/brodo/src/tree/tests.rs` | what `tree.rs` draws on | `tree.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/tree/edit.rs` | ARCHITECTURE.md §4.1, ADR-0013, ADR-0059; Museth 2013, for a shallow, wide tree of fixed levels with tiles | the tree's edits: activation and deactivation, tiles added, removed and split, regions merged into tiles |
| `crates/brodo/src/tree/edit/tests.rs` | what `tree/edit.rs` draws on | `tree/edit.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/tree/mask.rs` | ARCHITECTURE.md §4.1, ADR-0013 only | the masks of a node's children, and a child's offset among them by the set bits before its word |
| `crates/brodo/src/tree/mask/tests.rs` | what `tree/mask.rs` draws on | `tree/mask.rs`'s unit tests (TESTING.md T1) |
| `crates/brodo/src/tree/node.rs` | ARCHITECTURE.md §4.1, ADR-0013; Museth 2013, for internal nodes of fixed size, each place a child, a tile or empty | the upper and lower internal nodes and their places |
| `crates/pentola/src/analysis.rs` | ARCHITECTURE.md §8, ADR-0013, ADR-0063 and `spikes/rootsparse/` for the root's empty regions as runs; union-find and breadth-first search as textbook material | connected-component labelling and flood fill on the sparse tree, the components numbered and their labels read a voxel, a leaf or a tile at a time; its parts are the files of `analysis/` |
| `crates/pentola/src/analysis/tests.rs` | what `analysis.rs` draws on | `analysis.rs`'s unit tests (TESTING.md T1) |
| `crates/pentola/src/analysis/euler.rs` | ARCHITECTURE.md §8, ADR-0024, ADR-0063; the Euler–Poincaré formula over a voxel complex as stated by Sánchez-Cruz et al. (2013, J. Appl. Res. Technol. 11(1), 65–78); a sum over 2×2×2 neighbourhoods as ImageJ Ops' documentation of `EulerCharacteristic26N` describes it | the Euler characteristic of the voxels meeting a condition, under 6- or 26-connectivity |
| `crates/pentola/src/analysis/leaves.rs` | ARCHITECTURE.md §8, ADR-0013, ADR-0063; union-find as textbook material | each leaf's components, found on a mask of its voxels, every leaf in parallel |
| `crates/pentola/src/analysis/root.rs` | ARCHITECTURE.md §8, ADR-0013, ADR-0063 and `spikes/rootsparse/` for the root's empty regions as runs | the root's empty regions, as runs between its keys, joined where they touch |
| `crates/pentola/src/analysis/units.rs` | ARCHITECTURE.md §8, ADR-0013, ADR-0063; union-find as textbook material | the disjoint sets of units labelling joins |
| `crates/pentola/src/analysis/walk.rs` | ARCHITECTURE.md §8, ADR-0013, ADR-0063 | the walk joining touching units, level by level on an explicit stack |
| `crates/pentola/src/combine.rs` | ARCHITECTURE.md §8.4, §8.8, ADR-0064 and its second amendment of 2026-12-25, `spikes/hermiteops/`; the gradient of a composed value by the chain rule, as textbook material | a Boolean's Hermite data from its operands' |
| `crates/pentola/src/combine/tests.rs` | what `combine.rs` draws on | `combine.rs`'s unit tests (TESTING.md T1) |
| `crates/pentola/src/contour.rs` | ARCHITECTURE.md §8.3, ADR-0064; the owner's own code, brought in on 2026-12-08; surface nets, a vertex per cell where the sign changes at the mean of its edges' crossings and a quad per edge where it changes, as textbook material | an SDF's zero set as a triangle mesh |
| `crates/pentola/src/coords.rs` | ARCHITECTURE.md §8 only; moved out of `offset.rs`, `analysis/euler.rs` and `morphology.rs` | voxel coordinates worked out in `i64` as brodo's, and a leaf's edge |
| `crates/pentola/src/crossings.rs` | ARCHITECTURE.md §4.9, §8.8, ADR-0064 and its second amendment of 2026-12-25, `spikes/hermiteops/`; Ju et al., "Dual Contouring of Hermite Data", 2002, for the data made; Newton's method held to a bracket halved, as textbook material | an operation's Hermite data made leaf by leaf, and the surface and the crossings they are found from |
| `crates/pentola/src/crossings/tests.rs` | what `crossings.rs` draws on | `crossings.rs`'s unit tests (TESTING.md T1) |
| `crates/pentola/src/csg.rs` | ARCHITECTURE.md §8.4, ADR-0064 and its amendments of 2026-12-09; the owner's own code, brought in on 2026-12-08; the rolling-ball blend as the circle tangent to two planes and the bevel as the plane at given distances along each face, as textbook material | Booleans of SDFs, hard, blended and chamfered |
| `crates/pentola/src/csg/tests.rs` | what `csg.rs` draws on | `csg.rs`'s unit tests (TESTING.md T1) |
| `crates/pentola/src/dual.rs` | ARCHITECTURE.md §8.5, §4.9, ADR-0064 and its amendment of 2026-12-09; the owner's own code, brought in on 2026-12-08; Ju, Losasso, Schaefer and Warren, "Dual Contouring of Hermite Data", SIGGRAPH 2002, for the quadratic error function solved about the mass point with small singular values dropped; the Jacobi eigenvalue method, as textbook material | Hermite data's surface as a mesh by Dual Contouring |
| `crates/pentola/src/dual/levels.rs` | ARCHITECTURE.md §8.5, §4.9, §4.10, ADR-0068, `spikes/refine/`; Ju, Losasso, Schaefer and Warren, "Dual Contouring of Hermite Data", SIGGRAPH 2002, §3.2, for the polygons of an octree's minimal edges | the surface of Hermite data on levels as one mesh |
| `crates/pentola/src/edit.rs` | ADR-0064; the owner's own code, brought in on 2026-12-08 | a topology's edits decided before they are made, and its tiles' values set |
| `crates/pentola/src/error.rs` | ADR-0058, ADR-0063, ADR-0064 only | the crate's error types |
| `crates/pentola/src/lib.rs` | none | crate root |
| `crates/pentola/src/mass.rs` | ARCHITECTURE.md §8.7, ADR-0064; the owner's own code, brought in on 2026-12-08; a body's volume, first and second moments and its inertia tensor by the parallel-axis theorem, a closed mesh's by the divergence theorem over signed tetrahedra, and a voxel's share inside a plane, as textbook material | an SDF's volume, centroid, inertia and surface area |
| `crates/pentola/src/mass/tests.rs` | what `mass.rs` draws on | `mass.rs`'s unit tests (TESTING.md T1) |
| `crates/pentola/src/morphology.rs` | ARCHITECTURE.md §8, ADR-0025, ADR-0063 only; dilation and erosion by a structuring element as textbook material | dilation and erosion of a topology on whole leaves |
| `crates/pentola/src/morphology/values.rs` | ARCHITECTURE.md §8, ADR-0025 only; a separable max filter as textbook material; IEEE 754's total order, through Rust's `total_cmp` | dilation and erosion of values by a max or min filter, the cube along each axis in turn |
| `crates/pentola/src/morphology/tests.rs` | what `morphology.rs` draws on | `morphology.rs`'s unit tests (TESTING.md T1) |
| `crates/pentola/src/voids.rs` | ARCHITECTURE.md §8.7, ADR-0064; the owner's own code, brought in on 2026-12-08 | an SDF's closed voids, by labelling the voxels outside the solid |
| `crates/pentola/src/nearest.rs` | ARCHITECTURE.md §8.6, ADR-0064 and its amendment of 2026-12-25; colino's `bvh.rs`, which it wraps | a mesh's point nearest a given one, given to a user |
| `crates/pentola/src/offset.rs` | ARCHITECTURE.md §8.6, ADR-0064 and its amendments of 2026-12-09; the owner's own code, brought in on 2026-12-08; an offset as the signed Euclidean distance to a surface less the distance, and an opening and a closing as two offsets, and a shell as the larger of the distance and the inward offset's, as textbook material | offsets, openings, closings and shells of SDFs |
| `crates/pentola/src/offset/regions.rs` | ARCHITECTURE.md §8.6, ADR-0064; the owner's own code, brought in on 2026-12-08; moved out of `offset.rs` | the regions an offset or a shell makes leaves, and the leaves its band narrows |
| `crates/pentola/src/offset/tests.rs` | what `offset.rs` draws on | `offset.rs`'s unit tests (TESTING.md T1) |
| `crates/pentola/src/rebuild.rs` | ARCHITECTURE.md §8.6, §8.8, ADR-0064's amendment on offsets of 2026-12-09 and second of 2026-12-25, `spikes/hermiteops/`; an offset's level set as textbook material | an offset's and a shell's Hermite data |
| `crates/pentola/src/rebuild/tests.rs` | what `rebuild.rs` draws on | `rebuild.rs`'s unit tests (TESTING.md T1) |
| `crates/pentola/src/repair.rs` | ARCHITECTURE.md §8.5, ADR-0064 and its amendment of 2026-12-09; the owner's own code, brought in on 2026-12-08; Möller and Trumbore, "Fast, Minimum Storage Ray/Triangle Intersection", 1997, for a segment crossing a triangle, and orientation predicates in the plane, as textbook material | a Dual Contouring mesh's quads split and its self-intersections repaired |
| `crates/pentola/src/repair/tests.rs` | what `repair.rs` draws on | `repair.rs`'s unit tests (TESTING.md T1) |
| `crates/pentola/src/report.rs` | ARCHITECTURE.md §8.2, ADR-0028; Betti numbers, the Euler–Poincaré relation and Alexander duality in the 3-sphere, as textbook material | the topology report's first two layers: the solid's and the complement's Betti numbers, the input's reference and named points' components |
| `crates/pentola/src/sdf.rs` | ARCHITECTURE.md §8.3, docs/formats.md §5, ADR-0064 and its amendment of 2026-12-09 | a grid and its metadata checked against brodo's SDF convention |
| `crates/pentola/src/sdf/tests.rs` | what `sdf.rs` draws on | `sdf.rs`'s unit tests (TESTING.md T1) |
| `crates/pentola/src/solid.rs` | ARCHITECTURE.md §8.8, ADR-0064 and its second amendment of 2026-12-25 | an SDF and its Hermite data taken through Booleans, offsets, openings, closings and shells |
| `crates/pentola/src/surface.rs` | ARCHITECTURE.md §8.2, ADR-0028; the Euler characteristic V − E + F of a closed 2-manifold and union-find, as textbook material | a mesh's surface counted, and whether it is a closed 2-manifold |
| `crates/pentola/src/surface/tests.rs` | what `surface.rs` draws on | `surface.rs`'s unit tests (TESTING.md T1) |
| `crates/pentola/src/thin.rs` | ARCHITECTURE.md §8.2, ADR-0028; Cabiddu and Attene (2017), *Epsilon-shapes*, Computers & Graphics 66, §2.2, for the shape diameter function of Shapira et al. as a ray from a surface point along its inverted normal; union-find, as textbook material; brodo's Euler characteristic and labelling for the check | the topology report's third layer: walls thinner, and gaps narrower, than two voxels, each checked by its box's invariants at h and at h/2 |
| `crates/pentola/src/thin/tests.rs` | what `thin.rs` draws on | `thin.rs`'s unit tests (TESTING.md T1) |
| `crates/colino/src/any.rs` | ARCHITECTURE.md §5.1, ADR-0055 and its amendment of 2026-11-17; PKWARE's public ZIP `APPNOTE.TXT`, for the local file header's signature; `stl.rs`'s rule telling a binary STL by its length | a mesh file's format told from its bytes, and read by its own reader |
| `crates/colino/src/any/tests.rs` | what `any.rs` draws on | `any.rs`'s unit tests (TESTING.md T1) |
| `crates/colino/src/bvh.rs` | ARCHITECTURE.md §5.1, ADR-0027; the slab test, as textbook material | a tree of axis-aligned boxes over a mesh's triangles, the nearest triangle to a point and to a segment, and a segment's first crossing, by the slab test; its building is the file of `bvh/` |
| `crates/colino/src/bvh/tests.rs` | what `bvh.rs` draws on | `bvh.rs`'s unit tests (TESTING.md T1) |
| `crates/colino/src/bvh/aabb.rs` | ARCHITECTURE.md §5.1, ADR-0027; the slab test, as textbook material; moved out of `bvh.rs` | axis-aligned boxes, a point's distance to one and where a segment enters one, by the slab test |
| `crates/colino/src/bvh/build.rs` | ARCHITECTURE.md §5.1, ADR-0027; a bounding volume hierarchy split by the surface area heuristic, binned, or at the median, as textbook material | the tree built over a mesh's triangles, each node split by the surface area heuristic, binned, or at the median |
| `crates/colino/src/bvh/build/tests.rs` | what `bvh/build.rs` draws on | `bvh/build.rs`'s unit tests (TESTING.md T1) |
| `crates/colino/src/convert.rs` | ARCHITECTURE.md §5.1, ADR-0027 only | a mesh converted into a narrow-band signed distance field, with inside tiles, and a conversion rebuilt from a grid read back; the cells near a triangle, a region's alone if one is given |
| `crates/colino/src/convert/band.rs` | ARCHITECTURE.md §5.1, ADR-0027 only; moved out of `convert.rs` | the leaves of a conversion's band and their signed distances |
| `crates/colino/src/convert/cells.rs` | ARCHITECTURE.md §5.1, ADR-0068, `spikes/refine/` only | the cells of a region converted alone, those past its upper sides among them |
| `crates/colino/src/convert/tests.rs` | what `convert.rs` draws on | `convert.rs`'s unit tests (TESTING.md T1) |
| `crates/colino/src/convert/tiles.rs` | ARCHITECTURE.md §5.1, ADR-0027 only; moved out of `convert.rs` | the inside regions of a conversion that hold no leaf, as tiles |
| `crates/colino/src/inside.rs` | ARCHITECTURE.md §5.1, ADR-0027 only; moved out of `convert.rs` (ADR-0064) | whether points and voxels are inside a mesh by a sign, and a conversion's lattice |
| `crates/colino/src/distance.rs` | ARCHITECTURE.md §5.1, ADR-0027; the nearest point of a triangle by its Voronoi regions, as textbook material | the nearest point of a segment and of a triangle |
| `crates/colino/src/distance/tests.rs` | what `distance.rs` draws on | `distance.rs`'s unit tests (TESTING.md T1) |
| `crates/colino/src/intersect.rs` | ARCHITECTURE.md §5.1, ADR-0030; Woop, Benthin and Wald (2013), *Watertight Ray/Triangle Intersection*, JCGT 2(1), for the sheared 2D edge test and its tie rule; the nearest points of two segments by their stationary point and clamped sides, as textbook material | where a segment crosses a triangle, watertight, and the point of a segment nearest a triangle |
| `crates/colino/src/intersect/tests.rs` | what `intersect.rs` draws on | `intersect.rs`'s unit tests (TESTING.md T1) |
| `crates/colino/src/lib.rs` | none | crate root |
| `crates/colino/src/error.rs` | none | the crate's error types |
| `crates/colino/src/hermite.rs` | ARCHITECTURE.md §5.1, ADR-0027, ADR-0030, ADR-0032 only | Hermite data from a mesh: signs by the conversion's sign, the winding number or the parity count, crossings by the watertight test, in brodo's format, for the whole or for a region alone |
| `crates/colino/src/mesh.rs` | ARCHITECTURE.md §5.1, ADR-0026 only | the mesh type, reading limits, and welding by exact position |
| `crates/colino/src/mesh/tests.rs` | what `mesh.rs` draws on | `mesh.rs`'s unit tests (TESTING.md T1) |
| `crates/colino/src/obj.rs` | ARCHITECTURE.md §5.1, ADR-0026; the Wavefront OBJ specification as published at paulbourke.net/dataformats/obj/ | reading Wavefront OBJ |
| `crates/colino/src/parity.rs` | ARCHITECTURE.md §5.1, ADR-0027; Nooruddin and Turk (2003), *Simplification and Repair of Polygonal Models Using Volumetric Techniques*, IEEE TVCG 9(2), §3.1, for the parity count's vote along several directions, a line with an odd count not voting; Woop, Benthin and Wald (2013), JCGT 2(1), for the 2D edge functions after moving the triangle to the line; the sign of an edge function exactly 0 taken with the line moved by (ε, ε²), derived in `spikes/sign/` | the sign that does not depend on orientation: a parity count along the three axes |
| `crates/colino/src/parity/tests.rs` | what `parity.rs` draws on | `parity.rs`'s unit tests (TESTING.md T1) |
| `crates/colino/src/region.rs` | ARCHITECTURE.md §5.1, ADR-0068, `spikes/refine/` only | a mesh with its tree built once, converted whole or in a region alone, with its Hermite data |
| `crates/colino/src/stl.rs` | ARCHITECTURE.md §5.1, docs/formats.md §10, ADR-0026, ADR-0064; the Library of Congress's format descriptions fdd000505 (STL binary) and fdd000506 (STL ASCII); its writer from the owner's own code, brought in on 2026-12-08, and the right-hand rule's normal, as textbook material | reading binary and ASCII STL, and writing binary STL |
| `crates/colino/src/threemf.rs` | ARCHITECTURE.md §5.1, ADR-0026; the 3MF Core Specification 1.4.0 (3MF Consortium, 2025), its matrix figure included | reading 3MF packages: the ZIP package, its start part and the XML walk; the model read is the file of `threemf/` |
| `crates/colino/src/threemf/model.rs` | ARCHITECTURE.md §5.1, ADR-0026, ADR-0030; the 3MF Core Specification 1.4.0 (3MF Consortium, 2025), its matrix figure included | the 3D model read from the core namespace: where each element stands, objects, meshes, components and the build's items placed into one mesh |
| `crates/colino/src/winding.rs` | ARCHITECTURE.md §5.1, ADR-0027; Jacobson 2013, equations 5 and 6 (van Oosterom and Strackee's solid angle); Barill 2018, Algorithm 1, equations 18 to 29 and appendices A and B | the generalised winding number, exact and by the far-field approximation |
| `crates/colino/src/winding/tests.rs` | what `winding.rs` draws on | `winding.rs`'s unit tests (TESTING.md T1) |
| `crates/mestolo/src/lib.rs` | none | crate root: the usage, and each command run |
| `crates/mestolo/src/tests.rs` | what `lib.rs` draws on | `lib.rs`'s unit tests (TESTING.md T1) |
| `crates/mestolo/src/main.rs` | none | the program: its arguments run, its error and exit status |
| `crates/mestolo/src/watched.rs` | none | the program's standard output, its reader's closing it noted |
| `crates/mestolo/src/watched/tests.rs` | what `watched.rs` draws on | `watched.rs`'s unit tests (TESTING.md T1) |
| `crates/mestolo/src/args.rs` | ARCHITECTURE.md §6.3, ADR-0050 only | the command line parsed with `std` |
| `crates/mestolo/src/args/tests.rs` | what `args.rs` draws on | `args.rs`'s unit tests (TESTING.md T1) |
| `crates/mestolo/src/args/request.rs` | ARCHITECTURE.md §6.3, ADR-0050 only | the commands and what each is given, cut from `args.rs` |
| `crates/mestolo/src/args/options.rs` | ARCHITECTURE.md §6.3, ADR-0050 only | the list of options and a command's arguments read by it, cut from `args.rs` |
| `crates/mestolo/src/args/check.rs` | ARCHITECTURE.md §6.3, ADR-0050 only | the options that do not go together refused, cut from `args.rs` |
| `crates/mestolo/src/args/values.rs` | ARCHITECTURE.md §6.3, ADR-0050 only | the options' values parsed, cut from `args.rs` (CODING.md Rule 23) |
| `crates/mestolo/src/error.rs` | none | the crate's error type |
| `crates/mestolo/src/load.rs` | ARCHITECTURE.md §6.3, ADR-0050, ADR-0056 only | a file's kind told and its grids read and thawed through brodo, within the limit |
| `crates/mestolo/src/info.rs` | ARCHITECTURE.md §6.3, ADR-0050 only | what a file holds, as text |
| `crates/mestolo/src/draw.rs` | ARCHITECTURE.md §6.1, §6.3, ADR-0050; docs/formats.md §9 for OpenVDB's `class` of `level set` | a plane of a scalar grid drawn as PNG |
| `crates/mestolo/src/draw/tests.rs` | what `draw.rs` draws on | `draw.rs`'s unit tests (TESTING.md T1) |
| `crates/mestolo/src/convert.rs` | ARCHITECTURE.md §6.3, ADR-0050, ADR-0060 only | grids written as `.vdb`, one as `.vtu`, or a file's entries as a cache file or an archive, copied as they were |
| `crates/mestolo/src/output.rs` | ARCHITECTURE.md §6.3, ADR-0050 only | an output refused if a file is there or its path names none |
