# Spike: rangecode (B-029)

Run at `2334bb17eb0a`: `git worktree add <dir> 2334bb17eb0a` gives back its code as it ran
(PLANNING.md §3).

Plan and pass conditions written on 2026-12-03, before any case was timed (PLANNING.md §3,
§5). Reproduce from the repository's root:

```bash
cargo run --release --manifest-path spikes/rangecode/Cargo.toml -- --flush > out/spike/rangecode/flush-a.tsv
```

## Question

**B-029** ([Issue 28](https://github.com/akahmys/brodo/issues/28)): an archive stores a
grid's leaf values exact, as binary16 or as 8 bits over the grid's range (docs/formats.md
§8.5). Does 16 bits over the grid's range, whose error is absolute as a distance field's
should be, or codes replaced by their differences along each leaf's rows, store an archive
smaller than binary16 or 8 bits within its error, and how fast does it read?

## Method

spikes/quantise/'s five grids (its REPORT.md), at brodo a936908: SDFs of a sphere of
radius 200 and of slabs 320 × 320 × 6 and 640 × 640 × 6 from colino at h = 1, a density on
the sphere's topology, unit normals on a sphere of radius 100 (`[f64; 3]`). Each is cut as
the archive cuts it, a leaf chunk of 512 leaves encoded as `src/main.rs`'s documentation
says:

| Variant | A scalar | Bound on its error |
| :--- | :--- | :--- |
| `f16-shuffled` | binary16, low bytes then high (§8.5, code 1) | 2⁻¹¹·\|x\| + 2⁻²⁵ |
| `u8-range` | 8 bits over the grid's range (§8.5, code 2) | (hi − lo) / 510 |
| `u16-range-shuffled` | 16 bits over the grid's range, q = (x − lo)/(hi − lo) × 65535, low bytes then high | (hi − lo) / 131070 |
| `+rowdiff` | each code but the first of its row of 8 values along x replaced by its zigzagged difference from the one before, same component, wrapping | its code's, unchanged |

and compressed by `lz4_flex` 0.14.0's block format, as the archive is. brodo's own archive
of each grid, exact, binary16 and 8 bits, is written by `archive::to_bytes_with` and read by
`archive::from_bytes` beside them, so that the spike's sizes and times can be held to the
real ones. Timing as spikes/quantise/'s: 50 rounds, caches flushed before each run, the
yardstick (copying the exact bytes and checking them as a `GridView`) and each variant in
turn, the fastest and the median kept; two runs.

## Pass conditions

Written before measuring:

1. **Error**: every leaf value of every variant within its bound (asserted).
2. **Spike against brodo**: the spike's `f16-shuffled` and `u8-range` within 1 % of brodo's
   archive of the same grid in size, so that the variants are measured as brodo would
   store them.
3. **Differences pay** for an encoding if they make it at least 10 % smaller on three of
   the five grids and larger on none, and its decoding, caches flushed, stays within twice
   the yardstick (P6's criterion).
4. **16 bits over the range pays** as a new encoding if, on the three SDFs, it is no larger
   than `f16-shuffled` while its largest absolute error is no greater, or, failing that, its
   size and error are put to the owner as a choice binary16 and 8 bits do not offer: an
   absolute bound finer than 8 bits'; and its decoding stays within twice the yardstick.

## Measurements

Apple M5, rustc 1.98.1, brodo a936908, 2026-12-03; two runs, `flush-a` (load 4.79 4.59
4.47) and `flush-b` (load 3.05 4.33 3.97), in `out/spike/rangecode/`. Sizes are the same in
both runs; a decode is its median over the yardstick's median, `flush-a`'s then `flush-b`'s.

Stored bytes, and the change row differences make:

| Grid | f16 | +rowdiff | u8 | +rowdiff | u16 | +rowdiff |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| sdf_sphere_r200 | 6 471 221 | +1.5 % | 3 550 893 | −16.5 % | 7 860 602 | −6.9 % |
| sdf_slab_320 | 1 913 418 | −7.9 % | 642 745 | −5.7 % | 1 489 679 | −13.7 % |
| sdf_slab_640 | 7 384 245 | −8.1 % | 2 391 271 | −5.5 % | 5 629 090 | −14.7 % |
| density_sphere_r200 | 7 872 136 | −31.1 % | 4 745 049 | −12.7 % | 12 675 613 | −20.0 % |
| normals_sphere_r100 | 7 511 634 | −37.9 % | 3 397 654 | −18.6 % | 9 777 541 | −23.2 % |

Decoding over the yardstick:

| Grid | f16 | +rowdiff | u8 | +rowdiff | u16 | +rowdiff |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| sdf_sphere_r200 | 1.85, 1.85 | 2.39, 2.39 | 1.44, 1.43 | 2.12, 2.14 | 1.92, 1.93 | 2.50, 2.52 |
| sdf_slab_320 | 2.08, 2.08 | 2.68, 2.72 | 1.59, 1.57 | 2.34, 2.36 | 2.18, 2.19 | 2.70, 2.72 |
| sdf_slab_640 | 1.76, 1.75 | 2.34, 2.40 | 1.32, 1.29 | 1.99, 2.01 | 1.79, 1.83 | 2.35, 2.41 |
| density_sphere_r200 | 1.79, 1.81 | 2.19, 2.23 | 1.23, 1.18 | 2.06, 2.08 | 1.50, 1.52 | 2.27, 2.31 |
| normals_sphere_r100 | 1.24, 1.25 | 1.60, 1.62 | 1.10, 1.12 | 1.60, 1.63 | 1.26, 1.27 | 1.72, 1.74 |

brodo's own binary16 archive decodes sdf_slab_320 at 2.18 the yardstick, as `u16` does.
Largest absolute errors on the SDFs: 9.766e-4 for f16, 1.176e-2 for u8, 4.578e-5 for u16.

## Result

1. **Error**: met; every `error_over_bound` is at most 1.000.
2. **Spike against brodo**: met; every f16 and u8 size is within 0.04 % of brodo's archive.
3. **Differences**: not met for any encoding. On f16 they make sdf_sphere_r200 larger; on
   u8 and u16 they shrink at least 10 % on three grids and four, but decode at more than
   twice the yardstick (to 2.36 and 2.72).
4. **16 bits over the range**: not met as written. It is larger than f16 on
   sdf_sphere_r200 (+21 %) and smaller on both slabs (−22 %, −24 %), with an error 21 times
   finer on each; its decoding stays within twice the yardstick except on sdf_slab_320
   (2.18, 2.19), where brodo's binary16 is the same. Its size and error go to the owner.

## Decision

The owner decided, on 2026-12-03, to add neither encoding (ADR-0016's amendment of
2026-12-03). Both failed the conditions written before measuring; a new code is read by
every later reader (TESTING.md V6); and a bound uniform over the grid, which `u16` alone
offers, is asked for by no user. It is measured again when one asks.
