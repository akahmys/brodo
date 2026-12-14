# Spike: value dilation along each axis (issue 35)

Run at `dfbe9fa89bc3`: `git worktree add <dir> dfbe9fa89bc3` gives back its code as it ran
(PLANNING.md §3).

Measured on 2026-12-13 on an Apple M5 (10 cores), with the toolchain of
`rust-toolchain.toml`, at a one-minute load average below 4. Reproduce from this
directory:

```bash
cargo build --release
./target/release/valuesep-spike 7 > output.txt
```

## Question

Value dilation and erosion take, for each leaf voxel, the maximum or minimum of 27 voxels:
itself and its 26 neighbours (ADR-0025). For 26-connectivity the neighbourhood is a cube,
so the maximum can be taken along x, then y, then z, 3 voxels each. Is that faster, and
what does it change?

## What is measured

One pass (k = 1) of dilation, 26-connected, on a sphere's band of leaves, |φ| < 3 voxels,
for R = 80 and R = 250, values uniform in [−1, 1) with 1 in 100 a NaN of random sign and
payload and 1 in 20 a zero of random sign. Three ways, the least time of 7 runs each:

| | Way |
| :--- | :--- |
| `now` | pentola's `dilate_values` as released: the 27 voxels folded in a fixed order, the first NaN met, or the first of +0 and −0, kept |
| `cube` | the 27 voxels by a total order: every NaN above every number, NaNs by their bits, numbers by `total_cmp`, so −0 below +0 |
| `axes` | the same order, along x, then y, then z |

Under a total order the maximum is one value whatever the order of reading, so before it
times, the run asserts that `axes` gives `cube`'s bits after one pass and after two. It
also counts the voxels where `cube` differs from `now`, and asserts each is a NaN for a
NaN or a zero for a zero.

## Results

From `output.txt`:

| Shape | Leaves | `now` ms | `cube` ms | `axes` ms | `now` / `axes` | Voxels changed |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| sphere R=80 | 2552 | 8.56 | 6.13 | 2.34 | 3.67 | 18193 |
| sphere R=250 | 25528 | 85.35 | 61.74 | 23.54 | 3.62 | 182225 |

- `axes` gives `cube`'s bits on both shapes, after one pass and after two.
- `axes` takes a pass in about a quarter of `now`'s time: 3.67 and 3.62 times faster.
  Part of that is the total order alone, `cube` against `now`, and the rest the 6
  comparisons per voxel, against 26 (`cube` / `axes`, 2.62).
- What changes is only which NaN, or which of +0 and −0, a voxel ends with: 18193 of
  2552 × 512 voxels for R = 80, every one a NaN for a NaN or a zero for a zero.

6-connectivity's neighbourhood, a cross, is not a product along the axes, and keeps the
fold of its 7 voxels.

## Conclusion

Taking the maximum along each axis is worth it for 26-connectivity. It needs a total order
so that the result does not depend on the order of reading, which fixes which NaN and which
zero a voxel ends with. That changes released behaviour, so ADR-0025 is amended first.
