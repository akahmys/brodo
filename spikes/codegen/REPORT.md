# Spike: codegen (B-033)

Run at `1a6e5f88d56e`: `git worktree add <dir> 1a6e5f88d56e` gives back its code as it ran
(PLANNING.md §3).

Measured on 2026-12-06 with rustc 1.98.1, on an Apple M5 (Mac17,2, macOS 27.2.1), every
child started at a one-minute load of 2.41 to 2.99 and a five-minute load of 2.91 to 3.23.
Each figure below is in `output.txt`.

## Question

**B-033** (ROADMAP.md §3): does building the benchmarks with one codegen unit keep an item
still when a change elsewhere moves code, and what made `cache_map_x256` slower on 1ccf1e0
than on 460efe2? In P14 four items moved on paths a change did not touch; three of the four
moves are between commits in the history, and are measured here, by the figures P14
recorded in ROADMAP.md §3 and the commits named:

| Pair | Item |
| :--- | :--- |
| 460efe2 → 1ccf1e0 | `cache_map_x256` |
| 1ccf1e0 → 17d806b | `label`, still with one codegen unit by 17d806b's commit |
| e4f7641 → 4f487f1 | `archive_read_8bit_x8`, against its baseline |

The fourth, `leaf_parallel_update_x32` with a `.vdb` write streamed, was declined and is
not in the history; it moved with one codegen unit too (ROADMAP.md §2, issue 26).

## Decided before measuring

- **A move reproduces** when, with the default codegen units, the item's fastest time over
  its children differs across the pair by ten percent or more in the direction P14 saw. A pair
  whose move does not reproduce answers nothing about codegen units.
- **One codegen unit keeps the items still** when every move that reproduces falls under
  five percent with one unit. Then ADR-0019 is amended to build the benchmarks so, and the
  baselines are recorded again. If a move that reproduces stays at ten percent or more with
  one unit, it does not, and the profile stays as it is, recorded in ADR-0019. Between, the
  owner decides on the figures.
- **`cache_map_x256`'s cause**: if its gap falls under five percent with one unit, it is the
  partition of the code into units; if not, the code on its path is compared across the
  pair, source and then disassembly, and what differs is reported.

## Method

`run.py` (its docstring says how) builds the five commits' benchmarks, each with the
default and with one codegen unit, in worktrees under `target/spike-codegen/`, and runs
each binary as one of the harness's children in one session, the ten in turn and back
again, each child after the harness's rest. Reproduce from the repository's root:

```bash
python3 spikes/codegen/run.py build
python3 spikes/codegen/run.py run 2
python3 spikes/codegen/run.py bisect
python3 spikes/codegen/run.py at 1599360 ad37aab caf012d af86230 fecae71 3941890 60950bc 178384b
python3 spikes/codegen/run.py buildtime
```

`bisect`'s lines in `output.txt` were printed before its timing was split out as `at`'s;
what each line measures is the same.

## Measurements

The fastest time over each build's four children, in ms, and the change across each pair
(`run 2`):

| Item | Units | Before | After | Change |
| :--- | :--- | ---: | ---: | ---: |
| `cache_map_x256` | default | 4.171 | 7.369 | +76.7 % |
| `cache_map_x256` | one | 4.173 | 7.410 | +77.6 % |
| `label` | default | 54.558 | 65.194 | +19.5 % |
| `label` | one | 43.837 | 44.580 | +1.7 % |
| `archive_read_8bit_x8` | default | 3.495 | 3.514 | +0.5 % |
| `archive_read_8bit_x8` | one | 3.477 | 3.476 | -0.0 % |

One unit also changed items' times within a build: `label` at 1ccf1e0 took 43.837 ms
against 54.558, and `gather_w3` 1.072 against 2.146.

`cache_map_x256` across the commits between 460efe2 and 1ccf1e0 (`bisect`, `at`): 4.244 ms
at def75bd and 4.431 at ae0e4e1; 109.699 and 110.411 at 3954ed5, which wrote and read
version 2 of the frozen layout and cache; 7.749 and 7.653 at 1599360, the next commit,
which walked only the places set when checking a grid's bounds; between 7.375 and 7.749 at
each commit after it up to 178384b.

Building brodo's benchmark at 4f487f1, brodo alone rebuilt (`buildtime`): 3.8 s with the
default units, 10.5 and 10.6 s with one.

## Answer

- **`label`**: its move reproduces, +19.5 % with the default units, and falls to +1.7 %
  with one: the partition of code into units moved it, as 17d806b's commit judged.
- **`archive_read_8bit_x8`**: its move does not reproduce (+0.5 %), and answers nothing.
- **`cache_map_x256`**: its gap is the same with one unit (+76.7 % and +77.6 %), so not the
  partition. It is version 2's check of a cache's bounds when mapped (ADR-0052): 3954ed5
  made the item far slower, 1599360 brought it back to 7.749 ms, and that commit recorded its
  baseline again as the check's cost. Nothing on its path changed after; ROADMAP.md §1's
  "the gap issue 20 saw" named the wrong gap: issue 20's was between other builds (ROADMAP.md §2).
- **By the conditions set before measuring**, the one move that reproduces fell under five
  percent with one unit, so the benchmarks are built with one codegen unit and their baselines
  recorded again. Two things weigh against it, for the owner: one item is little evidence,
  and P14's `leaf_parallel_update_x32` moved with one unit too (ROADMAP.md §2, issue 26,
  not measured here); and a benchmark's build takes about three times as long.

The owner decided, on 2026-12-06, to build the benchmarks in one codegen unit
(`Cargo.toml`'s `[profile.bench]`) and record every baseline again (ADR-0019's amendment of
2026-12-06).
