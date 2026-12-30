# ADR-0068: A finer grid is laid as levels of ordinary grids

- **Status**: Amended
- **Date**: 2026-12-30

## Context

A user asked how grids of several resolutions relate, and the owner expected a finer grid
to be asked for where a coarse one is not enough (B-035). Flow fields are the main use;
SDFs and Hermite data are the check that the way is general. `spikes/refine/REPORT.md`
measured three ways:

- **Levels of ordinary grids** met the criteria for reading across a level's edge and for
  changing the region, through the public API of 3.1.1.
- **One tree with leaves of several sizes** took up to 3.51 times the levels' leaves in a
  flow example, over the limit of 1.5, and was set aside.
- **One grid with tiles for the rest** needs nothing new and is quicker, but its error in
  the refined box was 1.296 to 4.224 times the finest grid's with 1/8 refined. It serves
  where the rest is uniform.

With 1/8 of a flow's domain refined, the levels took 0.250 of the finest grid's leaves at
h/2 and 0.153 at h/8, with the same error in the box. For shapes, leaves and bytes met the
criterion of 1/3 from h/4 on, and not at h/2.

## Decision

The owner was shown the design below on 2026-12-30, and the same day had it implemented:

- **A set of levels is ordinary grids**, each half the voxel size of the one above, corners
  aligned: voxel v covers voxels 2v to 2v + 1 of the next level along each axis. A coarse
  leaf stays under the finer ones and has a mask of its refined octants, 4³ voxels each,
  what one finer leaf covers. The tree, the topology and a grid's own bytes do not change.
- **The mask is what says a place is refined**, not the finer leaf: an SDF's or a Hermite
  set's finer level holds no leaf far from the surface, and Hermite data hold leaves past
  the region's upper sides. A user can ask whether every marked octant holds its leaf and
  no leaf lies elsewhere, as a flow field's do.
- **Levels may lie side by side more than one step apart**, and a user can ask whether they
  do.
- **`brodo` gives the faces between levels**, each fine face once, and one change of every
  level at once with a remap for each. Interpolation, averaging and fluxes stay the user's.
- **In a cache file a set is its grids and one entry of bytes holding the masks**, under
  keys beginning `brodo.levels.` and with a version of its own (docs/formats.md §11). A
  reader checks the set whole, and is fuzzed.
- **Hermite data**: a refined level's set is checked by a rule for levels; a set alone keeps
  its rule and bytes.
- **`pentola`** contours across levels by Dual Contouring, a coarse cell's vertex placed by
  its own edges' crossings, and by the finer ones only where it has none. It promises a
  closed surface; not a manifold or one free of folds, nor the nearness of a slit under a
  voxel where it leaves the region.
- **`colino`** converts a region alone, giving the bits of the whole converted and cut to
  the region, the SDF and the Hermite data sharing one tree of the mesh.
- **Signs read from a coarser level** are promised for closed, consistently oriented meshes
  and for Booleans, read by the nearest voxel, or trilinearly with a band of 3 or more; not
  for meshes with wide holes or faces turned over, nor for an offset made on each level
  alone, which goes wrong where a level is too coarse to see the shape.

It is built in that order, `brodo`'s part first; ARCHITECTURE.md states each part once it
is built.

Left open, and not implemented before an amendment decides it: how a voxel is read across
levels, its API and its cost over three levels or more, for which alone B-035 stays open
and its spike keeps its code; offsets of a set, by moving the finest level and carrying it
up; Booleans of sets whose regions differ; what converting a region promises when the mesh
is faulty outside it; and a limit on the number of levels, flows having been measured over
four and surfaces over three.

## Consequences

- Refinement pays where the region is small: at half a flow's domain the leaves are already
  0.625 of the finest grid's at h/2.
- A change of region costs by the whole grid, not by what changed: a change of nothing took
  4.979 ms of 5.370 ms.
- A level's edge where a field curves most is worse than no refinement, so where the region
  ends matters. That choice is the user's.
- For at most 1/8 of the leaves and a torus of 131072 triangles, a region converts in 0.199
  of the whole's time at h/2 with one tree, and 0.330 with two.
- ARCHITECTURE.md §1 gains levels of grids. Solvers, fluxes and interpolation stay outside
  it.

## Amendment: Hermite data's rule for levels

- **Date**: 2026-12-30

The decision left open what the rule for levels is. The spike had named two
things its own check let through: a leaf missing from a refined octant where a surface
passes, and two levels whose signs differ at a point both have. Either leaves a gap in a
surface followed from one level to the next, so the rule refuses both (docs/formats.md
§12.2).

- **A finer level is judged over the closed blocks of its refined octants**, their upper
  faces included. A point there in no leaf has the sign of the level above, found in the same
  way up to level 0. An edge out of the region whose end no leaf holds is not judged, since
  the set does not say its end's sign; level 0 keeps the rules of a set alone.
- **Two levels have one sign at a point both have.** Measured before it was made a rule, by a
  program not kept: 15 shapes at three places on the lattice, h, h/2 and h/4, by winding
  number and by parity. Of the 180 pairs of levels, `colino` refused 36, of a torus with a
  wide hole and a box without a side by both signs, and by the winding number of two meshes
  with faces turned over. In the other 144, no shared point of 30 402 880 differed, nor did
  any of 77 551 104 points that no finer leaf held from the level above. An offset made on
  each level alone, which this ADR does not promise, may be refused by the rule.
- **A leaf past the refined octants is not refined itself**: its signs outside the region are
  not judged, so nothing finer can be read from them. Levels of other fields may be so.
- **A type and keys of their own**, `HermiteLevels` and `brodo.hermite_levels.`, version 1. A
  reader of sets alone would find a finer level's part and refuse it, or, where its region
  happens to end in the open, take it for a whole. The set is a set of levels too, by its
  masks, so that other fields lie on the same levels.

## Amendment: a region converted alone

- **Date**: 2026-12-31

The decision left open the form in which `colino` gives a region. It is `region::Source`, a
mesh with its tree, from which the whole and any region are converted and their Hermite data
made:

- **A region is given by voxels, each naming its leaf**, and comes with the leaves past their
  upper sides, as the masks of the level above and §12.2 of docs/formats.md need them.
- **Its field does not claim the SDF convention**: it holds no tile, so its background says
  nothing of inside or outside.
- **The bits of the whole are promised for a closed mesh**, consistently oriented where the
  sign is the winding number's. By parity the orientation changes no sign. What a mesh with
  holes gives, or by the winding number one with faces turned over, stays open.
- **The functions of a whole mesh keep their results and their refusals**, `convert` and
  `hermite` each building a tree of its own; a user who wants one tree for both asks a
  `Source`.

Measured by a program not kept (2026-12-31, Apple M5, the slower of two processes), a region
of at most 1/8 of the leaves, distances and Hermite data, over the whole by `convert` and
`hermite`, with the tree's building and without it:

| Mesh, triangles | Voxel | share of the leaves | with the tree | the tree given |
| :--- | :--- | ---: | ---: | ---: |
| torus, 131072 | h | 0.0850 | 0.346 | 0.038 |
| | h/2 | 0.0909 | 0.226 | 0.060 |
| | h/4 | 0.1250 | 0.165 | 0.102 |
| torus, 1048352 | h/2 | 0.0909 | 0.391 | 0.024 |
| sliver rod, 4096 | h/2 | 0.0420 | 0.053 | 0.052 |

One tree for the whole's two calls took 0.637 to 1.006 of the time of two.
