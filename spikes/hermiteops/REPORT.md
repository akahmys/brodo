# Spike: Hermite data through pentola's operations (B-034)

Run at `89382f9`, against `11151d2`: `git worktree add <dir> 89382f9` gives back its code
as it ran (PLANNING.md §3).

Measured on 2026-12-25 with rustc 1.98.1 on an Apple M5 of 32 GB, against the crates at
`11151d2`. Reproduce from the repository's root, in about a minute, at rest:

```bash
spikes/hermiteops/run.sh out/spike/hermiteops > spikes/hermiteops/output.txt
```

The accuracy modes do not depend on load and gave the same tables on two runs. The times
followed them by five seconds in one process, nothing else started beside it; they compare
methods in one run and are not baselines. Lengths are in voxels.

## Question

ROADMAP.md §3, B-034: how do Hermite data, each crossing's point and normal, follow a shape
through pentola's offsets, Booleans and shells, so that Dual Contouring of the result keeps
its sharp edges: which crossings an operation keeps, moves or makes, how near Dual
Contouring of the same shape made directly the result comes, and at what cost beside the
SDF alone?

## Method

`src/shapes.rs` holds solids in closed form (prisms, cylinders, spheres, their offsets,
shells and Booleans, hard, round and bevelled as pentola defines them), with each point's
face. An operand's SDF and set are the closed form's on the topology of colino's conversion.
Each operation's SDF is pentola's own; its set is made on that SDF's topology by the
methods of `src/ops.rs`:

- **combined** (hard Booleans): signs by the operation's logic; a crossing is an operand's
  own, of two on one edge the farther from the inside end for a union and the nearer
  otherwise, the normal of a solid taken away turned round. Groups of one name are one
  group, since a set names none twice (docs/formats.md §4.2).
- **blended** (round and bevel): as combined, but where both operands lie within the join's
  reach the blend's value is found from the distance to each operand's Dual Contouring mesh,
  the crossing by Newton's method on it, and the normal is the blend's gradient.
  **unblended** is combined, the blend not seen.
- **rebuilt** (offsets): as `pentola::rebuild` makes the surface between an opening's two
  offsets: every point searched, its side the mean of eight values, each crossing halved 24
  times taking the operand's side to be the offset's all along the edge, no group.
- **sided**: the same with each point's side from the operand's set, along an edge by its
  crossing, and the group of the nearest triangle.
- **newton**: sided, searching only the points the result's value leaves in doubt (within
  √3/2 of the surface), and each crossing by Newton's method held to a shrinking bracket.
- **kept** (shells): the operand's crossings as they are for the outer wall, the inner wall
  as newton's inward offset. **distance** finds both walls by distance.
- **values**: signs, crossings and normals from the result's SDF alone, interpolated.

Each is compared with **direct**, the set the result's closed form gives on the same
topology, edge by edge, and as meshes against the closed form: how far the mesh lies off
the surface (`off`), and how far the solid's true sharp edges lie from the mesh (`edge`).
**nets** is surface nets' mesh of the result's SDF, what a user has today. 114 cases, on
the axes and turned, walls and gaps 0.6 wide, chains of operations, faces on the lattice's
points and shared; random turned boxes, 100 pairs for each Boolean and join; meshes holed,
with faces turned, degenerate and doubled.

## Results: how near

The most over each method's cases, beside the direct set's own on the same cases:

| Method | Cases | off, most | direct | edge, most | direct | edge, mean | direct |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| combined | 25 | 0.469 | 0.469 | 0.929 | 0.929 | 0.0129 | 0.0129 |
| blended | 14 | 0.282 | 0.282 | 0.437 | 0.437 | 0.0044 | 0.0049 |
| unblended | 14 | 0.894 | 0.282 | 0.333 | 0.437 | 0.0032 | 0.0049 |
| offset by 0.4 and 2, rebuilt | 32 | 0.472 | 0.364 | 0.512 | 0.507 | 0.0069 | 0.0054 |
| offset by 0.4 and 2, sided | 32 | 0.472 | 0.364 | 0.512 | 0.507 | 0.0069 | 0.0054 |
| offset by 0.4 and 2, newton | 34 | 0.472 | 0.364 | 0.512 | 0.507 | 0.0065 | 0.0051 |
| offset by 0.1, rebuilt | 16 | 0.933 | 0.390 | 0.779 | 0.725 | 0.0339 | 0.0066 |
| offset by 0.1, sided | 16 | 0.432 | 0.390 | 0.725 | 0.725 | 0.0092 | 0.0066 |
| offset by 0.1, newton | 16 | 0.432 | 0.390 | 0.725 | 0.725 | 0.0089 | 0.0066 |
| shell, kept | 16 | 0.368 | 0.368 | 0.668 | 0.669 | 0.0252 | 0.0252 |
| shell, distance | 16 | 0.408 | 0.368 | 0.668 | 0.669 | 0.0263 | 0.0252 |
| chain | 8 | 0.338 | 0.338 | 0.333 | 0.333 | 0.0119 | 0.0121 |
| values | 113 | 0.519 | 0.469 | 24.569 | 0.889 | 0.9908 | 0.0092 |
| nets | 113 | 0.557 | 0.469 | 15.712 | 0.929 | 0.5252 | 0.0110 |

No mesh had triangles that cross but one direct one, below. The largest `edge` of values
and nets are walls thinner than a voxel that they lose.

- **Hard Booleans** come out as the direct set: over 100 random pairs every sign agreed, and
  48 of a union's 279 162 crossings lay more than 0.01 from the direct one, none of an
  intersection's. Those are edges the result crosses more than once, where which crossing
  is held is a choice.
- **Blends** need the distance: unblended leaves the join sharp, 0.894 off.
- **Offsets** differ from the direct set by what Dual Contouring's mesh of the operand
  does, from which the SDF is measured too. On curved surfaces crossings lie up to a few
  tenths apart along edges grazing the surface.
- **Shells**: keeping the outer crossings is nearer than finding them again by distance.
- **Chains** of up to three operations gather no error.
- **values** is no way: it holds no edge better than surface nets.

**Faces shared on the lattice's points.** A box less one flush with its face, both on
lattice points, is the one case apart: combined holds 594 points outside that the closed
form, a point on the surface counting as inside, holds inside, all at depth 0. The direct
set thereby keeps a skin of no thickness, its mesh with 992 crossing pairs; combined has
none, nor has the SDF. The case's `edge`, 4.5552, is of the skin's edges.

**Badly made meshes.** Every set of a holed, turned, degenerate or doubled mesh through nine
operations was accepted by brodo's check, and so with a band of one voxel, where the blends
are refused for their reach as the SDF's are. At most 8 of 35 801 points looked at lay apart
from the SDF's side, for a holed mesh by parity.

**Groups** follow, wrong only at crossings that lie apart as above.

**Defects.** Put in on purpose, the crossing not turned is refused by brodo's check
(`NormalInward`), the wrong one of two crossings and the group dropped each show in the
random Booleans' table, crossings apart or groups differing from tens to thousands.

## Results: a defect in openings and closings as they are

`rebuilt` takes the operand's side to be the offset's all along an edge. Where the offset is
small beside a voxel, halving then lands on the operand's other side. `pentola::offset::opening`
itself, given Hermite data, of a box on the axes:

| Radius | off, most | off, mean | newton between, most |
| ---: | ---: | ---: | ---: |
| 0.05 | 0.8800 | 0.36982 | 0.0000 |
| 0.1 | 0.9300 | 0.12461 | 0.0000 |
| 0.15 | 0.9800 | 0.12579 | 0.0000 |
| 0.2 | 0.0000 | 0.00000 | 0.0000 |

(values within a voxel of the surface against the closed form's). Turned, it is off by
0.4907 at 0.2 against newton's 0.3659, and equal to it from 0.25. The code is the same in
3.0.0, read, not run.

Measured after the run, when the operations were written (2026-12-25): a box, an L-shaped
prism, a rod and a ball, on the axes and turned, each opened and closed by the public
functions at `89382f9` and by those put in their place, value by value, 16 cases a radius:

| Radius | Values' difference, most | in | Cases above 1e-6 |
| ---: | ---: | :--- | ---: |
| 0.1 | 1.24 | the L, closed | 16 |
| 0.2 | 1.06 | the L turned, closed | 12 |
| 0.3 | 0.432 | the rod turned, closed | 2 |
| 0.5, 1 and 2 | 2.38e-07 | the rod turned, opened | 0 |

So closings are wrong as openings are, and the range goes on to about 0.3, not a quarter.

## Results: cost

A sphere of radius 50, 131 072 triangles, and a rod of radius 10 of 32 768 slivers and
caps' fans, each joined with another solid, offset and hollowed; medians of nine:

| Load | Operation | SDF alone | Method | Set | of it brodo's check |
| :--- | :--- | ---: | :--- | ---: | ---: |
| sphere | union, hard | 1.08 ms | combined | 28.48 ms | 26.70 ms |
| sphere | union, round | 1.16 ms | blended | 34.99 ms | 26.65 ms |
| sphere | offset +4 | 204.36 ms | rebuilt | 246.10 ms | 17.71 ms |
| sphere | offset +4 | 204.36 ms | sided | 236.46 ms | 16.46 ms |
| sphere | offset +4 | 204.36 ms | newton | 60.66 ms | 16.45 ms |
| sphere | shell 4 | 208.13 ms | kept | 56.12 ms | 17.36 ms |
| sphere | shell 4 | 208.13 ms | distance | 66.34 ms | 16.33 ms |
| rod | union, hard | 0.10 ms | combined | 1.10 ms | 0.91 ms |
| rod | union, round | 0.11 ms | blended | 1.93 ms | 0.90 ms |
| rod | offset +4 | 6.22 ms | rebuilt | 12.74 ms | 1.61 ms |
| rod | offset +4 | 6.22 ms | newton | 3.82 ms | 1.61 ms |
| rod | shell 4 | 5.79 ms | kept | 1.76 ms | 0.86 ms |

- A hard Boolean's set is 26 times its SDF, of which 94 % is `Hermite::new` checking the
  whole set; making it takes 1.8 ms.
- A blend needs both operands' surfaces to search, 98.22 ms for a sphere, not in its line.
  An offset and a shell make theirs already, so that the set adds 24 % to 30 % on the
  sphere, 24 % to 61 % on the rod.
- newton makes 217 388 searches where rebuilt makes 1 963 400.
- The set holds 3.2 MiB beside a union's SDF of 4.1 MiB. Made after the SDF, it raises the
  most memory held from 8.7 to 10.5 MiB for a union, not at all for an offset (23.5 MiB)
  and from 22.4 to 25.6 MiB for a shell.

## Conclusion

Hermite data can follow every operation as near as Dual Contouring of the shape made
directly comes: a hard Boolean keeps crossings of its operands, a blend makes those within
its reach, an offset makes all of them from the distance it is measured by, and a shell
keeps the outer wall's and makes the inner's. The methods to weigh are combined, blended,
newton and kept. What the API is, whether blends are in it, and what is done about small
openings are the owner's, in the ADR on B-034.

Not measured: operands whose SDF and set disagree, and voxel sizes other than 1.
