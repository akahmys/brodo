# Spike: local refinement by levels of grids

Run at `d8a52848d860`: `git worktree add <dir> d8a52848d860` gives back its code as it ran
(PLANNING.md §3).

Measured on 2026-12-30 with rustc 1.98.1 on an Apple M5 of 32 GB, against the crates at
`3b8c6ea`. Reproduce from the repository's root, at rest, in about half an hour:

```bash
spikes/refine/run.sh out/spike/refine > out/spike/refine.txt
```

What does not depend on load runs first, at the same time. The times follow alone, on four
threads, one a performance core: each item once a round, in turn, from evicted caches, the
fastest of 25 rounds, in two processes one after the other. The two agreed within 5.7 % on
every item. The spike has six parts, the first five run the same day: gates A and B, question 2
and a count of way D; then question 1, a surface across levels; then question 4, what levels
are worth; then question 3, where signs stop holding, which has no times; then question 6, a
region converted alone, 9 rounds for the torus of question 4 and 5 for the others, the two
processes within 5.6 %. Question 5, a voxel read across levels, was run on 2026-12-31 against
the crates at `cb65652`, on one thread, 9 rounds; its two processes do not agree on every item,
which its results tell. With question 1 all of the first part that does not depend on load was
run again and came out the same; its times were not. Question 4's times have rounds and
processes of their own, 15 rounds for the flow and 5 for the shapes, the two processes within
10 % on every item.

## Question

ROADMAP.md §4, "grids of several resolutions": can a finer grid be laid where a coarse one is
not enough, with flow fields as the main use and SDFs and Hermite data as the check that the
way is general? **Way A** is levels of ordinary grids, each half the voxel size of the one
above, corners aligned, a fine leaf covering an octant (4³ voxels) of a coarse leaf that
stays under it. **Way D** is one tree whose leaves hold 8³, 16³, 32³ or 64³ values.

The owner approved these criteria on 2026-12-30, before the run:

- **Gate A**, reading across levels: a leaf away from a level's edge updates at most 5 %
  slower; each coarse face and the four fine faces on it are listed with none missing or
  twice; a textbook diffusion keeps its sum to rounding.
- **Gate B**, changing the region: leaves that stay keep their bits, whatever the thread
  count, and a change costs at most ten updates.
- **Question 2**, what a set of levels holds: every sign and crossing a surface across levels
  needs is given; a grid alone keeps its format and bytes; a broken set is refused at a cost
  that follows its leaves.
- **Question 1**, a surface across levels, by Dual Contouring of Hermite data: no open edge,
  and as many triangles each way at every edge; one level alone gives today's bits; the
  finest side is no farther off than the finest grid everywhere, the rest and the level's
  edge no farther than the coarse grid everywhere. Failing it narrows which shapes are
  served, and does not reject way A.
- **Question 3**, signs: a point no fine leaf holds, read from the level above, has the sign
  the finest grid everywhere gives it. None is wrong for a sound mesh or a hard Boolean; for a
  broken mesh, only where inside is not settled.
- **Question 4**, what levels are worth: with the refined part as accurate as the finest grid
  everywhere, and at most 1/8 of the domain or the surface refined, at most 1/3 of its leaves
  and of its bytes. Times, and way F, today's one grid with tiles for the rest, are compared
  without a criterion.
- **Question 6**, a region converted alone, by a trial in the spike: at most half the whole's
  time where the region holds at most 1/8 of the leaves, for about 100000 triangles and for
  slivers, and the bits of the whole cut to the region. Failing it, colino is left as it is.
- **Way D** is only counted, and set aside if a flow example takes over 1.5 times A's leaves.

## Method

`src/levels.rs` builds the levels with brodo's public API alone. Each leaf has a mask of its
refined octants; from it and the topologies are derived each leaf's class (plain, interface,
covered), its children and, for an interface leaf, what lies past its six faces. These links
are either tabulated or searched for at each use.

`src/flow.rs` diffuses a field by finite volumes, an explicit step of one length on every
level. The flux between levels goes through the fine faces, taken alike from either side, and
covered voxels hold the mean of the fine ones. **constant** takes a coarse voxel's own value;
**sloped** moves it along the face by its slope there.

Faces are compared with a list made voxel by voxel from the sets of leaves alone, over seven
regions of up to four levels: boxes, an L, a sphere's shell, scattered leaves, some at the
domain's wall. `src/shape.rs` cuts colino's Hermite data to a region, on a torus of 131072
triangles, two boxes with a slit of 0.6h, 0.7h and 1.7h, a turned box and a rod of 32768
slivers, over three regions each.

## Results: gate A, met

- **Faces**: all three lists agree in every region, 689792 fine faces in the largest, none
  twice, by table and by search. Taking the wrong layer of fine voxels is caught wherever
  there are levels.
- **Sum**: over 100 steps it drifts by at most 4.9e-15 of itself in `f64`, and 1.4e-8 in
  `f32`. Leaving out one fine face of four, or a wrong coefficient on one side, moves it by up
  to 1.6e-2 and 2.5e-2; in a region the field hardly reaches, by 1.7e-10, still far above
  rounding.
- **Speed**: the plain leaves among levels, over the same leaves as grids of their own:

| Leaves | plain | interface | first | second |
| ---: | ---: | ---: | ---: | ---: |
| 3000 | 1592 | 1280 | 1.033 | 1.027 |
| 24000 | 16464 | 5536 | 0.981 | 0.999 |

The first run divided each time by its own count of leaves instead, and at the small size was
over the criterion. This run gives 1.168 and 1.120 by that measure, over it too. It sets 1592
leaves against 3000, so that each pass's fixed cost weighs more on the fewer; the table's
measure, added after that run, has the same leaves on both sides. The plain kernel timed twice
agrees with itself (0.986 to 0.999 of itself), but the same work reached
through the levels' code ran at 0.921 to 0.946 of its time, so differences of a few per cent
between two pieces of code are not all the levels'.

- **An interface leaf** costs 8.238 to 9.598 plain ones. The spike's kernel asks at every
  voxel's every face what it meets, and was not tuned. A whole step takes 12.678 ms for 24000
  leaves, 2.935 times the plain kernel over all of them, and 0.136 times what the finest grid
  everywhere would, worked out from the plain kernel's time a leaf.
- **Table or search**: searching makes an interface leaf 1.040 to 1.059 times as slow. The
  table is built in 0.538 ms at the larger size. The kernel's slowness hides part of the
  difference.

**Accuracy**, the largest error against a Gaussian:

| Grid | constant | sloped |
| :--- | ---: | ---: |
| all coarse | 4.15e-4 | |
| all fine | 1.06e-4 | |
| fine round the centre | 1.35e-4 | 1.53e-4 |
| a level's edge through the centre | 3.57e-3 | 8.91e-4 |

A level's edge where the field curves most is worse than no refinement, by either flux. The
sloped one shows that what a better flux needs, the coarse voxel's neighbours, is within reach;
which flux to use is the solver's (AGENTS.md S4).

## Results: gate B, met

A region moved by one finest leaf after every 5 steps, 12 times:

- 23520 leaves stayed, each with its bits, 1152 were made and 1152 removed. The result is the
  same bits on 1, 2, 3, 7 and 10 threads. The sum drifts by 1.7e-15, and by nearly all of itself
  (`-9.7e-1`) when covered voxels are zeroed before a change, so that the averaging is needed.
- A field left on the levels before a change is refused by brodo as it is (`StaleField`).

| Leaves | changed | leaves chosen | change made | in steps | in plain kernel passes |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 3000 | 300 | 0.697 ms | 0.829 ms | 0.646 | 2.666 |
| 24000 | 1200 | 7.437 ms | 5.370 ms | 1.010 | 2.965 |

The spike's step is slow, which flatters the ratio in steps; against passes of the plain
kernel the change is still under a third of the criterion. **A change of nothing takes 4.979
ms of the 5.370 ms**: the cost follows the whole grid, not what changed, since each level's
topology is copied, committed and remapped whole. Several fields were not timed.

## Results: question 2, met in part

- **Marks alone are not enough for Hermite data.** Points and edges in a region's upper faces
  belong to the leaves past them. Cutting to the marked octants loses crossings in all 18
  cases, 1755 of 15817 in the worst, and gives up to 753 signs wrong.
- **Marks and the leaves past the upper sides give everything**: no sign wrong and none lost
  in all 18. It takes 118 leaves for the torus's slab in place of 88, and 627 in place of 286
  for scattered octants, of 704 in all.
- **Today's Hermite set refuses every such cut**, with those leaves or without, since outside
  the region its background says "outside". So refined Hermite data needs a rule of its own.
- **Files**: grids and an entry of bytes for each level's marks are written, read and thawed by
  brodo as it is, each grid's part the bytes it has alone. The marks are 5816 bytes of
  11953760 bytes.
- **The check** refuses all twelve ways a set was broken, and Hermite cuts with their marks
  cleared. It takes 0.139 ms for 24000 leaves, 0.087 of the file's reading, and grows more
  slowly than the leaves. Whether levels jump by more than one is told apart from it, for a
  user to ask.

Not covered by the check: that a leaf missing from a marked octant holds no surface, and that
both levels' signs agree at the points they share. It was not fuzzed.

## Results: way D, set aside

Leaves in 8³ values, neighbours held to steps of one level in both ways:

| Flow example | D/A, h/2 | h/4 | h/8 | D/A bytes, h/8 |
| :--- | ---: | ---: | ---: | ---: |
| a box on the leaves | 0.96 | 0.96 | 1.01 | 0.92 |
| the same box off them by 4 | 1.12 | 1.37 | 1.54 | 1.40 |
| boxes in boxes | 0.94 | 0.92 | 0.91 | 0.83 |
| a ball | 1.06 | 1.48 | 1.89 | 1.72 |
| 8 voxels of each level round a sphere | 1.06 | 1.87 | 3.51 | 3.14 |
| that and a wake | 1.03 | 1.70 | 3.12 | 2.78 |

On the whole surface of a shape at h/8 it is 3.31 for the torus and 4.39 for the sliver rod.
D takes less only where a region's faces lie on coarse leaves. By the criterion it is out,
though at h/2 alone it is within 1.12 of A in every flow example. D's values are counted,
512 of `f32` a leaf, not built; A's bytes are the allocator's.

## Results: question 1, met but for slits under a voxel

`src/surface.rs` follows the rule for octrees of Ju, Losasso, Schaefer and Warren, "Dual
Contouring of Hermite Data" (2002), §3.2: a polygon for each crossed edge that contains no
finer cell's edge, joining the cells round it, three where a coarse cell takes two of the four
places. A cell's vertex and the mesh's repair are pentola's code, copied, the repair taught
triangles. The data are the marks and the leaves past the upper sides, as question 2 found.

Eight shapes: the torus, the three slits, the turned box, a box on the lattice's planes, a rod
of 4096 triangles, most of them slivers, and the torus with a hole. Three regions: a slab, a
quarter, and about three quarters of the octants in no pattern. Three ways to lay levels: h
and h/2; h directly beside h/4; and h, h/2, h/4 in steps of one. The surface crosses a level's
edge in a coarse cell's face, and along edges with one, two and three quarters coarse.

- **Closed**: in all 72 cases, no open edge and none unbalanced, before the repair; the repair
  keeps the balance. Steps of two levels close as well as steps of one.
- **One level alone** gives pentola's mesh in all 24 cases, bit by bit, repaired or not.
- **Defects put in are caught**: leaving out the leaves past the upper sides opens 172 edges
  or more, and keeping a coarse edge beside its finer halves 104 or more. A coarse cell none of
  whose own twelve edges is crossed, left without a vertex, opens 156 or more on the slit of
  0.7h; the torus has no such cell.

**What places a coarse cell's vertex beside finer ones** was tried in two ways. By all the
crossings in use on it, finer ones included, the torus with h beside h/4 lies up to 0.0374h off
against 0.0339h for the coarse grid everywhere. By its own twelve edges' crossings, and the
finer ones only where it has none, no shape is farther off than the criterion allows but the
two thin slits. The coarse crossings under fine leaves are kept, so the second costs no data.

| Off the input, own crossings, worst case | finest side | allowed | rest | allowed |
| :--- | ---: | ---: | ---: | ---: |
| torus, h and h/2 | 0.0106 | 0.0106 | 0.0339 | 0.0339 |
| torus, h beside h/4 | 0.0036 | 0.0036 | 0.0339 | 0.0339 |
| sliver rod, h beside h/4 | 0.0018 | 0.0018 | 0.0247 | 0.0247 |
| slit of 0.6h | 0.0000 | 0.0000 | **0.3000** | 0.2000 |
| slit of 0.7h | 0.0000 | 0.0000 | **0.3500** | 0.2333 |

The slits of 1.7h and both boxes are at 0.0000 throughout. **The slits under a voxel fail**, in
every region: a coarse cell at the region's edge holds both walls and has one vertex, which
falls midway, half the slit's width off each. The coarse grid everywhere does not see most of
the slit of 0.6h and leaves input up to 9.4000h from the mesh; with a region it is at most
4.7713h.
So the mesh as a whole is nearer, and only the cells where the slit ends are worse. One vertex
for each sheet of a cell (Schaefer, Ju and Warren, "Manifold Dual Contouring"), or a region
grown until no such cell is left, may mend it; neither was tried.

Input nearer than a voxel of h to anything coarser was counted with the rest, not the finest
side. That margin was set after a first run, in which triangles at the level's edge put the
input just inside it over the finest side's criterion.

**What closing does not give:**

- **A manifold.** Levels add edges shared by more than two triangles: 3 at most on the turned
  box, which has none on one level, and 70 on the rod against at most 30. In one case of the
  slit of 1.7h five vertices have more than one fan of triangles.
- **A mesh free of folds**, counted with a cell's own crossings. The repair leaves none on the
  turned box on one level. In steps of one it leaves at most 6 bad vertices, and with h beside
  h/4 up to 78. On the slit of 1.7h one case in steps of one leaves 68, against 6 on one level.

So h may lie beside h/4 without a gap, but steps of one level make a better mesh on the turned
box. Today's rule, that a set may jump and a user can ask whether it does, still serves.

## Results: question 3, met for sound meshes and Booleans, not for faces turned over

`src/signs.rs` reads SDFs of a whole shape on h and h/2, or h, h/2 and h/4. Where no fine leaf
is, it reads the nearest level above that has a leaf, by the nearest voxel or trilinearly, and
compares every such point with the finest grid's tile or background there. N is the band's
half-width in voxels of each level.

- **Sound meshes**: none wrong. Nine shapes, among them the slits, a plate 0.3h thick, a hollow
  box and slivers, each at three places on the lattice, N of 1, 2 and 3.
- **Booleans**, each level joined alone: none wrong, hard, round or bevelled, over three pairs
  and three operations, the round and the bevel as wide as the finest band allows.
- **Offsets, openings, closings and shells**, each level moved alone with no Hermite data:
  none wrong in 144 cases of shapes level 0 sees.
- **The check fires**: the level above read two voxels off gives 960 wrong by the nearest and
  1036 trilinearly.

**How near it comes to failing**, the least value read, in voxels of the level it is read from:

| | nearest, N = 1 | trilinear, N = 1 | trilinear, N = 3 |
| :--- | ---: | ---: | ---: |
| sound meshes | 0.750 | 0.126 | 1.080 |
| hard Booleans | 0.800 | 0.015 | 1.191 |
| offsets and the like | 0.560 | 0.024 | 0.972 |

So with a band of one voxel the trilinear reading holds in every case measured by next to
nothing; the nearest, or a band of 3, holds with room, and so does one of 2 for meshes and
Booleans, the offsets not having been tried with it.

**A shape one level misses breaks it once moved.** Level 0 samples at its voxels' centres, and
misses a slit of 0.6h or a plate of 0.3h that falls between them. As converted that does no
harm, since fine leaves lie all about it. Offset far enough, it leaves a region the finest grid
holds without a leaf and level 0 has on the other side. The plate is right at 2h and wrong at
4h with N = 1, right at 4h and wrong at 8h with N = 3; the slit widened by 4h is wrong with
N = 1. That is 8 cases of 64, up to 671744 points. A wider band puts it off and does not mend
it. Offsetting the finest level and carrying it up should; it was not tried.

**Broken meshes.** Inside is taken as not settled where the exact winding number is 0.25 or more
from an integer, fixed before the first run. Up to about 4000 of each case's wrong points were
looked at.

- No point is wrong with a small hole or a small patch turned over, triangles of no area,
  every wall doubled, a second wall 0.2h in, or two boxes through each other.
- With a wide hole, or a box without a side, signs differ only where inside is not settled.
- **With a wide patch or a side turned over some settled points differ**, which fails the
  criterion: 14 of 999 looked at on the torus, 795 of 3966 on the box. At every one of them it
  is the finest grid that disagrees with the winding number at the point, not the level above:
  a region of 8³ voxels without a leaf takes one sign, its centre's.
- By parity faces turned over do no harm, and 6 settled points of a wide hole's 3564 differ,
  again the finest grid's doing.

## Results: question 4, met for the flow, and for shapes from h/4 on

**The flow** is a diffusion whose exact answer is known: a broad Gaussian, and a narrow one on
its slope, in a domain of 8³ coarse leaves. A box round the narrow one is refined. All grids
of one finest level take the same steps. Way F keeps the box as leaves of the finest grid and
the rest as tiles of 8³ voxels, one value each, which today's API holds.

Everything over the finest grid everywhere, the levels with the sloped flux, times of the
first process:

| Finest, region | leaves | bytes | error in the box | a step, gate A's kernel | a step, quick |
| :--- | ---: | ---: | ---: | ---: | ---: |
| h/2, 1/64 | 0.141 | 0.146 | 1.000 | 0.497 | 0.243 |
| h/2, 1/8 | 0.250 | 0.260 | 1.000 | 1.480 | 0.430 |
| h/4, 1/64 | 0.038 | 0.040 | 1.000 | 0.261 | 0.076 |
| h/4, 1/8 | 0.171 | 0.177 | 1.000 | 0.964 | 0.274 |
| h/8, 1/64 | 0.022 | 0.023 | 1.000 | 0.130 | 0.037 |
| h/8, 1/8 | 0.153 | 0.157 | 1.000 | 0.556 | 0.210 |

- **The criterion is met** in all six. Past 1/8 it stops holding: at 1/4 of the domain the
  leaves are 0.375 at h/2 and 0.298 at h/8, at half of it 0.625 and 0.582.
- **Gate A's kernel hid the gain in time.** `quick` updates an interface leaf by the plain
  kernel and then puts right the faces between levels alone. It gives the same values within
  1e-12, asserted on every set to h/4, and with 1/8 refined it turns a step slower than the
  finest grid's into one of 0.430 of it. At half the domain it is still 0.821 at h/2.
- **Outside the box the levels do worse than the coarse grid everywhere**, by up to 8.714
  times with the sloped flux, at the levels' edge. With 1/64 refined that error is 5.32e-4 at
  h/4 and 5.20e-4 at h/8, above the 3.14e-4 and 7.94e-5 in the box: finer levels do not mend
  it, a wider region does, 5.16e-5 and 3.77e-5 with 1/8. The coarse grid everywhere has
  3.82e-3 in the box.
- **The flux matters more than the level**: with the constant one and 1/64 refined the error in
  the box is 6.963 to 33.028 times the finest grid's. Which flux to use is the solver's.
- **Way F** takes less time, 0.154 of the finest's at h/8 with 1/8 refined, and at h/8 with 1/64
  more bytes than the levels, 0.055 against 0.023, for its tiles. Its error in the box is 1.296
  to 4.224 times the finest grid's with 1/8 refined, and 36.073 to 231.736 with 1/64, worse
  than no refinement at all. It serves where the rest is uniform.

**The shapes** are Hermite data round a whole surface, refined in a slab; question 1 measured
how near they lie. The slab holds 0.1320 of the torus's surface, a little over the criterion's
1/8, and 0.0663 of the rod's.

| Finest | torus, leaves | bytes | sliver rod, leaves | bytes |
| :--- | ---: | ---: | ---: | ---: |
| h/2 | **0.452** | **0.546** | **0.465** | **0.684** |
| h/4 | 0.266 | 0.310 | 0.193 | 0.298 |
| h/8 | 0.202 | 0.227 | 0.129 | 0.143 |

- **At h/2 the criterion fails**, and could be met by a very small region only: a surface's
  coarse leaves, all kept, are already 200 of the finest's 704 on the torus.
- **From mesh to surface the levels are slower**, 1.155 to 1.303 times the finest grid's time,
  since colino converts no region alone and every level is converted whole, then cut. The
  contouring alone takes 0.231 to 0.366 of it. For shapes the time saved is question 6's;
  the levels of the rod were timed at h/2 only.

## Results: question 6, bits met, the time met from h/2 on

`src/part.rs` follows colino's steps for a region alone, over colino's public and hidden items,
with nothing in `crates/` changed: the mesh's tree, the candidate leaves the region holds, their
distances, signs and crossings. The leaves past the region's upper sides are made with it, and
count in its share.

**Bits: met.** SDF, corner signs and crossings are those of the whole converted by colino and
cut to the region, in all 60 cases compared: seven closed shapes by either sign and one with a
patch turned over by parity, over a slab, a quarter, scattered leaves and everywhere. One
thread gives the same. Five more cases, of open or turned over meshes, give nothing to compare,
since colino refuses Hermite data for the whole. Two things are needed for it:

- **The whole mesh's tree.** From the region's triangles alone 522 SDF values and 108 crossings
  of a torus differ, the winding number being of the whole mesh.
- **Signs past the region's leaves**, found on their own where the surface is near. Taken as
  outside, 2535 crossings differ.

**Time.** The region is a box on the surface holding at most 1/8 of the leaves, over the whole
converted by colino, SDF and Hermite data both, in the first process:

| Mesh, triangles | Voxel | share of the leaves | a tree for each, as today | one tree for both |
| :--- | :--- | ---: | ---: | ---: |
| torus, 131072 | h | 0.0850 | **0.572** | 0.308 |
| | h/2 | 0.0909 | 0.330 | 0.199 |
| | h/4 | 0.1078 | 0.187 | 0.140 |
| sliver rod, 4096 | h/2 | 0.0987 | 0.095 | 0.094 |
| torus, 1048352 | h/2 | 0.0909 | **0.674** | 0.354 |
| | h/4 | 0.1078 | 0.455 | 0.257 |

- **The criterion**, half the time at about 100000 triangles and for slivers, is met at h/2 and
  h/4, and not at h, a voxel no refined region would have here.
- **The tree is what a region does not save.** It takes 74.935 ms of the smaller torus's
  whole and 685.136 ms of the larger's, whatever the region, and colino builds it twice, for the
  SDF and again for the Hermite data. The larger torus is past the criterion's size, and shows
  where the gain ends: many triangles over few leaves.
- **One tree for both** meets it in every case. It would serve the whole too: over a whole that
  built one, the larger torus's region takes 0.521 at h/2.
- **The spike's steps are colino's in cost**: everywhere, they take 0.959 to 1.004 of its time.
- **Every level's data**, h whole and 1/8 of each finer level alone, takes 0.821 of the finest
  grid's time at h/2 on the torus, 0.492 at h/4, and 0.430 at h/2 on the rod; with one tree a
  level 0.690, 0.396 and 0.429. Question 4 had every level converted whole, at more than the
  finest grid's time. The contouring is not in these.

A region alone also sees nothing of the mesh's faults outside it, which the whole's conversion
refuses; what it should promise there was not measured.

## Results: question 5, answers met, the time met but at random

`src/read.rs` asks for a voxel of a level and is given a value and the level it came from. The
rule is docs/formats.md §12.1's: a voxel in no leaf of its level is read from the level above,
at half its coordinates rounded down, up to level 0, whose tile or background answers last. The
criteria were put to the owner before the run. The levels are two to five: a flow's, every mark
with its leaf, and a torus's of 131072 triangles and a sliver rod's of 4096, converted by
`colino::region`, with marks that have no leaf and leaves past the marks.

Four ways are compared, all over brodo's public API:

- **hand**: what a user writes today, a `ValueAccessor` a level and `coarser`;
- **reader**: it keeps the values of the leaf that answered for the 8³ voxels last asked for;
  they lie in one leaf, or in none, of every level above, so one answer serves them all;
- **light**: it keeps only which level answered. It was added after a first run had shown the
  reader slower than the hand at random, and is no part of what was put to the owner;
- **down**: from level 0 down the marks, to the finest leaf they lead to.

**Answers: met.** Hand, reader and light give the level and the value's bits found from plain
lists of leaves and tiles, with none wrong, in every scene and at both ends of the coordinates:
19132595 voxels asked for in each scene of five levels. Two flaws, not going up and forgetting
which level was asked for, are caught in every scene; rounding towards zero is caught wherever
coordinates are negative.

**Going down is another rule.** It agrees everywhere in the flow. In the shapes it differs in
283354 to 711642 voxels a scene, always by answering from another level: it stops at a mark
with no leaf, and never reaches a leaf past the marks.

**Time**, in the slower of two processes, over all scenes:

| Criterion | At most | reader | light |
| :--- | ---: | ---: | ---: |
| own leaves in order, over one `ValueAccessor` | 1.1 | 0.996 | **2.235** |
| answered k levels up, over k + 1 times its own leaf's | 1 | 0.827 | 0.808 |
| over the hand: own leaves in order | 1 | 0.356 | 0.788 |
| over the hand: a voxel's six neighbours | 1 | 0.604 | 0.930 |
| over the hand: by region | 1 | 0.353 | 0.784 |
| over the hand: single voxels at random | 1 | **1.312** | **1.222** |

- **At random the reader misses.** What it keeps is then of no use, and costs. The most is in
  the flow at two levels; in the shapes it takes 1.010 to 1.105 of the hand's time. The light
  one takes 0.965 to 1.083 there, and gives up most of the gain in order.
- **The levels cost little in order.** By region, at five levels in the torus, the reader takes
  1.68 ns a voxel answered by its own leaf and 1.76 ns answered four levels up; the hand takes
  4.91 and 11.48. At random they take 17.31 and 44.37 against 15.91 and 41.24.
- **A stencil** of a voxel's six neighbours takes the reader 1.549 to 1.627 times one accessor,
  which answers wrongly past the level's leaves.
- **Going down** is quicker than the reader only at random and far up, where the reader takes up
  to 2.803 times as long; in every other reading the reader takes at most 0.341 of its
  time.

**The two processes** differ by up to 14.2 %, over the 10 % allowed, on 11 items, all of the
reader in order: it takes about 1.5 or 1.75 ns a voxel in one process or another. Why was not
found. A first run, without the light one, showed the same. The ratios above are each within one
process, and every criterion is met or missed alike in both; a difference of 15 % in the
reader's times in order is not to be read from them.

A reader inside brodo would look its leaf up once where this one, over the public API, checks
the field's stamp at each new region; what that saves at random was not measured.

## Conclusion

Way A meets gates A and B through today's public API, and nothing measured asks for a change
to the tree, the topology or the cache profile. What it lacks is the relation between levels:
the marks, their check, the faces between levels, and a change of every level at once. For
Hermite data a rule is also needed for a set cut to a region, with the leaves past its upper
sides; with them a surface across levels closes, whatever the step between levels, and is as
near as its levels allow but where a slit under a voxel leaves the region.

Signs hold across levels for sound meshes, Booleans, and offsets of what every level sees, with
room where the reading is the nearest or the band is the default 3. An offset of what a level
is too coarse to see is not safe level by level, and a mesh with wide holes or faces turned
over is promised nothing.

For a flow, levels give the finest grid's accuracy where refined for a fraction of its leaves,
bytes and time, as long as the region is a small part of the domain, wide enough round what it
follows, and the solver's flux between levels is better than constant. For shapes they save
leaves and bytes from h/4 on, and time only once colino converts a region alone, which the
trial shows it can with the same bits: it gains most where the mesh's tree is built once, and
least for many triangles over few leaves. What the API is, and whether it is within
ARCHITECTURE.md §1, are the owner's.

A voxel is read across levels right by going up, and wrong by going down where marks and leaves
do not match. A reader that keeps its last leaf costs no more than one accessor in order and
about a third of what a user writes by hand, and is slower than it for single voxels at random.
Whether that is worth an item of the API is the owner's.

Not measured: a ghost layer gathered across levels, several fields, time steps differing by
level, a region that follows a moving feature against the finest grid, and a flux between levels
of second order.
