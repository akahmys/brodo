# Spike: farfield (B-028)

Run at `a9369086db2b`: `git worktree add <dir> a9369086db2b` gives back its code as it ran
(PLANNING.md §3).

Plan and pass conditions written on 2026-12-03, before any case was timed (PLANNING.md §3,
§5). Reproduce from the repository's root:

```bash
spikes/farfield/run.sh 5
```

## Question

**B-028** ([Issue 27](https://github.com/akahmys/brodo/issues/27)): colino's approximate
winding number takes a far node whole by its second-order expansion, `Expansion::at` in
`crates/colino/src/winding.rs`, which rebuilds a 27-term sum over its second moment, with
its Kronecker deltas, at every point. Contracted once per node, the same expansion is a
trace, a quadratic form of six coefficients, a vector and a cubic form of ten. Does that
pay in a conversion's time, and how many voxels' bytes does it change, since the sum is
rounded differently and a sign flips where the number lies within rounding of 1/2?

## Method

`colino-original` is colino's source at 6605e68, the commit before this answer, and
`colino-contracted` the same with `contracted.patch` alone applied, both made by `run.sh`
and built beside each other in one process. In the patch each node's expansion keeps only
the contracted forms, and `at` reads them along the unit direction u = r/d:

w = n·u / 4πd² + (tr F − 3 uᵀF u) / 4πd³ + ½ (15 S(u, u, u) − 3 v·u) / 4πd⁴,

with r the node's centre less the point, d = |r|, F the first moment, vₘ = Σⱼ (Sₘⱼⱼ + Sⱼₘⱼ
+ Sⱼⱼₘ), and S(u, u, u) the second moment's cubic form, each coefficient the sum of its index
triple's distinct permutations. Expanding the deltas of `at` gives the same sum term by
term; the two differ by rounding alone. The patch also adds the tests the change lands
with.

A first form, taken along r itself with d³, d⁵ and d⁷, was measured first and passed
every condition below as well, 38 to 45 % faster with no byte changed. It was not taken:
checking it afterwards against the range of sizes winding.rs states, 10⁻⁴⁵ to 10⁶⁰, found
d⁷ overflowing, the number NaN from 10⁴⁵ (`range`). Taken along u, the greatest power is
d⁴.

## Pass conditions

Written before measuring:

1. **Contraction**: on every case, `check`'s greatest difference is below 10⁻⁹.
2. **Bytes**: no voxel or tile differs on any case. A difference is recorded by case, and
   held against P14's rule that no byte of a written file change; the owner decides.
3. **Time**: on `sphere_r50` and `sphere_r100_131k`, B's slowest run is faster than A's
   fastest, and B's median at least 5 % below A's. Below that it does not pay, whatever
   the bytes.

## Measurements

2026-12-03, Apple M5, rustc 1.98.1, 4 threads (the performance cores) but for `same`,
load 2.9 to 4.6; `out/spike/farfield/`.

**Contraction** (condition 1), the greatest |w_A − w_B| over each lattice:

| Case | Points | Greatest difference | Nearest to 1/2 | Sides differing |
| :--- | ---: | ---: | ---: | ---: |
| `sphere_r50` | 1 331 000 | 8.9e-16 | 0.49 | 0 |
| `sphere_r100_131k` | 9 261 000 | 1.1e-15 | 0.49 | 0 |
| `slab_320` | 25 417 600 | 0 | 0.50 | 0 |
| `cylinder_slivers` | 729 000 | 4.4e-16 | 0.50 | 0 |
| `holed_r50` | 1 331 000 | 8.9e-16 | 8.3e-3 | 0 |
| `hemisphere_r50` | 1 331 000 | 6.7e-16 | 3.5e-3 | 0 |
| `tube_slivers` | 729 000 | 5.6e-17 | 7.0e-6 | 0 |
| `box_face_in` | 897 184 | 0 | 1.1e-6 | 0 |

Passed: the two differ by a few units of rounding, 1.1e-15 at most.

**Bytes** (condition 2): on all eight cases the same leaves (595 to 4 875), the same tiles
(0 to 6 305), the same background, and no voxel whose bits differ. Passed.

**Tie**: along the hemisphere's axis A's number crosses 1/2 at z = 0.3722027047977185; of
the 4001 `f64` about it, 127 lie on different sides of 1/2 for A and B, those from 126
units in the last place below the crossing to it, a band 7.0e-15 wide. A voxel's sign
flips only if its centre lies in such a band about the surface w = 1/2.

**Range**: A holds from 10⁻⁴⁵ to 10⁶⁰, as winding.rs states, inside 1.00098 or 0.99809 and
outside below 10⁻¹⁶; NaN at 10⁻⁵⁰, and outside 0.035 at 10⁶⁵. B holds from 10⁻⁸⁰ to 10⁷⁵,
inside 1.00098 but 1.00964 at 10⁻⁸⁰, and is NaN at 10⁸⁰ and 10⁻⁸⁵.

**Same way, any threads**: B's conversions on one thread and on ten give the same leaves,
tiles and voxels on all eight cases. Each point's number is summed in the tree's order on
one thread and each node contracted once from its own triangles, so the bytes do not
depend on the thread count, as with A.

**Time** (condition 3), five rounds of A, B, B, A, ms:

| Case | A, colino | B, contracted | Medians | B's slowest below A's fastest |
| :--- | ---: | ---: | ---: | :--- |
| `sphere_r50` | 430.9 to 437.1 | 228.7 to 273.3 | −46.9 % | yes |
| `sphere_r100_131k` | 2 639.3 to 2 693.0 | 1 580.3 to 1 640.3 | −40.5 % | yes |
| `slab_320` | 213.6 to 219.0 | 199.4 to 204.7 | −6.0 % | yes |
| `cylinder_slivers` | 11 847.7 to 12 010.7 | 11 478.2 to 11 598.3 | −3.0 % | yes |
| `holed_r50` | 401.3 to 410.3 | 229.5 to 235.9 | −42.2 % | yes |

Passed: on both spheres every B run is faster than every A run, by 40 to 47 %. Where the
far field is little of the work, the slab of twelve triangles and the cylinder whose time
lies elsewhere, the gain is 3 to 6 %.

## Result

All three conditions pass. Contracted once per node, the far-field term makes a
conversion by the winding number 40 to 47 % faster on spheres of 8 192 and 131 072
triangles and on the holed sphere, and no byte differed on any of the eight cases, closed
or open, slivers among them, nor between one thread and ten. The sums differ by rounding,
at most 1.1e-15 here, so a sign can flip where a voxel's centre lies within about that of
the surface w = 1/2: shown on the hemisphere's axis, a band of 127 `f64` 7.0e-15 wide, and
met by no voxel of any case. That no byte of any written file changes can therefore be
shown on cases, not promised for every mesh. Taken along the unit direction, the
approximation holds over a wider range of sizes, 10⁻⁸⁰ to 10⁷⁵ against 10⁻⁴⁵ to 10⁶⁰.

## Decision

The owner took the contracted term on 2026-12-03, a sign that may flip within rounding of
1/2 accepted (ADR-0027's amendment of 2026-12-03).
