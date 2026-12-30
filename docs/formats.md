# brodo's file formats

The bytes of brodo's files, for a reader or writer in any language (ADR-0037). Where this
document and the code differ, this document is right and the code is corrected; a
difference found is a defect of the format's version. The design behind the formats is in
ARCHITECTURE.md §4.6, §4.7, §4.9 and §5.1; binary STL, which colino writes, is §10.

`scripts/audit/formats.py` is a reader written from this document alone. The gate runs it on
the golden files of §7 and on damaged copies of them, through
`crates/brodo/tests/format_document.rs`, and on `vdb_v225.bin` and `vdb_vec_v225.bin` (§9) through
`crates/brodo/tests/vdb_format.rs`, and fails where it reads a value other than the crates
read, or accepts what they refuse, or refuses what they accept. What §9.7 and §9.8 state
of OpenVDB's files is held by `crates/brodo/tests/vdb_read.rs`, against OpenVDB's own
reading of its test vectors (§9.8), not by that reader.

## 1. Conventions

- Every number is little-endian. `u32` and `i32` are 4 bytes, `f32` 4, `f64` 8, IEEE 754.
- A **block** is 32 bytes. Offsets are in blocks from the start of the buffer or file, and
  every structure begins on a block boundary.
- A coordinate is three `i32`, x, y, z. A voxel v covers [v, v + 1) in index space.
- **Padding** and unused words are written as zero bytes.
- A string is a `u32` byte length, its UTF-8 bytes, and zero bytes up to a multiple of 4.

### 1.1 Value types

| Code | Type | Size, bytes |
| :--- | :--- | :--- |
| 1 | `f32` | 4 |
| 2 | `f64` | 8 |
| 3 | `u8` | 1 |
| 4 | `u32` | 4 |
| 5 | three `f32`, x, y, z | 12 |
| 6 | three `f64`, x, y, z | 24 |

Any other code is refused.

### 1.2 The tree

A grid is a tree of fixed shape over the voxels:

| Level | Region edge, voxels | Children | Child edge |
| :--- | :--- | :--- | :--- |
| root table | 4096 | one upper node or one root tile per region | |
| upper node | 4096 | 32³ places: a lower node or an upper tile | 128 |
| lower node | 128 | 16³ places: a leaf or a lower tile | 8 |
| leaf | 8 | 8³ values | 1 |

A region's **origin** is its smallest voxel; at a level of edge 2^k it is v with its k low
bits cleared in two's complement, each axis. A tile holds one value for its whole region.
A voxel in no leaf or tile holds the **background**.

The **place** of a child in a node with 2^b places a side, from the child's local
coordinates (x, y, z), each `(c >> child_edge_log2) & (2^b − 1)` of the child's origin c
taken as an unsigned 32-bit number: bit i of x, y and z goes to bit 3i, 3i + 1 and 3i + 2
of the place (Morton order, x lowest). b is 5 in an upper node, 4 in a lower node.

A leaf's 512 values are ordered x fastest: the value of voxel origin + (x, y, z) is at
index x + 8y + 64z.

The **Morton key** of an origin interleaves the bits of its three coordinates, each first
XORed with 0x80000000 so that order follows the signed value: bit i of x, y and z goes to
bit 3i, 3i + 1 and 3i + 2.

## 2. The frozen layout, version 2

One buffer holding one grid, read in place (ARCHITECTURE.md §4.6). A bare frozen buffer is
also a file of its own, as the golden files `frozen_v2_*.bin` are.

| Section | At | Entry size, bytes | Order |
| :--- | :--- | :--- | :--- |
| header | block 0 | 96 | |
| root table | its offset | 32 | strictly ascending by key, compared as (x, y, z), x first |
| upper nodes | its offset | 8224 | ascending Morton key of origin |
| lower nodes | its offset | 1056 | ascending Morton key of origin |
| leaf values | its offset | 512 × value size | the leaves' Morton order |
| tile values | its offset | value size | root tiles, then each upper node's, then each lower node's |

The writer places each section at the block after the previous one ends, the first at
block 3, and the buffer ends at the last section's block boundary.

### 2.1 Header, 96 bytes

| Byte | Field | Value |
| :--- | :--- | :--- |
| 0 | magic | the bytes `BRDG` |
| 4 | version | `u32` 2 |
| 8 | value type | `u32` code, §1.1 |
| 12 | value size | `u32` bytes, §1.1 |
| 16 | counts | 5 × `u32`: root entries, upper nodes, lower nodes, leaves, tiles |
| 36 | offsets | 5 × `u32`: the same sections' offsets, in blocks |
| 56 | blocks | `u32`: the buffer's length, in blocks |
| 60 | background | 24 bytes: the background value, zero beyond its size |
| 84 | padding | 12 bytes |

### 2.2 Root entry, 32 bytes

| Byte | Field | Value |
| :--- | :--- | :--- |
| 0 | key | 3 × `i32`: the region's origin, each a multiple of 4096 |
| 12 | kind | `u32`: 0 a root tile, 1 an upper node |
| 16 | index | `u32`: the tile's place among tile values, or the upper node's number |
| 20 | padding | 12 bytes |

Root tiles take tile places 0, 1, … in table order.

### 2.3 Upper node, 8224 bytes, and lower node, 1056 bytes

| Byte, upper | Byte, lower | Field |
| :--- | :--- | :--- |
| 0 | 0 | children: a mask of 32³ (upper) or 16³ (lower) bits, as `u32` words, place p at bit p mod 32 of word p div 32 |
| 4096 | 512 | tiles: a mask of the same size |
| 8192 | 1024 | first child: `u32` |
| 8196 | 1028 | first tile: `u32` |
| 8200 | 1032 | padding, 24 bytes |

The child at place p is number first child + the children bits set below p: a lower node
in an upper node, a leaf in a lower node. The tile at place p is at tile place first tile
+ the tiles bits set below p. A node's children are consecutive in place order; so are
its tiles. A node with none of either holds 0.

Tile places after the root tiles go to the upper nodes in node order, each node's tiles in
place order, then to the lower nodes likewise.

### 2.4 Finding a voxel

The root entry with the key of the voxel's 4096-region; none, the background. A root tile
gives its value. In the upper node, the voxel's place of edge 128: a tiles bit gives the
tile; no children bit, the background; else the lower node. There, the place of edge 8: a
children bit gives the leaf, a tiles bit the tile, neither the background.

### 2.5 What a reader checks

A reader refuses a buffer, before reading any value, unless:

1. its length is a multiple of 32 and at least 96, and, read in place, it begins at a
   32-byte boundary in memory; a reader that copies it aligns the copy;
2. the magic, version 2, and the value type and size are those the reader asks for;
3. blocks × 32 is the buffer's length;
4. each section, in the order of the table, starts at or after the end of the one before,
   the header ending at byte 96, and ends within the buffer, counts × entry size bytes;
5. root keys are strictly ascending and multiples of 4096, each kind 0 or 1, and each
   index less than the tile count (kind 0) or the upper node count (kind 1);
6. in every upper node, first child + its children bits ≤ the lower node count, first
   tile + its tiles bits ≤ the tile count, and no place has both bits; in every lower node
   the same, against the leaf count and the tile count;
7. the header's padding, the background's bytes beyond its size, each root entry's and
   node's padding, and the bytes after the tile values to the buffer's end are zero;
8. each section starts at the block right after the one before ends, the first at block
   3, and the buffer ends at the last section's block boundary;
9. root tiles take tile places 0, 1, … in table order, and each upper node is named by
   exactly one root entry;
10. upper nodes are in ascending Morton key of their origins, the keys of the root entries
    naming them;
11. every node holds a child or a tile; in node order, each node with children has first
    child equal to the children of the nodes before it, and each with tiles has first tile
    equal to the tile places taken before it, root tiles first; a node with no children
    holds 0 as first child, one with no tiles 0 as first tile; the upper nodes' children
    add up to the lower node count, the lower nodes' to the leaf count, and the root
    tiles and nodes' tiles to the tile count (ADR-0052).

Rules 9 and 11 together give every node, leaf and tile value exactly one place that
reaches it, so that a walk of the tree from the root table reaches each once and every
leaf. A lower node's origin is its upper node's and its place, and a leaf's its lower
node's and its place, so rules 10 and 11 put both in Morton order. Version 1, the same
bytes with version 1 and rules 7 to 11 left to the writer, is not read (ADR-0054).

## 3. The cache profile, format version 3

Grids with their metadata in one file (ARCHITECTURE.md §4.7), and **entries of bytes**
beside them: a name, free pairs, and bytes the profile does not read, for a format built
on it such as Hermite data (§4, ADR-0051). Media type `application/vnd.brodo.cache;
version=3`, stated and not registered (ADR-0041). Every part's place follows from those
before it, with no gap, so that the same entries give the same bytes whoever writes them.
The directory and the count of entries come last, so that a writer writes each part once,
in order, knowing nothing of the entries to come (ADR-0067); a reader reads the last
block first. A file of no entry is its header and its last block.

| Part | At | Size |
| :--- | :--- | :--- |
| header | block 0 | 1 block |
| per entry, in directory order: metadata | block 1 for the first, then the block after the previous part | its length, zero-padded to a block |
| then its payload | the block after its metadata | its blocks |
| directory | the block after the last entry's payload, or block 1 | 1 block per entry |
| last block | the block after the directory, the file's last | 1 block |

A grid's payload is its frozen buffer, §2, its metadata §3.3's. An entry of bytes has as
metadata its name, a string; its byte length, `u64`, its payload's blocks × 32 less fewer
than 32; and its free pairs, as §3.3 ends. Its payload is its bytes, zero-padded to a
block.

An entry's name need not be unique among the file's: the profile tells its entries apart
by their place in the directory, and a format built on it by its free pairs, as Hermite
data does (§4.1, ADR-0060).

### 3.1 Header and last block, one block each

| Byte | Field | Value |
| :--- | :--- | :--- |
| 0 | magic | the bytes `BRDC` |
| 4 | version | `u32` 3 |
| 8 | unused | 24 bytes, zero |

The last block:

| Byte | Field |
| :--- | :--- |
| 0 | entry count, `u32` |
| 4 | unused, 28 bytes, zero |

### 3.2 Directory entry, one block

| Byte | Field |
| :--- | :--- |
| 0 | metadata offset, `u32` blocks |
| 4 | metadata length, `u32` bytes |
| 8 | payload offset, `u32` blocks |
| 12 | payload length, `u32` blocks |
| 16 | value type, `u32` code, §1.1, for a grid; 0 for bytes |
| 20 | kind, `u32`: 0 a grid, 1 bytes |
| 24 | unused, 8 bytes, zero |

### 3.3 Metadata

In order: the name, a string; the unit, a string; the voxel size, 3 × `f64`; the transform
from voxel to world coordinates, 12 × `f64`, three rows of four, a point p mapping to row ·
(p, 1); the bounds kind, `u32`, 0 empty or 1 a box; 6 × `i32`, the box's smallest and
largest voxel, inclusive, x, y, z each, or zero for an empty one; the count of free pairs,
`u32`; each pair a key string and a value string, keys strictly ascending by their bytes.
The writer works the bounds out from the grid's leaves and tiles.

Keys beginning `brodo.` are brodo's formats' (ADR-0053): Hermite data's, beginning
`brodo.hermite.` (§4.1), the SDF convention's, `brodo.sdf.version` (§5), those of levels of
grids, beginning `brodo.levels.` (§11.1), and those of formats brodo builds on the cache profile later. A writer puts none but for such a format,
the SDF convention's on a grid it states, and a reader leaves those it does not know
unread. Every other key is free.

### 3.4 What a reader checks

A reader refuses a file, before answering anything, unless:

1. its length is a multiple of 32;
2. the magic and version 3, the header's and the last block's unused bytes zero, and its
   length at least (count + 2) × 32, so that the directory, the count's blocks before
   the last block, follows the header;
3. for each entry: the directory's unused words zero and its kind 0 or 1; its metadata
   starting at the block right after the previous part, 32 for the first, and its payload
   at the block right after the metadata, both ending at or before the directory; the
   bytes between them zero;
4. a grid's metadata: strings valid UTF-8 with zero padding; the bounds kind 0 or 1, an
   empty box's corners zero and a box's least corner at or below its greatest along each
   axis; keys strictly ascending; no byte left over; the unit not empty; the voxel size
   finite and positive; the transform finite;
5. a grid's frozen buffer passes §2.5 with the directory's value type;
6. the last entry's payload ends where the directory starts, or, with no entry, the
   header does;
7. an entry of bytes' value type is 0, its byte length within its last block, its padding
   zero, and its metadata as above, keys strictly ascending, with no byte left over;
8. each grid's bounds are those its leaves and tiles cover, by §2.4's tree, an empty one
   with none.

### 3.5 Version 2

Version 2 is still read, and written on request by a writer given every entry at once
(ADR-0067, TESTING.md V6). It holds the same parts but for where the count and the
directory are: the header holds the count of entries at byte 8, `u32`, its unused bytes
20 from byte 12; the directory follows it at block 1; the first entry's metadata follows
the directory, at (count + 1) × 32; and the last entry's payload ends where the file ends,
or, with no entry, the header does. It has no last block. A reader checks it as §3.4
does, with those places, rule 2 without the last block, and rule 6 ending the payload at
the file's end. Version 1, which held grids alone, its directory's kind word unused and
its bounds not checked, is not read (ADR-0054).

## 4. Hermite data, version 3

A sign at each lattice point and, on each edge whose ends differ, where a surface crosses
it, its normal there and its group (ARCHITECTURE.md §4.9, ADR-0032), held only on the
edges that hold one (ADR-0051), in a cache file (§3). Media type
`application/vnd.brodo.hermite; version=3` for a cache file holding a set, stated and not
registered (ADR-0041); a reader checks it as a cache file first, of version 3 or 2, the
set's bytes the same in either. Versions 1 and 2, whose
keys began `hermite.`, are not read (ADR-0053).

### 4.1 The set

Point v lies at the corner of voxel v, the image of v under the transform; it owns the
edges from v to v + x̂, v + ŷ and v + ẑ. A set is a sign grid and one entry of bytes:

- the **sign grid**, of `u8`, 1 inside and 0 outside, its free pairs holding
  `brodo.hermite.version` = `3`, `brodo.hermite.set` = the set's name,
  `brodo.hermite.field` = `sign`, and the group table: `brodo.hermite.group.<id>` = the
  group's name, for ids 1, 2, … with no gap, the id in decimal with no leading zero; group
  0, named `""`, has no key;
- the **entry of crossings**, its free pairs holding `brodo.hermite.version` and
  `brodo.hermite.set` as the sign grid's and `brodo.hermite.field` = `crossings`, and no
  other key beginning `brodo.hermite.`.

Keys beginning `brodo.hermite.` are the format's: a writer puts no other, and a reader
reads the group table from the sign grid alone and leaves every other key unread. A set's
entries hold no `brodo.sdf.version` (§5); other grids and other keys are free.

The set's leaves are its sign grid's, in its order (§2: the leaves' Morton order). The
entry's bytes are:

| Part | Size, bytes | Holds |
| :--- | :--- | :--- |
| masks | 192 a leaf | per leaf in order, per axis x, y, z: 8 `u64` words, place p at bit p mod 64 of word p div 64, set where point p's edge along the axis holds a crossing; p is the point's index in the leaf, x + 8y + 64z |
| crossings | 20 each | in leaf order, then axis, then place: fraction `f32`, the place of the crossing from the edge's lower end; normal 3 × `f32`, the surface's unit normal there; group `u32`, its group id |

The bytes end with the last crossing. The crossing of an edge is found by counting the
bits set before its own in the masks before it; a reader may keep where each leaf's start.
Tiles and the background hold no crossing, which the bytes have no place for.

### 4.2 What a reader checks

A reader finds the entries whose `brodo.hermite.set` is the name asked for, and refuses
the set unless:

1. there is one sign grid, of type `u8`, and one entry of crossings, each with the fields
   of §4.1 and `brodo.hermite.version` 3, and no entry of either kind beside them; an
   entry with no `brodo.hermite.set` but a `hermite.set` of the name, a set of version 1
   or 2, is refused by the version its `hermite.version` states;
2. the group table's keys are as §4.1 says, the names not empty and none twice;
3. the entry's byte length is 192 × the sign grid's leaves + 20 × the masks' bits set;
4. the signs' background is 0;
5. every tile's sign is 0 or 1;
6. every leaf point's sign is 0 or 1;
7. for every tile, every point just outside each face, in no leaf, has the tile's sign;
   tiles and the background cover whole 8³ blocks, so one point of each 8 × 8 patch of a
   face stands for the patch;
8. for every leaf point v and axis a, with w = v + â and the signs where §2.4 finds them:
   the mask's bit is set exactly when v and w differ in sign, and then the crossing's
   fraction lies in [0, 1], its normal's length, worked in `f64`, is within 10⁻⁶ of 1,
   its component along a is not negative when v is inside and not positive when v is
   outside, and its group is 0 or an id the table names;
9. for every leaf point v and axis a, the point u = v − â, when in no leaf, has v's sign;
10. walking the sign grid's nodes from its root table, as §2.4 does, reaches every leaf,
    and no upper node, lower node, leaf or tile value twice.

A point beyond the `i32` range of coordinates, which rules 7 to 9 reach from the range's
ends, is the background: sign 0, in no leaf.

Rules 7 and 9 hold that only a leaf point owns an edge whose ends differ. Rule 10 refuses
what §2.5 leaves unchecked, nodes shared between entries, so that checking a set costs what
its bytes hold (ADR-0038).

## 5. The narrow-band SDF convention, version 2

A grid of `f32` is an SDF written to this convention when its free pairs hold
`brodo.sdf.version` = `2` (ADR-0039); version 1's key, `sdf.version`, is not read
(ADR-0053), and the convention is otherwise version 1's:

- voxel v is sampled at the image of v + ½ under the transform, its centre;
- its value is the signed distance there to the surface, in the grid's unit, negative
  inside;
- the voxel size is the same along x, y and z, h;
- leaves lie within a band of N voxels of the surface, their values clamped to ±N·h;
- inside tiles hold −N·h; the background is +N·h, which gives N·h to a reader.

A Hermite set on the same tree places its points at the voxels' corners, the SDF's
samples shifted by −h/2.

## 6. Versions

Each format carries its own version: the frozen layout in its header, the cache profile in
its header, the archive profile in its header, Hermite data, the SDF convention, levels of
grids and Hermite data on levels in free pairs; which older versions a release reads is TESTING.md V6's (ADR-0038). The frozen
layout is at version 2 (ADR-0052); the cache and archive profiles at version 3, their
directory last, version 2 still read and written on request (§3.5, §8.8, ADR-0067);
Hermite data at version 3 and the SDF convention at version 2, their keys under `brodo.`
(ADR-0053). Levels of grids and Hermite data on levels are at version 1 (ADR-0068). No other earlier version is read: before 1.0, the owner set V6's rule aside
for them (ADR-0053, ADR-0054).

Within a version only two changes are made, each recorded in CHANGELOG.md: a value type
code (§1.1) or an archive's value encoding code (§8.5) added, which a reader that does not
know it refuses; and a reader's rule added that refuses only what brodo's writer never
wrote, so that every file brodo wrote at that version is still read. Any other change to
the bytes or to what a reader takes raises the version. A cache file holds frozen buffers
of its own version (§3.4), so raising the frozen layout's version raises the cache
profile's, and the cache profile's raises the archive profile's (§8); Hermite data, the
SDF convention, levels of grids and Hermite data on levels carry versions of their own.

## 7. Test vectors

The golden files in `crates/brodo/tests/data/`, written by brodo's Format-tier tests
(TESTING.md §1), each fixing its format's bytes; the vectors of OpenVDB files are in §9:

| File | Holds |
| :--- | :--- |
| `frozen_v2_f32.bin` | a bare frozen buffer of `f32`: leaves, and a tile at each level |
| `frozen_v2_f64x3.bin` | a bare frozen buffer of three `f64`, the same tree |
| `cache_v3.bin` | a cache file of two grids, `f32` and three `f32`, with bounds and a free pair, and an entry of bytes, `readme`, between them |
| `cache_v3_empty.bin` | a cache file of no entry: its header and its last block |
| `cache_v2.bin` | `cache_v3.bin`'s entries at version 2 |
| `archive_v3.bin` | an archive of the same entries as `cache_v3.bin` |
| `archive_v3_grids.bin` | an archive of `cache_v3.bin`'s two grids alone |
| `archive_v3_quantised.bin` | an archive of the same two grids, the first in binary16, the second in 8 bits |
| `archive_v2.bin` | `archive_v3.bin`'s entries at version 2 |
| `archive_v2_grids.bin` | `archive_v3_grids.bin`'s grids at version 2 |
| `archive_v2_quantised.bin` | `archive_v3_quantised.bin`'s grids at version 2 |
| `hermite_v2.bin` | a cache file holding one Hermite set of version 2, `golden`, on one leaf, with two named groups: refused by its version (§4.2, rule 1) |
| `hermite_v3.bin` | `hermite_v2.bin`'s set at version 3: its sign grid and its entry of crossings, in a cache file of version 3 |
| `hermite_v3_cache_v2.bin` | `hermite_v3.bin`'s set in a cache file of version 2 |
| `levels_v1.bin` | a cache file holding one set of levels, `golden`, of three levels: two grids on the coarsest and one on each finer, an octant marked with no leaf and a leaf past an upper side among them (§11) |
| `hermite_levels_v1.bin` | a cache file holding one Hermite set on levels, `golden`, of a ball on three levels, with one named group, leaves past the regions' upper sides among its leaves (§12) |

## 8. The archive profile, format version 3

The entries of a cache file in one file, each payload cut into chunks compressed apart
(ARCHITECTURE.md §4.7). Media type `application/vnd.brodo.archive; version=3`, stated and
not registered (ADR-0041). It is read back as the cache file (§3) of the same entries: a
reader decompresses each entry's chunks, in order, into its payload, restoring leaf values
stored quantised (§8.5), and checks the cache file so made as §3.4 does. Every part's place
follows from those before it, with no gap; the directory and the count of entries come
last, as in a cache file (ADR-0067). The version is raised again when the codec changes
(ADR-0067).

| Part | At | Size |
| :--- | :--- | :--- |
| header | block 0 | 1 block |
| per entry, in directory order: metadata, the cache file's (§3) | block 1 for the first, then the block after the previous part | its length, zero-padded to a block |
| then its chunk table, and its ranges for encoding 2 (§8.5) | the block after its metadata | 8 bytes a chunk, then 16 bytes a component for encoding 2, zero-padded to a block |
| then each chunk, in order | the block after the previous part | its compressed length, zero-padded to a block |
| directory | the block after the last entry's last chunk, or block 1 | 1 block per entry |
| last block | the block after the directory, the file's last | 1 block |

### 8.1 Header and last block, one block each

| Byte | Field | Value |
| :--- | :--- | :--- |
| 0 | magic | the bytes `BRDA` |
| 4 | version | `u32` 3 |
| 8 | unused | `u32` 0 |
| 12 | codec | `u32` 1: the LZ4 block format |
| 16 | leaves a chunk | `u32` 512 |
| 20 | unused | 12 bytes, zero |

The last block is a cache file's (§3.1): the entry count, `u32`, then 28 bytes of zero.

### 8.2 Directory entry, one block

| Byte | Field |
| :--- | :--- |
| 0 | metadata offset, `u32` blocks |
| 4 | metadata length, `u32` bytes |
| 8 | chunk table offset, `u32` blocks |
| 12 | chunk count, `u32` |
| 16 | payload length, `u32` blocks |
| 20 | value type, `u32` code, §1.1, for a grid; 0 for bytes |
| 24 | value encoding, `u32` code, §8.5, for a grid; 0 for bytes |
| 28 | kind, `u32`: 0 a grid, 1 bytes |

### 8.3 Chunks

A chunk table entry is the length of the frozen buffer's bytes the chunk holds, `u32`
blocks, then its length compressed, `u32` bytes. A grid's frozen buffer (§2) is cut at its leaf values
section's start, every 512 leaves within it (512 × 512 × value size bytes), and at that
section's end, 512 × value size bytes a leaf on from its start; a piece of no bytes is
left out, so the first chunk holds the header, the root table and the nodes, and the last
the tile values, if there are any. Each chunk is one LZ4 block, as the LZ4 project's
`lz4_Block_format.md` describes it: no frame, no checksum, no stated length. Before
compression a chunk is its bytes of the frozen buffer, or, for a leaf chunk (one within
the leaf values section) of an encoding other than 0, those bytes encoded as §8.5 says;
its length before compression follows from the table's. An entry of bytes' payload is cut
every 512 × 512 bytes, its last chunk the rest, each exact.

### 8.4 What a reader checks

A reader refuses a file, before answering anything, unless:

1. its length is a multiple of 32;
2. the magic and version 3, codec 1, 512 leaves a chunk, the header's and the last
   block's unused bytes zero, and its length at least (count + 2) × 32, so that the
   directory, the count's blocks before the last block, follows the header;
3. for each entry: its kind 0 or 1, an entry of bytes' value type and encoding 0; a
   grid's value encoding 0, or 1 or 2 with a
   value type of code 1, 2, 5 or 6; for encoding 2, each range's ends finite, the least at
   or below the greatest, and their difference finite; its metadata at the block right after
   the previous part, 32 for the first, its chunk table at the block right after the
   metadata and each chunk at the block right after the part before it, all ending at or
   before the directory; the bytes between parts zero;
4. its chunks' lengths, none zero, add up to its payload's length, and each chunk
   decompresses to exactly its length before compression, which for a leaf chunk follows
   from rule 6's cut, read from the frozen header (§2.1) in the first chunk;
5. the cache file so made, its leaf values restored as §8.5 says, passes §3.4;
6. each entry's chunks are cut as §8.3 cuts its payload;
7. the last entry's last chunk ends, padded, where the directory starts, or, with no
   entry, the header does.

That a chunk's compressed bytes are those brodo's compressor gives is not checked: another
compressor's valid LZ4 block of the same bytes is read (ADR-0016). Nor are a quantised
chunk's codes: a binary16 code of an infinity or a NaN, which brodo never writes, restores
as one, and an 8-bit grid's ranges need not be its values' least and greatest.

### 8.5 Value encodings

A grid's value encoding says how its leaf chunks hold its leaf values; its other chunks,
and so the background and the tiles, are its frozen buffer's bytes. A value's scalars are
its components, x, y, z, or the value itself for a type of one, and a leaf chunk's scalars
are taken in order, each value's in turn. A value restored is written as its type writes
it (§1.1).

| Code | Encoding | Value types | A scalar before compression |
| :--- | :--- | :--- | :--- |
| 0 | exact | any | not encoded |
| 1 | binary16, shuffled | 1, 2, 5, 6 | 2 bytes |
| 2 | 8 bits over a range | 1, 2, 5, 6 | 1 byte |

**Binary16.** Each scalar x is stored as the IEEE 754 binary16 nearest it, ties to the one
of even significand, as a `u16` code; a leaf chunk before compression is the low bytes of
its codes, in order, then their high bytes. A scalar restores as its code's value, which
`f32` and `f64` hold exactly. The writer refuses a NaN, or x beyond ±65504; the value
restored, x', is within 2⁻¹¹ × |x| + 2⁻²⁵ of x.

**8 bits.** The grid's ranges, after its chunk table entries, are for each component, in
order, two `f64`: lo and hi, the least and the greatest of that component over the grid's
leaf values, or 0 and 0 with no leaf. Each scalar x is stored as one byte, q = (x − lo) /
(hi − lo) × 255 rounded to the nearest integer, half away from zero, or 0 where hi = lo,
each step in `f64`; a leaf chunk before compression is its bytes, in order. A scalar
restores as lo + q × ((hi − lo) / 255), in `f64`, rounded to the nearest of its type. The
writer refuses a NaN, an infinity, or hi − lo beyond `f64`'s range; x' is within
(hi − lo) / 510 of x, to the rounding of `f64` and of x's type.

### 8.6 Reading a region

A reader of one grid's region, a box of voxels, decompresses that grid's first chunk, its
last if it holds the tile values, and each leaf chunk holding a leaf whose 8 × 8 × 8 voxels
meet the box (ADR-0016). Reading a file at a path, it reads the header, the last block,
the directory, every entry's metadata and chunk table, and the chunks it decompresses, each with its
padding; given the file's bytes whole, it reads them all. It refuses a file, before answering anything, unless:

1. rules 1 to 3 and 7 of §8.4 hold, and, for every entry, its chunks' lengths add up to its
   payload's length, rule 3's padding of zeros checked only within the bytes it reads;
2. the grid's metadata passes §3.4, rule 4;
3. each chunk it decompresses does so to exactly its length before compression, its first
   before any other;
4. the grid's chunks are cut as §8.3 cuts its frozen buffer, read from the frozen header in
   its first chunk;
5. its frozen buffer passes §2.5, the leaf values section's bytes aside, with the
   directory's value type, so that a walk of its nodes into the regions that meet the box
   reaches each once.

A chunk it does not decompress is not checked to decompress, nor are its values, nor,
read at a path, the padding of a part it does not read: a file that a whole read (§8.4)
refuses may answer a region. It answers a voxel within the box as
the frozen buffer does, and refuses any other, though the chunks it holds may cover it.

### 8.7 Listing

A listing reads the header, the last block, and each entry's directory entry, metadata and
chunk table, and decompresses no chunk (ADR-0016); reading a file at a path, it reads
nothing else, and given the file's
bytes whole, it reads them all. It refuses a file, before answering anything, unless:

1. rules 1 to 3 and 7 of §8.4 hold, and, for every entry, its chunks' lengths add up to its
   payload's length, rule 3's padding of zeros checked only within the bytes it reads;
2. every grid's metadata passes §3.4, rule 4, and its value type is one of §1.1;
3. every entry of bytes' metadata passes §3.4, rule 7, its byte length within the last of
   its payload's blocks.

A chunk is not checked to decompress, nor a grid's bounds against its leaves and tiles,
nor an entry of bytes' padding, nor, read at a path, a chunk's padding: a file that a whole read (§8.4) refuses may be listed.

### 8.8 Version 2

Version 2 is still read, and written on request by a writer given every entry at once
(ADR-0067, TESTING.md V6). As a cache file's version 2 does (§3.5), it holds the count of
entries in its header, at byte 8, and its directory at block 1, the first entry's
metadata at (count + 1) × 32, and the last entry's last chunk ending, padded, where the
file ends; it has no last block. A reader, a region's (§8.6) and a listing (§8.7) check it
as for version 3, with those places, rule 2 without the last block, and rule 7 ending the
last chunk at the file's end. Version 1, which held grids alone, its directory's last word
unused, is not read (ADR-0054).

## 9. OpenVDB files

A grid of `f32`, `f64`, `[f32; 3]` or `[f64; 3]` written as OpenVDB's `.vdb` file at file
version 225, as OpenVDB 14.0.0 reads and writes it (ADR-0046), §9.1 to §9.6, and the files
of OpenVDB 12 to 14 that brodo reads (ADR-0047), §9.7; where the layout was learnt is in
[PROVENANCE.md](../PROVENANCE.md). Unlike §1, a string here is a `u32` byte length and its
bytes, with no padding, and nothing is aligned to blocks. Every number is little-endian.
A **value** is one `f32` or `f64`, or for a vector three, x, y and z in that order. The
test vectors of what brodo writes are in `crates/brodo/tests/data/`: `vdb_v225.bin`, a
float level set and a double grid on one topology of five leaves and a tile at each
level, and an empty float grid; and `vdb_vec_v225.bin`, a grid of `[f32; 3]` holding
`brodo.sdf.version` and one of `[f64; 3]` on that topology, and an empty grid of
`[f32; 3]`.

### 9.1 Header

| Field | Bytes |
| :--- | :--- |
| magic, `0x56444220` as an `i64` | 8 |
| file version, 225, `u32` | 4 |
| library version, 14 and 0, two `u32` | 8 |
| grid offsets follow: 1, `u8` | 1 |
| UUID: `00000000-0000-0000-0000-000000000000`, ASCII, no length | 36 |
| file metadata: a count of 0, `u32` | 4 |
| grid count, `i32` | 4 |

Then each grid: its descriptor (§9.2) and its body (§9.3), the next grid's descriptor at
the body's end.

### 9.2 Grid descriptor

The grid's name, a string; its type, `Tree_float_5_4_3`, `Tree_double_5_4_3`,
`Tree_vec3s_5_4_3` or `Tree_vec3d_5_4_3`, of `f32`, `f64`, `[f32; 3]` and `[f64; 3]`; an
empty string, the grid not being an instance; then three `i64`, each a byte offset from the start
of the file: the body's start, the start of its leaf buffers (§9.6), and the body's end.

### 9.3 Grid body

1. Compression flags, `u32`: 2, active-mask.
2. Metadata: a `u32` count, then each entry sorted by name: its name, its type name, a
   `u32` byte count, and the value. Seven entries:

   | Name | Type | Value |
   | :--- | :--- | :--- |
   | `class` | `string` | `level set` for a grid of `f32` or `f64` holding `brodo.sdf.version` (§5), else `unknown` |
   | `file_bbox_max` | `vec3i` | the greatest voxel of a leaf or tile, three `i32`; with none, `i32::MIN` thrice |
   | `file_bbox_min` | `vec3i` | the least such voxel; with none, `i32::MAX` thrice |
   | `file_compression` | `string` | `active values` |
   | `file_mem_bytes` | `int64` | 0 |
   | `file_voxel_count` | `int64` | the voxels of every leaf and tile |
   | `name` | `string` | the grid's name |

3. The transform: the string `AffineMap`, then sixteen `f64`, a 4×4 matrix row by row, M,
   by which OpenVDB maps a row vector (x, y, z, 1) to world coordinates. From brodo's 3×4
   map A, whose last column is the translation t: M's upper 3×3 is A's transposed, its last
   column (0, 0, 0, 1), and its fourth row t + A·(½, ½, ½), so that OpenVDB's index v is
   brodo's voxel centre.
4. The topology (§9.4), then the leaf buffers (§9.6).

### 9.4 Topology

An `i32` 1; the background, one value; the root's tile count and its upper-node count, two
`u32`. Then each root tile in ascending origin, x first: its origin, its value, and 1, a
`u8`, active. Then each upper node in ascending origin, x first: its origin, then its masks
and values (§9.5), then each of its lower nodes, and in each lower node its masks and
values and then 512 set bits per leaf, a leaf's value mask, all in ascending place.

A node's **place** for a voxel v: with c the log₂ of its child's edge and n of its side,
lx = (vx >> c) mod 2ⁿ and likewise ly, lz; place = lx·2²ⁿ + ly·2ⁿ + lz, z fastest. An
upper node has c = 7, n = 5; a lower node c = 3, n = 4; a leaf c = 0, n = 3.

### 9.5 A node's masks and values

A **mask** is its node's places as `u64` words, place p at bit p mod 64 of word p div 64:
4096 bytes for an upper node, 512 for a lower node, 64 for a leaf. An upper or lower node
writes its child mask (a lower node or a leaf at the place), then its value mask (a tile at
the place), then its values: a `u8` 0, then each tile's value in ascending place, the other
places holding the background or a child.

### 9.6 Leaf buffers

Each leaf in the topology's order: its value mask again, 512 set bits; a `u8` 0; then its
512 values in place order, z fastest, which is brodo's leaf order (§1.2) with x and z
exchanged.

### 9.7 Reading

A reader takes what §9.1 to §9.6 state with these differences, and refuses a file that
breaks them; of several broken rules, which is named is not promised.

1. **Header.** File version 224 or 225; any library version and UUID; grid offsets, 1;
   the file's metadata entries skipped by their byte counts. A grid's body starts at its
   descriptor's end and ends within the file, where the next descriptor starts, and the
   last grid's where the file ends; a grid read has its leaf buffers' offset from its
   start to its end.
2. **Grids read and skipped.** A grid whose type is none of the four of §9.2, among them
   one saved as half floats, whose type OpenVDB writes
   with `_HalfFloat` appended, or whose instance string is not empty, an instanced grid
   with a leaf buffers' offset of 0, is skipped whole, by its offsets, and its name
   returned. A read of the grids of one name skips every grid of another name so, by its
   offsets, its name not returned and its body not checked.
3. **Compression flags**: 0, 2, 4 or 6. Zip (1) and any other bit are refused.
4. **Metadata.** Every entry's bytes are skipped by its count. Of entries of type
   `string`, `name` and those whose name begins `file_` are dropped, and the others kept,
   as UTF-8, among the grid's free pairs, but for a level set's `class`, which rule 8 may
   replace by `brodo.sdf.version` (§5).
5. **Transform**, one of four maps by its name, each read into OpenVDB's 4×4 matrix M of
   §9.3: `AffineMap`, sixteen `f64`, M itself, whose last column is (0, 0, 0, 1);
   `ScaleMap` and `UniformScaleMap`, fifteen `f64`, a scale s, then twelve derived values
   not read, M = diag(s, 1); `UniformScaleTranslateMap`, eighteen `f64`, a translation t,
   then the fifteen of a scale map, M = diag(s, 1) with t as its fourth row. Any other map
   is refused. brodo's map A has M's upper 3×3 transposed and translation M's fourth row
   less A·(½, ½, ½), so that a round trip through §9.3 may differ by rounding; the voxel
   size is the length of each of A's first three columns.
6. **Topology.** As §9.4, with the root's tiles of any active byte, 0 or 1, and in any
   order of distinct origins, each a multiple of 4096, as the upper nodes'. Every node's
   values are read as §9.8 states, with the node's value mask as its active places, of
   32 768, 4096 or 512 places.
7. **Leaf buffers.** A leaf's value mask is the one its topology states, then its values
   as §9.8 states. The last leaf's values end at the body's end.
8. **What brodo makes of it** is ARCHITECTURE.md §4.7's (ADR-0047).

### 9.8 A node's values, as OpenVDB writes them

A `u8` **indicator**, at every compression; then, by indicator, one or two **inactive
values** and a **selection mask** of the node's places (§9.5); then the values stored:
every place's at indicator 6, or without active-mask (flags 0 or 4), else the active
places' alone, in place order. An inactive place holds:

| Indicator | Inactive values | Selection mask | An inactive place holds |
| ---: | ---: | :--- | :--- |
| 0 | 0 | no | the background |
| 1 | 0 | no | minus the background |
| 2 | 1 | no | the value stored |
| 3 | 0 | yes | the background where its bit is set, else minus the background |
| 4 | 1 | yes | the background where its bit is set, else the value stored |
| 5 | 2 | yes | the second value where its bit is set, else the first |
| 6 | 0 | no | its own value, every place stored |

Minus a vector is minus each of its components. Each inactive value is one value (§9).

With Blosc (flag 4), the values stored are preceded by an `i64` n: n > 0, a Blosc chunk of
n bytes; n ≤ 0, −n bytes of the values as they are. Without it, they follow as they are. A
Blosc chunk (c-blosc's `README_CHUNK_FORMAT.rst`) has a 16-byte header: format version 2,
a codec version not read, flags, a type size, which need not be the value's size (OpenVDB
writes 4 for a vector of either type), then `u32`s the values' byte count, which is
the count stored times the value's size, a block size, and the chunk's own byte count, n.
With flag bit 1, the values follow as they are, to the chunk's end. Otherwise its codec,
bits 5 to 7, is LZ4 (1), bit 2 (bit shuffle) clear, and its values, of one byte or more, fit
one block: an `i32`, the block's offset from the chunk's start, 20, then the block, to the
chunk's end, split into type-size streams unless bit 4 is set or the block is shorter
than the block size; each stream an `i32` length and that many bytes, LZ4's block format,
or, of the stream's own length, as it is. With bit 0, the block is byte-shuffled: of its m
whole values of the type size, byte b of value j is at b × m + j, a remainder past them
left in place. Any other chunk is refused.

Test vectors of reading, written by OpenVDB, are in `crates/brodo/tests/data/`:
`vdb_by12_v224.bin` and `vdb_by14_v225.bin`, the same seven grids with Blosc, by OpenVDB
12.0.0 and 14.0.0, and `vdb_by14_none.bin`, one of them uncompressed; what brodo makes of
each, as OpenVDB's own reading gives it, is in `vdb_read_expect.txt` and
`vdb_read_none_expect.txt` (`spikes/vdbread/oracle/`, `oracle expect`); and
`vdb_vec_by12_v224.bin` and `vdb_vec_by14_v225.bin`, a grid of `[f32; 3]` and one of
`[f64; 3]`, each of seven leaves whose inactive values take the seven indicators, and an
empty one, with Blosc, by OpenVDB 12.0.0 and 14.0.0 (`spikes/vdbvec/oracle/`), what brodo
makes of each in `vdb_vec_read_expect.txt`.

## 10. Binary STL, as colino writes it

colino reads STL as the Library of Congress's descriptions fdd000505 and fdd000506 have it
(ARCHITECTURE.md §5.1) and writes binary STL alone, so (ADR-0064):

| Offset | Bytes | Content |
| :--- | :--- | :--- |
| 0 | 80 | the ASCII text `binary STL written by colino`, then zero bytes |
| 80 | 4 | `u32` n, the triangle count |
| 84 | 50 × n | each triangle in the mesh's order: 12 `f32`, its normal and its three corners as x, y, z, then a `u16` 0 |

- A corner is the vertex the triangle names, in the triangle's order, each coordinate
  rounded from `f64` to the nearest `f32`, ties to even; a coordinate not finite, or
  rounding beyond `f32`'s finite range, is refused, not written.
- The normal is (b − a) × (c − a) of corners a, b, c worked in `f64` before rounding,
  divided by its length and then rounded to `f32`; where the length is 0, it is (0, 0, 0).
- The header never begins with `solid`, and holds no date or path: the same mesh gives the
  same bytes. The mesh's unit and groups are not written; a reader finds every triangle's
  corners as vertices of their own, in group 0.

## 11. Levels of grids, version 1

Grids of several voxel sizes laid over one another, the finer where a coarse one is not
enough (ARCHITECTURE.md §4.10, ADR-0068), in a cache file (§3) of version 3 or 2, the set's
bytes the same in either.

### 11.1 The set

Level 0 is the coarsest; each level's voxels are half the size of the level's above it,
l − 1's, corners aligned: voxel v of a level covers voxels 2v to 2v + 1 of the next along
each axis. An **octant** of a leaf is 4³ of its voxels, what one leaf of the next level
covers; octant k, with bits i, j and l from the lowest, of the leaf at origin o is the
voxels from o + 4 (i, j, l), and the next level's leaf over it has origin 2 (o + 4 (i, j,
l)). A set is:

- for each level one **grid** or more, of any value types, all with the same leaves and
  tiles, their free pairs holding `brodo.levels.version` = `1`, `brodo.levels.set` = the
  set's name and `brodo.levels.level` = the level;
- one **entry of masks**, an entry of bytes, its free pairs holding `brodo.levels.version`
  and `brodo.levels.set` as the grids' and `brodo.levels.count` = the number of levels, at
  least 1.

A level and a count are in decimal with no leading zero. Keys beginning `brodo.levels.` are
the format's: a writer puts no other. Other grids and other keys are free.

The entry's bytes are one byte a leaf, for each level but the finest from level 0 on, in its
grids' leaf order (§2: the leaves' Morton order): bit k is set where octant k is refined. A
leaf whose octant is refined stays in its level. An octant may be marked with no leaf of the
next level over it, where that level holds only its background there, as an SDF far from the
surface; and a leaf of the next level may lie past a marked octant's upper sides, for the
lattice points and edges there (§4.1).

### 11.2 What a reader checks

A reader finds the entries whose `brodo.levels.set` is the name asked for, and refuses the
set unless:

1. there is one entry of masks, and each entry has the keys of §11.1 for its kind, no other
   beginning `brodo.levels.`, and `brodo.levels.version` 1; the count is at least 1, each
   grid's level is below it, and each level below it has a grid;
2. a level's grids have the same leaves, by number and origin, and the same tiles, by level
   and origin in the order of their numbers, and each grid's walk from its root table (§2.4)
   reaches every leaf and tile value;
3. a level's grids have the same unit, voxel size and transform, by their bits, and each
   finer level has the unit of the level above it, half its voxel size, and its transform
   with the first three numbers of each row halved, each halved as an `f64` and compared by
   its bits;
4. the entry's byte length is the number of leaves of every level but the finest;
5. no level but level 0 holds a tile;
6. a leaf with a bit set has each coordinate of its origin in [−2³⁰, 2³⁰), so that the next
   level's leaves over it lie in the `i32` range;
7. each leaf of a level but level 0, at origin f, lies over a marked octant of the level
   above, or one of the seven origins f − 8 (i, j, l), i, j and l each 0 or 1 and not all 0,
   does.

Whether every marked octant holds its leaf, and whether levels side by side differ by more
than one, are not checked: a set may be either way.

## 12. Hermite data on levels, version 1

Hermite data (§4) on a set of levels (§11), a finer level given only where the one above is
refined (ARCHITECTURE.md §4.9, ADR-0068), in a cache file (§3) of version 3 or 2, the set's
bytes the same in either. A finer level ends where its region does, and there breaks the
rules of a set alone, so its keys are not §4's, and a reader of §4's sets does not find it.

### 12.1 The set

A set is a set of levels of the same name (§11.1), and for each of its levels:

- a **sign grid**, of `u8`, as §4.1's, one of the level's grids, its free pairs holding, beside
  §11.1's, `brodo.hermite_levels.version` = `1`, `brodo.hermite_levels.set` = the set's name
  and `brodo.hermite_levels.field` = `sign`; level 0's holds the group table too, for every
  level: `brodo.hermite_levels.group.<id>` as §4.1's `brodo.hermite.group.<id>`;
- an **entry of crossings**, its bytes as §4.1's for the sign grid's leaves, its free pairs
  holding `brodo.hermite_levels.version` and `brodo.hermite_levels.set` as the sign grid's,
  `brodo.hermite_levels.field` = `crossings` and `brodo.hermite_levels.level` = the level, in
  decimal with no leading zero.

Keys beginning `brodo.hermite_levels.` are the format's: a writer puts no other. Other grids
on the levels, other grids and other keys are free.

Point v of a level lies where point 2v of the next does. The **block** of a refined octant is
the 9³ points of the next level from its leaf's origin (§11.1), b, to b + 8 along each axis,
and the edges between them: those of its upper faces belong to the leaves past them, which a
set holds where a surface crosses them. The sign of a level at a point is its leaf's, where
one holds the point; on level 0, that found by §2.4; and on another level, where none does,
that of the level above at half the point's coordinates, each rounded down, found in the same
way. A point beyond the `i32` range is outside, sign 0, and in no leaf.

### 12.2 What a reader checks

A reader finds the entries whose `brodo.hermite_levels.set` is the name asked for, and
refuses the set unless:

1. the levels of that name keep §11.2;
2. each level has one sign grid, of type `u8`, among the set of levels' grids, and one entry of
   crossings, and each entry has the keys of §12.1 for its kind, no other beginning
   `brodo.hermite_levels.`, and `brodo.hermite_levels.version` 1; an entry of crossings' level
   is below the count;
3. the group table is as §4.2 rule 2 says;
4. each level keeps §4.2's rules 3, 4 and 6, and level 0 all of rules 3 to 9;
5. a leaf of a level but level 0 with an octant refined lies over a refined octant of the level
   above;

and, on each level but level 0, with signs as §12.1 finds them:

6. for every leaf point v and axis a, with w = v + â: where w is in a leaf or beyond the
   range, or the edge is in a block, the mask's bit is set exactly when v and w differ in
   sign; and wherever a bit is set, the crossing's values are as §4.2 rule 8 says;
7. for every edge of a block whose lower end is in no leaf, the two ends have one sign;
8. every point of a block whose coordinates are all even, and which a leaf holds, has the sign
   of the level above at half of them.

An edge from a leaf point that is in no block and whose upper end is in no leaf is not
judged: the set does not say its end's sign. Rule 7 holds that a leaf left out of a refined
octant holds no surface, and rule 8 that a surface followed from one level to the next has no
gap between them.
