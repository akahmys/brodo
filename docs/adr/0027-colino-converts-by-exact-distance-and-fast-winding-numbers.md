# ADR-0027: colino converts by exact distance and fast winding numbers, into a band

- **Status**: Amended
- **Date**: 2026-10-20

Condensed on 2026-11-08 (ADR-0001): each decision is kept with its reason and what it set
aside; the text before is in git, this file as of `53f69d5`.

## Context

P2's third item turns a mesh into a narrow-band signed distance field (ARCHITECTURE.md
§5.1, ADR-0017). Read: Jacobson, Kavan and Sorkine-Hornung (2013), *Robust Inside-Outside
Segmentation using Generalized Winding Numbers*, ACM TOG 32(4) 33, for the winding number
as a sum of triangles' solid angles over 4π, each by van Oosterom and Strackee's formula
(their equation 6), and its threshold of 1/2; Barill, Dickson, Schmidt, Levin and Jacobson
(2018), *Fast Winding Numbers for Soups and Clouds*, ACM TOG 37(4) 43, for its
evaluation on a tree of axis-aligned boxes with a far-field Taylor expansion to second
order (Algorithm 1, equations 18 to 29, appendices A and B), which with β = 2 gave a
root-mean-squared error near 10⁻³ and the exact voxelisation at the threshold of 1/2.

## Decision

The human decided, on 2026-10-20 unless dated otherwise.

- **The grid.** The caller gives the voxel size h; the grid's origin is the world's unless
  the caller gives another, so that conversions of different inputs share a lattice. A
  voxel's value is taken at its centre, its index plus one half, in the mesh's world
  coordinates. Its metadata takes the mesh's unit, or the caller's when the mesh has none,
  and is an error when neither gives one.
- **Values** are signed distances in the mesh's unit, as `f32`, negative inside, clamped
  to ±N·h, N the band's half-width in voxels, 3 by default; inside tiles hold −N·h, the
  background +N·h. An inside voxel whose distance rounds to zero holds
  −`f32::MIN_POSITIVE` (2026-10-27: −0 is not found by `v < 0`, and two boxes sharing a
  face labelled as two parts).
- **Leaves.** A leaf-sized cell overlapping a triangle's box grown by N·h is a candidate
  when its centre lies within (N + 4√3)·h of the triangle, 4√3·h the distance from a cell's
  centre to its corners, and stays a leaf when one of its voxels' values lies within the
  band (2026-10-27, as the code had it; ARCHITECTURE.md §5.1). Regions holding no leaf are
  classified from the largest down, root region, upper node, lower node, by one winding
  number at the region's centre; an inside region becomes one tile at its level.
- **Distance** is exact, to the nearest triangle, through a tree of axis-aligned boxes
  split at the median, walked with an explicit stack. Above a threshold of thinness, the
  normal's length against ε of the edges' product measured at the first corner, the
  face's nearest point is `p` projected on the triangle's plane; below it, the edges'
  (2026-11-02: barycentric weights, ratios of |n|², lost ε over the square of the
  triangle's sine, up to 0.13 of its size on thin triangles against points worked in
  rationals). The edges and `p` are divided by their largest component first, so that no
  product of four lengths under- or overflows. Turning the triangle so that its largest
  angle came first was tried and taken back on 2026-11-03: its code and tests cost more
  than it bought, which lay beyond what `on_triangle` promises for a triangle thinner than
  √ε of its size, a point within its width (ARCHITECTURE.md §5.1).
- **Sign.** Inside where the winding number is 1/2 or more, by Barill et al.'s
  approximation with β = 2 to second order, or by the exact sum when the caller asks;
  `Converted::accuracy` records which, and Hermite data and the report follow it, as they
  follow `Converted::sign` (2026-10-27). A point at distance exactly 0 is inside, whichever
  sign is asked for, as Hermite data takes it (2026-10-27: the winding number turned on
  the sign of a rounded zero, and the parity count's sign there split overlapping parts
  and put a box's lower faces inside and its upper ones outside).
- **A sign without orientation** (2026-10-26, B-016). `spikes/sign/` signed broken meshes
  by six methods against the intended mesh's exact winding number: none held on every
  defect. The winding number fails on turned faces; a flood from outside leaks through a
  hole and fills cavities; ray stabbing (Nooruddin and Turk, 2003, *Simplification and
  Repair of Polygonal Models Using Volumetric Techniques*, IEEE TVCG 9(2), §3.2) fills
  cavities; parity counting along lines in three axis directions with a majority vote, a
  line with an odd count not voting and a tie outside (§3.1), held on turned faces, holes
  and cavities, failing where parts pass into each other or walls are doubled. The parity
  count is offered beside the winding number, which stays the default; the others are
  not. Conversion and Hermite data take the same choice. A line exactly on an edge or a
  corner counts once by an edge function of exactly 0 taking the sign it has with the line
  moved by (ε, ε²), each product's sign exact, in an edge test of the parity count's own;
  a fixed offset of the lines, the other candidate, signed the moved point and missed 20
  voxels nearest each sphere.
- **Placement.** `colino::bvh`, `colino::distance`, `colino::winding` and
  `colino::convert` hold it; leaves are filled in parallel through brodo's leaf-parallel
  update, each voxel on its own, so that the bytes do not depend on the thread count.

## Consequences

- Memory follows the band, plus one tile per inside region.
- An open mesh's inside is not defined beyond the band: across a hole a region of up to
  4096³ voxels takes its centre's sign. The report counts its open edges; refining regions
  whose corners disagree, which would add leaves and time to every conversion, was set
  aside (2026-10-27). Within the sag of a missing cap, a point whose axis lines pass through
  the hole is outside by parity.
- The winding number holds for a mesh between 10⁻⁷⁵ and 10⁷⁵ in size by the approximation
  (2026-12-03, the amendment below; 10⁻⁴⁵ and 10⁶⁰ before it), 10⁻¹⁰⁰ and 10¹⁰⁰ by the exact
  sum (2026-10-27, a sphere at every fifth power of ten).
  The range is stated, not enforced nor widened by scaling, which would change the bits of
  every result.
- A distance is within the rounding of the coordinates over the sine of the triangle's
  sharpest angle, below √ε of its size near the threshold.

## Amendment: the far-field term contracted once per node

- **Date**: 2026-12-03

`spikes/farfield/` (B-028, issue 27, `spikes/farfield/REPORT.md`) contracted each node's
first and second moments once, when the tree is built, into a trace, a quadratic form of
six coefficients, a vector and a cubic form of ten, so that a far node's expansion at a
point is a few products rather than 27 terms with their Kronecker deltas rebuilt; the sum
is Barill et al.'s, term by term, rounded otherwise. Against colino at 6605e68, A, B, B, A
in one process: conversions of spheres of 8 192 and 131 072 triangles 47 % and 41 % faster
and the holed sphere 42 %, a slab of twelve triangles 6 % and a cylinder of slivers 3 %;
the winding numbers within 1.1e-15 of each other over 41 million points; on eight cases,
closed, open, turned in and of slivers, every leaf, tile and voxel the same by bits, and
the same between one thread and ten. A sign flips only where a voxel's centre lies within
rounding of the surface w = 1/2: on an open hemisphere's axis, a band of 127 `f64` 7.0e-15
wide, met by no voxel of any case.

A first form along the offset itself, with the distance's seventh power, was 38 to 45 %
faster with no byte changed, but gave NaN from a mesh of 10⁴⁵, inside the range of sizes
this ADR states; it was not taken.

The owner decided, on 2026-12-03, to take the contracted term, a sign that may flip within
rounding of 1/2 accepted:

- **The expansion** holds the contracted forms only, and is taken along the unit direction
  to the node's centre, so that no power of the distance above the fourth is formed. The
  approximation then holds for a mesh between 10⁻⁷⁵ and 10⁷⁵ in size, measured as before
  (`spikes/farfield/`, `range`), where it held between 10⁻⁴⁵ and 10⁶⁰.
- **The bytes** a conversion by the approximate winding number writes stay the same for a
  given binary whatever the thread count; between colino before and after this amendment,
  they may differ where a voxel's centre lies within rounding of w = 1/2, as the order of
  any sum in `f64` would make them.
- **A test** holds the contracted expansion to the 27-term sum within the rounding of its
  largest term, and the approximation to its range of sizes.

## Amendment: the tree cut by surface area, in 2.0.0

- **Date**: 2026-12-03

`spikes/sah/` (B-030, issue 29, `spikes/sah/REPORT.md`) cut the tree's nodes where the
surface area heuristic puts them (Goldsmith and Salmon, 1987; MacDonald and Booth, 1990),
binned by 16 along each axis (Wald, 2007), against the median along the longest side, on
five meshes of Thingi10K (Zhou and Jacobson, 2016), two cylinders of slivers and a sphere
of well-shaped triangles, A, B, B, A in one process. Conversions by winding number were
36 to 51 % faster on the real meshes and 10 to 18 % on the cylinders, every run of B
faster than every run of A, and the same on the sphere; nearest triangles were found up to
86 % faster; building the tree was 50 to 73 % slower, at most 77 ms more. Nearest
triangles, conversions by parity and each conversion between one thread and ten were the
same. Closed meshes and one open mesh wrote the same bytes; on the two open meshes whose
winding number comes near 1/2, 26 and 168 signs changed, and on one 27 % of its Hermite
bytes.

The owner decided, on 2026-12-03, to take the cut by surface area in 2.0.0, not in P14:

- **No promise moves**: ARCHITECTURE.md §5.1 states the sign by the far-field
  approximation's winding number, not the tree it sums over; a sign that changes lies where
  that approximation's error, up to 1.6e-2 on the spike's cases, already reaches 1/2. P14
  alone promises that no written byte change, so the cut waits for it to close. It lands
  in 2.0.0, the version after P14, so that the bytes that may change are named in one
  CHANGELOG.md section with that version's other changes, rather than in a release of its
  own.
- **Building the tree** is part of each conversion, which is faster on every mesh of thin
  triangles; the spike's condition on building alone is not met and stays as written.

## Amendment: a triangle with no area holds no surface (2026-12-16)

A point at distance exactly 0 from the mesh is inside whichever sign is asked for. That
distance was taken to every triangle, those with no area among them, which bound nothing:
a point on a stray degenerate triangle in empty space was signed inside. Only a triangle
with area makes a point on the mesh now, in the conversion and in Hermite data alike
(ADR-0030's amendment of the same date), by the owner's choice in the session. The
distance stored is unchanged; its sign changes for a point on such a triangle alone, in
3.0.0.

The candidate cells, gathered per triangle and joined once all were found, held a cell
once for each triangle near it, so that what a conversion held grew with the triangles
times the band's cells around each. Each thread now keeps each cell once as it goes, and
the threads' sets are joined; the cells, and so the bytes, are those they were.
