# ADR-0019: Benchmarks run on a std-only harness of brodo's own, and fail 10 % behind their baseline

- **Status**: Amended
- **Date**: 2026-10-17

Condensed on 2026-11-08 (ADR-0001): each decision is kept with its reason and what it set
aside; the runs that led to them are in git, this file as of `53f69d5`.

## Context

TESTING.md T5 asks a performance comparison for the fastest of many runs of each variant,
the variants run in turn, each run from evicted caches, each comparison in a fresh
process, and the whole run twice with its agreement stated. B-007 asked which harness
does this. The human limited the spike `spikes/bench/` to a harness of brodo's own,
measured alone; criterion and divan were not tried. On an Apple M5 on 2026-10-17
(`spikes/bench/REPORT.md`), about 150 lines of std met every clause of T5. At 20 rounds
with a 256 MiB eviction buffer, the two fresh processes of a pair agreed within 1.7 %;
5 rounds disagreed by up to 4.6 %, and 32 MiB left most of the working set cached.
Absolute times drifted by up to 7.9 % within one session of about 40 minutes.

## Decision

- **The harness.** The benchmarks are `harness = false` targets on std only, with no
  dependency added; the runner that compares them with their baselines is part of them.
  It lives in `crates/brodo/benches/harness/mod.rs`, colino's benchmark including it by
  `#[path]` rather than a second harness (2026-10-20); each crate writes to
  `out/bench/<crate>/`.
- **A comparison.** Pairs of fresh processes; each runs every variant once per round, in
  turn, for 20 rounds, writing over a 256 MiB buffer before each run, and keeps each
  variant's fastest time.
- **The tolerance.** An item fails its baseline when both runs of a pair are more than
  10 % slower. The human chose 10 % above the drift measured in one session (7.9 %).
- **Short items repeated** (2026-10-17). An item under 3 ms is repeated until a run lasts
  3 ms, the count in its name (`cache_map_x256`), so that a baseline taken at another
  count is not compared: under 3 ms, a pair disagreed by up to 14 %.
- **At rest** (2026-10-17, 2026-10-26). Benchmarks run on a machine doing nothing else. A
  run, comparison or record, waits while the one-minute load average is above 3.0
  (`BUSY_LOAD`) or the five-minute above 4.0 (`SETTLED_LOAD`), up to ten minutes, then
  refuses. A baseline recorded while other work ran had failed an unchanged item by 21 to
  27 %, its two children slow alike, so the spread within a pair could not see it; 0.5 was
  tried and refused a run after one wait. The five-minute load was added after runs that
  started below 3.0 just after a build, the system still scanning new binaries, disagreed
  by 16.9 %. The report's header names both loads, the hardware and the date in UTC
  (2026-10-25).
- **A pair that disagrees is refused** (2026-10-30). The harness refuses a pair whose two
  children disagree on an item by more than 10 % (`SPREAD`), comparing or recording, and
  judges nothing from it: a load read at the start cannot see work that begins during a
  run, and at rest pairs agreed within 7.8 %. A refused pair is run again.
- **Recording one item** (2026-10-20). `--record NAME` replaces or adds that item's row
  alone, with the faster of the pair, the other rows kept with their dates; an unknown name
  is refused. `--record` alone records every item. Recording every row to add one would
  reset the rows drift is measured against.
- **Every feature** (2026-10-30). Every benchmark runs with every feature, as the gate's
  tests do (`cargo bench -p <crate> --bench <crate> --all-features`, TESTING.md T10), so
  that an item behind a non-default feature, the archive's, is not left out unseen.
- **Threads** (2026-10-31). A benchmark's children run on as many rayon threads as the
  machine has performance cores (`hw.perflevel0.logicalcpu` on macOS; every processor where
  the system names no core types), the pool built before an item's data. On ten threads of
  an M5's four performance and six efficiency cores, the leaf-parallel update varied with
  the time its threads waited for a processor (correlation +0.96) and `convert_slab_320`
  by up to 32 % with instructions per cycle lost on both core types, no cause the counters
  showed; on four threads both agreed within 1.3 % (`spikes/parvar/`, B-024). A spike, not
  a benchmark, compares thread counts.
- **When benchmarks run** (2026-10-17, 2026-11-04). A change to `src/` on a path a benchmark
  times is benchmarked before it lands (TESTING.md T10), after a refactoring made gather
  50 % slower unseen. `commit_msg_check.py` holds part of it: a commit changing a crate's
  `src/` has a line beginning `Benchmarks`, and in the hook, unless it says
  `Benchmarks: not on a timed path`, the crate's last report is newer than the staged
  files and every item `ok`. Version 2's reads had landed without a benchmark and the
  cache map was found 28 times slower at the milestone's close.
- **A baseline moved** only by the human, an item at a time with `--record NAME`, when a
  change's cost is accepted or a drift is judged. Each such run and its figures are
  stated in the commit and ROADMAP.md (ADR-0001).

## Consequences

- A slowdown under 10 % passes unseen by a baseline comparison; comparing variants in turn
  in one process remains the way to see one.
- Code placement alone moves an item by about 15 %: at P5's close `gather` went from 3.09
  to 3.58 ms between two builds whose code on its path disassembled the same, only its
  addresses moved. The tolerance cannot tell this from a change in the code; disassembling can.
- `leaf_parallel_update_x32` drifts between sessions on four threads by up to 21 %, both
  children of a pair alike: it was found 10 to 21 % slow at P7's and P9's closes with the
  code on its path unchanged, recorded again at the first and left at the second
  (2026-11-08). Its cause was measured on 2026-11-12 (the amendment below).
- The eviction size, the loads and the thread count were measured on one Apple M5 alone.
- colino's benchmark, including a file outside its crate, cannot be packaged; the packages
  leave benchmarks out (TESTING.md V8).

## Amendment: why the leaf-parallel update drifts between sessions

- **Date**: 2026-11-12

`spikes/updrift/` (B-026) ran children as the harness runs them, every one within its rest,
with threads of other work spun beside them. On an Apple M5 the item took 3.28 to 3.59 ms
with none, 2.84 to 2.97 ms beside one or two busy threads on the performance cores, about
3 % more than with none beside three, and as with none beside threads on the efficiency
cores. A third of each call is `Field::new` zeroing 5.3 MB on one thread, which alone ran
at its fastest only part of the time, its mean 33 to 80 % slower, and beside busy threads
on the same cluster always; the parallel update moved too. The cores' clock moved by at
most 6 %, so what in the chip takes the rest was not seen. A child lasts under half a
second, so the cluster's state holds through both children of a pair, and one thread of
other work, under one of load, passes the rest the harness reads. No form of the item
removed it: the update alone, into a field made once, still moved with the cluster's load.

The owner decided, on 2026-11-12, to record the cause and change nothing: the item and its
baseline stay, and a drift is judged by the human as before (**A baseline moved**). The
harness writing other processes' time on the performance cores into its report, so that a
session's state is seen, was set aside: it would put a macOS-only system call into the
benchmarks for a figure the human can read when a drift is judged.

## Amendment: a slower verdict is measured again against the commit before

- **Date**: 2026-11-17

At issue 10 (c3579c0) colino's `convert_slab_320` was judged slower in four pairs, 13 to
23 % behind its baseline of 2026-10-31, and the commit landed as off a timed path. The
reports' headers read loads of 1.08 and 1.39, the machine at rest by the harness's
measure. Measured again in another session against the commit before, the two in turn,
its fastest times were 245.2 against 242.7 ms, about 1 % apart, both `ok`; the commit
measured second in each turn of that session varied more. Like the leaf-parallel update
(the amendment above), the item drifts between sessions at a load the harness reads as
rest, and a retrospective proposal to lower `BUSY_LOAD` was withdrawn, since the runs it
would have refused started below it.

The owner decided, on 2026-11-17, as proposed: an item judged slower against a baseline of
another session is measured again in one session against the commit before, the two run in
the order A, B, B, A so that neither always follows the other's load, before the verdict
is taken (TESTING.md T10). The harness is unchanged; nothing checks that the measuring is
done.

## Amendment: the benchmarks built in one codegen unit

- **Date**: 2026-12-06

In P14 four items moved on paths a change did not touch, and two changes were declined in
part for it (ROADMAP.md §2, issues 20 and 26). `spikes/codegen/` (B-033) built five commits
each with the default codegen units and with one and ran them in one session: `label`
moved +19.5 % across 1ccf1e0 and 17d806b with the default and +1.7 % with one;
`archive_read_8bit_x8`'s move did not come again; `cache_map_x256`'s gap from 460efe2 was
the same with one unit, version 2's check of a cache's bounds, whose cost 1599360 had
recorded. One unit also made some items faster, `gather_w3` 1.072 against 2.146 ms, and
the benchmark's build 10.5 s against 3.8.

The owner decided, on 2026-12-06, that the benchmarks are built in one codegen unit
(`[profile.bench]` in `Cargo.toml`, TESTING.md T5), and every baseline of both crates was
recorded again so (2026-12-05 UTC, Apple M5). One item is little evidence, and
`leaf_parallel_update_x32` moved with a streamed `.vdb` write under one unit too (issue
26); a move on an untouched path is still measured against the commit before, A, B, B, A
(the amendment of 2026-11-17).

## Amendment: `erode` recorded again, its time in two states

- **Date**: 2026-12-24

pentola's `erode` was judged 20 to 23 % slower than its baseline of 2026-12-05, 10.26 ms,
in a change to `offset.rs` that is not on its path (issue 38). Against the commit before,
in the order A, B, B, A, it took 10.80 and 10.85 ms before the change, in a worktree, and
12.29 and 12.27 ms after it, in the repository; but the repository without the change took
12.40 ms, and the two versions built at one path and run alternately, four times each, took
10.75 to 10.85 and 10.75 to 10.98 ms. The change is not the cause. Of one binary, the two
runs of a pair then took 10.77 and 12.47 ms, and 12.49 and 10.88 ms: the item is in one of
two states a run, about 15 % apart. What chooses the state was not found.

The owner decided, on 2026-12-24, that `erode` alone is recorded again, at 12.26 ms. A
slowdown from the faster state is so unseen below about 25 %, and a pair in both states is
refused, and run again.

## Amendment: a refused pair is not `ok` in its report

- **Date**: 2027-01-01

The harness refused a pair whose two runs disagreed on an item by more than 10 %, but its
report gave the item `ok` or `slower` all the same, and the `commit-msg` hook reads the
report alone. Two refused pairs of 2027-01-01, apart by 10.4 and 19.2 %, were let through by
the hook's check when it was given their reports. The owner decided, on 2027-01-01, that
such an item's verdict is `apart`, which the hook refuses as it does any but `ok`.
`selftest.py` tries the hook on a report that holds one.
