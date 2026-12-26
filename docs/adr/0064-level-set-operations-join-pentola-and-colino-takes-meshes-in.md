# ADR-0064: Operations on level sets join `pentola`, and `colino` is the way meshes come in

- **Status**: Amended
- **Date**: 2026-12-08

## Context

ADR-0012's amendment of 2026-11-02 kept operations on level sets outside the repository
(B-003), and ADR-0063 named `pentola` as where they would go should a decision bring them
in. On 2026-12-08 the owner brought in operations of their own on brodo's grids, 3,633
lines in 17 files, their licence the owner's to give (MIT OR Apache-2.0): Booleans, hard,
blended by a rolling ball and chamfered; offsets, openings, closings and shells; a grid's
zero set as a mesh, by surface nets and by Dual Contouring with the quadratic error
function (Ju et al. 2002), and the repair of that mesh's self-intersections; mass
properties; a minimum wall thickness; closed voids; and binary STL written.

Brought in beside colino as it was, they would make a second mesh type, a second search
for a mesh's nearest point and a second STL format. They would also break the order of
the crates: an offset or a shell finds each voxel's distance to a mesh, as colino's
conversion does, and colino depended on `pentola` for its topology report and its check
of thin places. colino's conversion itself (`convert`, `hermite`) used neither.

The owner asked for the cleanest structure for the project as a library, backward
compatibility set aside in 2.0, with brodo a sparse-volume crate and meshes given no more
than the volumes need. Three structures were weighed on 2026-12-08: three crates,
colino merged into `pentola`; four, as below; and five, meshes in a crate of their own.

## Decision

Accepted by the owner on 2026-12-08.


- **The order** is `brodo`, `colino`, `pentola`, `mestolo` (CODING.md Rule 11, `LAYERS`).
- **brodo** stays a store of sparse volumes (ADR-0012): no operation on level sets and no
  mesh.
- **colino is the way meshes come in**: its `Mesh`, reading STL, OBJ and 3MF, writing
  binary STL, and the conversion of a mesh to a narrow-band SDF and to Hermite data. It
  depends on brodo alone. Its tree of boxes, distances, intersections and winding number
  serve the conversion; `pentola` uses them as items under `#[doc(hidden)]`, which promise
  nothing (AGENTS.md), so that meshes are given no more public API than the conversion's.
- **pentola holds the operations on volumes**: analysis and morphology (ADR-0063), the
  topology report and the check of thin places, moved from colino, and the operations
  brought in: Booleans, offsets and shells, a grid's zero set as a colino `Mesh`, mass
  properties, wall thickness and voids. It depends on brodo and colino.
- **One of each**: the brought-in mesh type and nearest-point search give way to colino's,
  the search chosen by a benchmark of both before it lands (TESTING.md T10).
- **No concept of a user** (AGENTS.md S4): what the brought-in code carried for its
  original user, a scalar type with a derivative by a parameter (`Dual`, `Probe`, `Sens`)
  and words of a shape graph and its evaluation, is left out; the operations work in `f32`
  and `f64`. References to the original project's records are replaced by brodo's.
- **Recorded**: PROVENANCE.md names each brought-in file's source as the owner's own code,
  brought in on 2026-12-08, without naming the project it came from, and the papers it
  draws on.

Set aside:

- **Three crates, colino merged into pentola**: one crate fewer, but colino's users, who
  only convert, would depend on every operation, and colino would end on crates.io.
- **Five crates, meshes in a crate of their own**: a mesh library usable without volumes,
  but more crates than a project whose subject is sparse volumes needs, and a second copy
  of the bounded read of a file.
- **colino above pentola, as it was**: an offset would need colino's distances from below
  it.

## Consequences

- Version 2.0.0 of every crate: `colino::report` and colino's check of thin places become
  `pentola`'s; colino's tree of boxes, distances, intersections and winding number leave
  its public API; CHANGELOG.md tells a user each moved path.
- ARCHITECTURE.md §1's "out of scope" no longer lists level-set operations and SDF to mesh
  for the project, only for brodo; §2, §5 and §8 follow.
- Tests follow what they hold (TESTING.md T2): the report's, the surface's and the thin
  places' tests move to `pentola` under their names; `convert_reference`'s Betti numbers
  of a sphere and a torus and its holed mesh move to `pentola`'s
  `convert_topology_reference`; `read_back_reference`'s test, holding the Hermite data
  and the report read back, becomes `a_conversion_read_back_gives_the_same_hermite_data`
  in colino and `report_reference`'s `a_conversion_read_back_gives_the_same_report`; and
  `sign_reference` counts components by a flood fill of its own.
- ADR-0012 and ADR-0063 are amended to name this record; B-003 is answered by it.
- Each brought-in operation lands with its reference tests (TESTING.md T12, T3), its
  PROVENANCE.md row, its benchmark items and its mutants run at the milestone's close.

## Amendment: the operations take an `Sdf`, and keep no sources

On 2026-12-09 the owner chose, of two shapes each, the operations' API and what they carry:

- **An `Sdf` type** in `pentola::sdf`: a `Grid<f32>` and its `GridMeta`, taken from a
  colino conversion or from parts checked against brodo's SDF convention (docs/formats.md
  §5): the mark, one voxel size along each axis with a translation, and a finite, positive
  background, the band's half-width. Each operation takes one and gives one, or a colino
  `Mesh`; its settings, such as the most regions it may add, are its own options struct
  (CODING.md Rule 22). The brought-in lattice, a voxel's corner at i·h with no origin, gave
  way to the metadata's transform. Set aside: functions taking a grid and a lattice, as
  brought in, which would not place a conversion with an origin.
- **No sources**: the brought-in grid of `u32`, the number of the shape deciding each
  voxel, carried beside the SDF through every operation, served the original project's
  shapes and is left out (AGENTS.md S4). Set aside: keeping it as a general label of the
  operand each voxel came from, a second grid in every operation for a use no user has
  asked for.

## Amendment: no minimum wall thickness

On 2026-12-09 the owner left the brought-in check of a minimum wall thickness out. Whether
a wall thinner than a given t is acceptable is a rule of the making of a part, its user's
to set (AGENTS.md S4); the topology report already finds walls and gaps thinner than two
voxels, where a conversion may have changed the shape (ARCHITECTURE.md §8.2); and the
check needed Dual Contouring's mesh, a nearest-point search and tiles split on demand for
this one use. A general measure a user could compare with a thickness of their own, the
Euclidean depth of each voxel or a local thickness on the medial axis, is held as a
request (ROADMAP.md §4) until one asks.

## Amendment: Booleans split an upper node's tiles

The brought-in Booleans took tiles of a leaf's size alone, as the original project's grids
held; a colino conversion holds an upper node's tiles, 128 voxels on a side, inside any
shape some 110 voxels in radius, and a root's beyond 4096. On 2026-12-09 the owner chose
that a Boolean splits each upper node's tile into its 4096 leaf-sized tiles before it joins,
and refuses a root's, which would split into some 1.3 × 10⁸. Set aside: refusing every tile
larger than a leaf, as brought in, which refuses a Boolean of most conversions of a real
part; and joining tiles of every size without splitting, a design and its checks of its
own. The operands are refused, too, unless they share one transform, unit and band, and a
blend or a chamfer unless its reach lies within the band, which the original project's
evaluation ensured by widening the band.


## Amendment: Dual Contouring takes Hermite data, and colino's search stays

Dual Contouring came in taking the original project's Hermite data and a grid's lattice;
on 2026-12-09 it took brodo's Hermite format (ARCHITECTURE.md §4.9) and the metadata of
the grid it lies on, so that any producer's data, colino's conversion of a mesh among them,
is meshed, and an `Sdf` is not needed. Its repair came in promising a mesh free of
self-intersections; breaking the clamp of a vertex to its cell, the number of passes or
the last pass's move onto the mass point changed no result on 6000 random tetrahedra, so
those are left unpromised (ARCHITECTURE.md §8.5).

The two nearest-point searches gave the same distances, within 1.2 × 10⁻¹⁴, from the
251 624 voxel centres within 4 voxels of a sphere of radius 50 voxels; colino's `Bvh`
took 109 ms against the brought-in search's 112 ms on 8192 triangles, 190 ms against
195 ms on 32 768, and 327 ms against 444 ms on 131 072 (Apple M5, a spike outside the
repository, 2026-12-09). colino's stays, as "One of each" asks, and the brought-in search
is not taken.

## Amendment: offsets and shells take Hermite data if given

The brought-in offsets and shells measured each voxel's distance to the operand's Dual
Contouring mesh, built from Hermite data the original project's evaluation made for every
shape; a pentola `Sdf` carries none, and a Boolean's result has none to give. On 2026-12-09
the owner chose, of three shapes, that an offset, an opening, a closing and a shell take an
`Sdf` and Hermite data as an `Option`: given, the distance is to its Dual Contouring mesh,
so that a sharp edge or corner it describes is kept; not given, to the SDF's surface nets
mesh, its edges cut by up to a voxel. The data is taken on the caller's word to be the
SDF's surface on its lattice. Each voxel's sign is the operand's, so that a point within
the operand stays inside, and the most leaf-sized regions an offset may add is its options'
(CODING.md Rule 22).

An opening or a closing joins two offsets; between them the first's surface, a level set of
the distance to a mesh, is meshed again: by Hermite data made from that distance, its
crossings found along each edge and its normals the direction from the mesh's nearest
point, when the operand's was given, so that the second offset keeps what the first's
sharp edges hold; by surface nets otherwise, as the operand was.

A shell's cavity, every tile farther from the solid's leaves than the wall and the band,
is removed at its level, an upper node's or a root's among them, where the brought-in code
took leaf-sized tiles alone, as Booleans' amendment of 2026-12-09 records.

Set aside: Hermite data required, as brought in, which would refuse an offset of a Boolean's
result; and the SDF alone, by surface nets, which would cut every sharp edge of a converted
part by up to a voxel.

## Amendment: mass properties integrate Hermite data's mesh if given

The brought-in mass properties counted each voxel's share inside the plane at its value,
clamp(½ − φ/h, 0, 1). A voxel on a convex edge counts half its cube where a quarter lies
inside, and the edges lie farthest from the centroid: a box of sides 2, 3 and 4 at
h = 0.25 came out 0.8 % over in volume and 2.9 % to 3.6 % over in its moments of inertia
(2026-12-09). On 2026-12-09 the owner chose that mass properties take Hermite data as an
`Option`, as offsets do: given, the volume and its first and second moments are integrated
over Dual Contouring's closed mesh by the divergence theorem, a signed tetrahedron from a
point to each triangle, so that the sharp edges the data describes are kept; not given,
the voxels' shares are summed as brought in. Self-intersections the repair leaves, which
it does not promise to remove, count twice or not at all where they lie.

Set aside: the voxels' shares alone, its bias written down; and sampling each voxel finer,
which shrinks the bias at a cost and does not remove it.

## Amendment: what T14's survey before 2.0.0 found

- **Date**: 2026-12-10

T14's survey ran, on 2026-12-10, a mesh converted and its Hermite data made, both written
to a cache file, read back and taken through an offset, a mass measure, Dual Contouring, a
Boolean and STL. Two uses needed what only the format's internals gave, and the owner
decided, on 2026-12-10, to take them before 2.0.0:

- A set read in place, `HermiteView`, had no way to the `Hermite` pentola's operations
  take but rebuilding it crossing by crossing from the sign grid found by the format's
  key; brodo gained `HermiteView::to_hermite`, the counterpart of `Hermite::entries`.
- An SDF read from a cache file took a thaw, a match on the value type, a grid made with
  the uniform merge rule and `Sdf::from_parts`; pentola gained `Sdf::from_entry`, refused
  as `EntryError`, of its own since brodo's `CacheError` is neither cloned nor compared as
  `SdfError` is, and `Sdf::entry` to write one.

A third, Hermite data carried through the offsets, Booleans and shells, so that their
result keeps sharp edges when meshed, adds a capability, and is recorded for a later
MINOR (ROADMAP.md §4).

## Amendment: what an SDF holds, a void, and an offset's regions (2026-12-16)

The review before 3.0.0 found three things the operations took on the caller's word or
missed. The owner chose, in the session, as proposed:

- `Sdf::from_parts`, and so `from_entry` and `from_converted`, refuses a value that is not
  finite, or a tile not below zero, as `SdfError::Values`. Every operation takes a tile for
  the inside, and `voids` took a tile of φ ≥ 0 for outside: a positive tile meant two
  things. A NaN went through Booleans, offsets and mass properties without a refusal.
- A closed void of the background alone, walled by leaves of inside voxels, is found:
  only a void holding a leaf's or a tile's voxel was, the background then counted to it.
  A void's box is its background's too, where it was its leaves' and tiles' alone.
- An offset finds the regions it makes leaves by stepping from the leaves, a leaf's edge
  at a time, through regions of the kind made alone, so that the work follows the regions
  made, which its budget bounds. The cube of the reach about each leaf was walked, about
  the leaves times the reach cubed: an inward offset of a large solid grew as its size to
  the fifth power, and one at the least corner of brodo's coordinates stepped through the
  regions past the coordinates' end before any it could make. A region the leaves reach
  only across the other kind is not made; where leaves part the tiles from the
  background, as in an SDF, there is none. The reach gains a voxel's diagonal, √3, for the
  surface's place within a leaf's voxel, where it had one voxel.

A bevel's reach, c1·c2 / (c1 + c2 − √(c1² + c2²)), is worked as the same
(c1 + c2 + √(c1² + c2²)) / 2, which loses no digit where one length is far below the
other.

## Amendment: an offset keeps an inside voxel inside (2026-12-24)

Issue 38, approved by the owner, reported that `offset` lost a voxel's side where the
surface's mesh passed through its centre: the distance was 0 and an inside voxel's value
−0.0, which every reader of an SDF takes as outside. A box whose face lay 1e-9 past a row
of voxel centres, its SDF −1.0000001e-9 there, offset by 0 gave −0.0. An inside voxel's
distance is taken as at least `f32::MIN_POSITIVE`, as colino's conversion takes it, where
the issue proposed the least value an `f32` holds: one convention serves both, and it is
no subnormal, which a reader may flush to zero. Only a value whose distance rounds to zero
changes, and only where the offset's own distance does not absorb it. A shell takes the
same distance, so that a voxel inside by more than the layer whose values it keeps, with
the mesh through its centre, is below zero too.

## Amendment: Dual Contouring carries groups (2026-12-24)

Issue 41, approved by the owner, reported that `dual_contour` dropped the group Hermite
data hold for each crossing, so that a user who names faces could not tell which triangles
are whose, though colino's `Mesh` holds a group for each triangle. The owner chose that
both triangles of a crossed edge take its crossing's group, and the mesh the set's names,
in place of §8.5's groups not carried. The repair moves vertices and may split a quad on
its other diagonal, but keeps each quad's two triangles together and in order, so it
changes no group. A set whose crossings are all in group 0 gives neither groups nor names,
even where its table names some, as colino's readers give a mesh with no named triangle.
The signature is the same and no vertex or triangle changes, so it is a MINOR's.

## Amendment: distances are measured from Dual Contouring's mesh unrepaired (2026-12-24)

Issue 40, approved by the owner, reported that the repair, made for a mesh few of whose
triangles cross, moved the surface off the planes the Hermite data gave, and so the values
of offsets, openings, closings and shells. Measured here on 2026-12-24, over three boxes in
four placements, three of them turned, at two voxel sizes and six operations, 144 cases, as
the largest error against the closed form: the 36 axis-aligned ones agreed; of the 108
turned, the repaired mesh was worse in 19, in 14 of them 0.16 to 0.29 voxels against 10⁻⁷, and the
unrepaired in 5, 0.294 against 0.324 at most, as the issue found. Splitting every quad on
its other diagonal, or on the lattice's own whichever way the quad turns, left the
unrepaired mesh worse by more, 0.342 against 0.385.

The owner chose, on 2026-12-24:

- **The operations given Hermite data measure from the unrepaired mesh**, in a MINOR: their
  values change, but no promise does, since where a Dual Contouring vertex lies was never
  one (ARCHITECTURE.md §8.5), and no signature. Set aside: a setting of `offset::Options`
  asking for it, which would leave the error to every user who did not know of it.
- **`contour::Options`**, made by `new` and changed by `with_repair` (CODING.md Rule 22),
  taken by the new `dual_contour_with` and `surface_area_with`; `dual_contour` and
  `surface_area` keep their signatures and the repair. `mass_properties` integrates the
  repaired mesh as before, the issue not asking otherwise.

## Amendment: the nearest-point search is public in pentola, and bounded (2026-12-25)

Issue 39, approved by the owner, reported that an offset and a shell searched the whole mesh
for every voxel, though a value past the band is clamped, and that a user who needs the
nearest point too built a second search over the same mesh. The owner chose, on 2026-12-25:

- **`pentola::nearest::Nearest`** wraps colino's `Bvh`, in place of the private type that
  did, and gives a point's distance, place and triangle, bounded or not. The search itself
  stays colino's alone, its bound added there and the point it had found given back, where
  pentola worked it out again. Set aside: colino's `Bvh` made public, which would promise its
  API to every user of a mesh, against this record's "meshes are given no more public API
  than the conversion's".
- **`offset_from` and `shell_from`** take one in place of Hermite data, that it is over the
  operand's surface on the caller's word. Openings and closings do not: the issue did not
  ask, and between their offsets the surface is another.
- **colino's `Bvh::nearest` keeps its form**, the bounded search a new method: pentola
  3.0.0, published, asks for colino `^3.0.0`, and so is built with 3.1.0 too, whose items
  under `#[doc(hidden)]` it uses and no check of the API sees. pentola's sources at `v3.0.0`
  were compiled against this colino and brodo on 2026-12-25.

No value changed: 396 offsets, openings, closings and shells, of boxes turned and not, with
Hermite data and without, gave the same leaves, tiles and bits before and after. The issue's
finding that the tree keeps a copy of each triangle's corners is left as it was, unmeasured.

## Amendment: Hermite data follow the operations (2026-12-25)

B-034 asked how Hermite data follow a shape through pentola's operations, and
`spikes/hermiteops/` measured it on 2026-12-25: over 114 cases Dual Contouring of a result's
data comes as near the closed form as of data made from the closed form itself, where the
result's SDF alone, by surface nets or interpolated, loses the edges. The owner chose, on
2026-12-25:

- **The methods**: a hard Boolean keeps its operands' crossings; a blend's are found on its
  value where its term gives the surface, by the distance to each operand's Dual Contouring
  mesh; an offset's all from the distance its values are measured by; a shell keeps its
  outer wall's and finds its inner's. Set aside: crossings interpolated from the result's
  values, which hold no edge better than surface nets; a blend's join left sharp; and a
  shell's outer wall found again by distance, which is slower and farther off.
- **`pentola::solid::Solid`**, holding an `Sdf` and its Hermite data, with every operation as
  a method giving both. The functions on an `Sdf` keep their form, and the values are
  theirs. That the two are of one surface is the caller's word, as in every function that
  takes both; what cannot be a set because they are not is refused, as the new
  `SdfError::Hermite`.
- **Blends are in it** from the start, a user of a rounded union needing its edges elsewhere
  as much as one of a hard union.
- **Groups** are joined by name, since a set names none twice (docs/formats.md §4.2), and a
  blend's face, of neither operand, is the nearer's.
- **Openings and closings take the offsets' method** between their two offsets, in place of
  the amendment of 2026-12-09's: it took the operand's side all along an edge to be the
  offset's, and so, for a radius below about a third of a voxel, found crossings on the
  operand's far side, the values off by up to about a voxel. A lattice point's side is now
  the operand's data's, no longer the mean of its eight voxels' values, so the unit test
  `a_points_sign_is_its_eight_voxels_mean`, which held that, is removed; what the sides come
  to is held by `tests/solid_reference.rs` against closed forms.
- **Four mutants are excluded no longer** in `.cargo/mutants.toml`, two of the mean's
  function and two of the halving's crossing: the code they were of is gone, and a pattern
  matching nothing fails the audit. None is put in their place.

brodo checks a whole set when one is made, 94 % of a hard Boolean's data's cost in the
spike; it was left as it is.

## Amendment: what P17's mutation run found (2026-12-25)

The run over the twelve files P17 changed, 1381 mutants, missed 57, two of them slower only
(TESTING.md T11). Tests added catch 24 of them: a solid scaled to voxels of 2¹⁶ and of 2⁻¹²
gives the same data, a blend keeps its operands' crossings to the bit where its term does not
give the surface, and a shell's normals leave its wall where a lattice edge runs along a face.

One of them failed on the code as it was: near a blend but outside its term, a lattice point
exactly on an operand's face took the side of the value zero, outside, where the operand's
data may have it inside, so the crossing moved to the next edge. The place was the same but
for rounding; §8.8 gives such a point its operands' side, and `combine.rs` now does. No
version was released with it.

The owner approved on 2026-12-25 that the other 33 be excluded in `.cargo/mutants.toml`, by
22 patterns: 11 give the same result, and 22 differ only within a crossing's rounding or in
which of two equals is taken, which §8.8 now says is not promised.

## Amendment: the cells of Dual Contouring are gathered by sorting (2026-12-26)

Each cell's crossings were kept in a list of its own, in a map by cell, so that making the
mesh held several times what the mesh does (issue 42). The crossed edges are now listed
once, and each of their cells with the edge's number in one list, sorted: a cell's crossings
come in the order they did, so that its sums, and the mesh, are the same bit for bit. Data
with more crossings than a `u32` numbers are refused as `MeshTooLarge`, as those with more
cells were.

The exclusion of a mutant of `rotate` in `.cargo/mutants.toml` names its line, since the
same mutant elsewhere in it is not excluded, and follows it from 307 to 336, as the owner approved
in the session: the calculation it excludes is the same.
