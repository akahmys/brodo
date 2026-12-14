# Spike: sah (B-030)

Run at `e4f7641fbb2d`: `git worktree add <dir> e4f7641fbb2d` gives back its code as it ran
(PLANNING.md §3).

Plan and pass conditions written on 2026-12-03, before any case was timed (PLANNING.md §3,
§5). Reproduce from the repository's root, the meshes downloaded first as "Meshes" says:

```bash
spikes/sah/run.sh 5
```

## Question

**B-030** ([Issue 29](https://github.com/akahmys/brodo/issues/29)): colino's tree of boxes,
`Bvh::new` in `crates/colino/src/bvh.rs`, cuts each node at the median of its triangles'
centres along its box's longest side. Cut where the surface area heuristic puts it, do
queries run faster on meshes of thin triangles, as CAD meshes often are; and which bytes
near an open mesh's surface does it change, since the winding number's approximation sums
over the nodes the cut makes?

## Method

`colino-original` is colino's source at a936908, the commit before this answer, and
`colino-sah` the same with `sah.patch` alone applied, both made by `run.sh` and built
beside each other in one process. The patch changes only where a node is cut: along each
axis its triangles' centres go into 16 equal bins over their extent, and of the cuts
between bins leaving triangles on both sides, the one of least A(L)·|L| + A(R)·|R| is
taken, A a box's surface area, the first of equal costs by axis; where every axis has its
centres in one bin, the median as before. The triangles are then cut as before, those of
the least centres along the axis left, ties by number. A leaf holds at most four triangles
either way, and no walk changes.

### Meshes

Five meshes of Thingi10K (Zhou and Jacobson, 2016), from its Hugging Face mirror
`Thingi10K/Thingi10K`, `raw_meshes/<id>.stl`, chosen from `metadata/geometry_data.csv` and
`input_summary.csv` among those whose licence is "Public Domain" or "Creative Commons -
Public Domain Dedication", between 5 000 and 400 000 faces, by their triangles' aspect
ratios, closed and open. They are downloaded to `out/spike/sah/meshes/`, which git ignores,
and not committed; each file's SHA-256 matched the mirror's LFS object id (2026-12-03).

| Case | File | Licence | SHA-256 |
| :--- | :--- | :--- | :--- |
| `gears_70564` | 70564.stl | Public Domain | `d52463f8…63ef7f` |
| `whistle_123787` | 123787.stl | Public Domain | `c4154f93…0e36d1` |
| `bust_1716274` | 1716274.stl | Public Domain | `cbd7d90c…62e8f0` |
| `shell_41909` | 41909.stl | Public Domain | `1645a780…0ed0dc` |
| `cover_41940` | 41940.stl | Public Domain | `e7e7be6a…00be1f` |

Beside them, two synthetic meshes of slivers, spikes/farfield/'s cylinder of 4 096
segments, capped and not, and its sphere of 131 072 well-shaped triangles as the control.
Every case is converted with 192 voxels along its longest side, β = 2, band 3.

## Pass conditions

Written before measuring:

1. **What may not change**: the nearest triangle to each of 2²⁰ points about each mesh
   (asserted), and every conversion by parity, are the same for A and B, since neither
   depends on the tree's shape; and B's conversions are the same on one thread and on ten.
2. **Bytes**: every voxel, tile and Hermite byte that differs between A and B, by winding
   number, is counted by case and held against P14's rule that no byte of a written file
   change; the owner decides.
3. **Time**: the conversion by winding number, the default, pays if on each of the three
   closed meshes of thin triangles (`gears_70564`, `whistle_123787`, `cylinder_slivers`)
   B's slowest run is faster than A's fastest and B's median at least 5 % below A's, and no
   work's median on any case, the control and building the tree among them, is more than
   5 % above A's.

## Measurements

Apple M5, rustc 1.98.1, brodo a936908, 2026-12-03, load 4.65 3.61 3.96 at the start;
`out/spike/sah/`. Five rounds of A, B, B, A: ten runs of each.

| Case | Triangles | Median aspect | Closed |
| :--- | ---: | ---: | :--- |
| gears_70564 | 9 956 | 8.84 | yes |
| whistle_123787 | 13 098 | 42 | yes |
| bust_1716274 | 201 842 | 2.57 | yes |
| shell_41909 | 61 250 | 5.4 | no |
| cover_41940 | 43 956 | 5.14 | no |
| cylinder_slivers | 16 384 | 652 | yes |
| tube_slivers | 8 192 | 1 304 | no |
| sphere_r100_131k | 131 072 | 1.64 | yes |

B's median against A's, and whether B's slowest run beat A's fastest (✓):

| Case | build | nearest | convert_winding | convert_parity | hermite |
| :--- | ---: | ---: | ---: | ---: | ---: |
| gears_70564 | +49.9 % | −66.6 % ✓ | −48.2 % ✓ | −49.6 % ✓ | −47.2 % ✓ |
| whistle_123787 | +73.1 % | −86.3 % ✓ | −40.1 % ✓ | −65.2 % ✓ | −36.8 % ✓ |
| bust_1716274 | +60.5 % | −70.9 % ✓ | −39.0 % ✓ | −20.5 % ✓ | −40.5 % ✓ |
| shell_41909 | +65.2 % | −35.8 % ✓ | −36.4 % ✓ | −18.3 % ✓ | −41.5 % ✓ |
| cover_41940 | +64.7 % | −58.2 % ✓ | −51.4 % ✓ | −57.2 % ✓ | −49.9 % ✓ |
| cylinder_slivers | +62.9 % | +2.3 % | −10.3 % ✓ | −3.7 % | −10.4 % ✓ |
| tube_slivers | +71.2 % | −30.3 % ✓ | −17.8 % ✓ | −25.4 % ✓ | refused by both |
| sphere_r100_131k | +55.4 % | −12.9 % ✓ | −1.4 % ✓ | +0.8 % | −1.4 % |

A's build medians run from 3.0 ms (tube_slivers) to 128 ms (bust_1716274); a conversion by
winding number takes 0.77 s to 68 s.

Bytes that differ, by winding number:

| Case | Voxels | Tiles | Hermite bytes |
| :--- | ---: | ---: | ---: |
| cover_41940 | 26 of its signs | 0 | 1 190 052 of 4 330 336 |
| tube_slivers | 168 of its signs | 4 | refused by both (`SignOutsideBand`) |
| every other case | 0 | 0 | 0 |

The largest |w_A − w_B| at a leaf's lattice point was 1.6e-2 (shell_41909); on cover_41940,
29 points crossed 1/2, and on tube_slivers 178.

## Result

1. **What may not change**: met. The nearest triangles, every conversion by parity, and B's
   conversions on one thread and on ten are the same.
2. **Bytes**: on the two open meshes whose winding number comes near 1/2, B changes signs
   (26 and 168 voxels) and, on cover_41940, 27 % of the Hermite bytes; closed meshes and
   shell_41909 are unchanged. This is against P14's rule; the owner decides.
3. **Time**: the conversion's part is met; B's convert_winding beats A's on all three meshes
   of thin triangles, every run, by 48 %, 40 % and 10 %. The part on every work is not met:
   building the tree is 50 % to 73 % slower on every case, at most 77 ms more
   (bust_1716274, 128 ms to 205 ms). The owner decides.

## Decision

The owner decided, on 2026-12-03, to take the cut by surface area, not in P14, whose rule
is that no written byte change, but in 2.0.0, the version after it (ADR-0027's amendment of
2026-12-03). ARCHITECTURE.md §5.1 promises the sign where the far-field approximation's
winding number is 1/2 or more, not the tree it is summed over, so the signs that move, where
the approximation's error already reaches 1/2, break no promise; and the tree is built
within the conversion, which is faster on every mesh of thin triangles. Pass condition 3's
part on building the tree is not met and stays as written.
