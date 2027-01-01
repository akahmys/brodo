# ADR-0023: Mutation testing closes a milestone, behind a memory guard

- **Status**: Amended
- **Date**: 2026-10-18

Condensed on 2026-11-08 (ADR-0001): each decision is kept with its reason and what it set
aside; the runs that led to them are in git, this file as of `53f69d5`.
The account of a run under 2026-11-18's exclusions was taken out on 2026-12-12, a report
of a run rather than a decision (owner); the text before is in git, as of `a53f106`.

## Context

The audit review before P1 closed (proposal C) asked whether brodo's tests catch the
defects they are meant to catch, beyond T3's one break per new test. `spikes/mutants/`
measured cargo-mutants 27.1.0 (MIT; its lock file pulls no C) on three of brodo's modules,
228 mutants: every mutant that differed from the original in behaviour was caught; the
three missed were equivalent. A caught mutant cost 13 to 16 s and the crate's 1099 about
5 hours at one job. A first run at four jobs took the machine down: mutants in
`Mask::ones` made an iterator endless, three test processes reached 47 GiB together, and
the kernel panicked. macOS enforces neither `ulimit -v`, `-d` nor `-m`.

## Decision

- **The run.** TESTING.md T11: before a milestone closes, every mutant of the workspace is
  run, by `scripts/audit/mutants.py --run` and never without it, with `--all-features` as
  the gate's tests build (2026-10-25: run with the default features, the code behind
  opt-in features was mutated but its tests not built, and 148 mutants were missed). The
  milestones from P5 on close with the checks the human chooses (ADR-0033).
- **The guard.** `mutants.py` sets `scripts/audit/rss_guard.py` as cargo's runner for the
  host, which kills a test binary past 1 GiB (thirty times the unmodified tests' largest
  peak, 32 MiB), keeps cargo-mutants' copies under `target/`, and runs two jobs. The guard
  sums the binary with every process descended from it and kills those left when it ends
  (2026-10-18); it gives the binary no session of its own, since cargo-mutants ends a
  timed-out test by `killpg` on cargo's process group, which a new session would escape.
  A mutant applied by hand, to show a test fails on it (T3), runs behind the guard too, as
  TESTING.md §3 states (2026-10-27): one run unguarded took the machine down.
- **The timeout** is twice the unmutated suite's time. A mutant timing out before any test
  failed is run again by `mutants.py --run --patient`, under 1800 s and chosen by name
  (2026-10-22): one caught is killed; one whose tests all pass is equivalent, only slower,
  and excluded with that reason; one still timing out fails the run. Stopping a binary at
  its first failure needs a nightly harness flag, so a binary's remaining tests run on
  after one fails, which is what outruns the timeout.
- **The build** (2026-11-10): `mutants.py` gives cargo-mutants
  `--cargo-arg=--config=profile.test.opt-level=1`, so that every cargo command of the run,
  each mutant's and the baseline's, builds the tests at opt-level 1, `Cargo.toml`'s
  profiles untouched; debug assertions, and the overflow checks that follow them, stay on.
  The verdict fails on a report whose baseline's tests were not so built, its timeouts
  being set by an unoptimized suite. Unoptimized, about 80 % of the tests' time in the
  run on `f58a490` went to binaries that passed before the one that caught the mutant,
  and four of colino's and brodo's slowest binaries took half of it. A trial of 106
  mutants on GitHub Actions took 485 job-minutes unoptimized, 143 at opt-level 1, 147 at
  3, and 448 under cargo-nextest stopping at the first failure (ADR-0034), each mutant's
  outcome the same. The whole run at opt-level 1 on `78def09`, against the run on
  `3a97708` with no code between them: 4665 mutants, none missed in either, eight moved
  between caught and timed out and none else; 164 min against 619, 2468 job-minutes
  against 7849, the longest shard 45 min against 331. Building optimized doubles the
  build's time, 561 to 1077 job-minutes. cargo-nextest stays a choice of `mutants.yml`.
- **The verdict** is the last report's missed mutants and the patient run's, and fails on
  a missed mutant, a timeout before any test failed, a baseline that failed or is missing,
  a list of none, and an argument it does not know (2026-11-02). Reports given with `--`
  and the run's arguments must report every mutant `cargo mutants --list` gives, naming
  how many are in none (2026-10-27: two shards cut off at six hours went unseen); a shard
  with no `outcomes.json` and an empty `mutants.json` reports none, and one with mutants
  listed and no outcomes is a lost report (2026-10-28). A report of mutants run needs the
  guard's log beside it, and a patient run unparted reports every timeout it was given.
- **Exclusions.** A missed mutant is killed by a new test or excluded in
  `.cargo/mutants.toml`'s `exclude_re`, a regex without line numbers under a comment
  giving its reason and ending in its kind, `[same]`, `[open: WHERE]` or
  `[unreached: WHERE]`, an equivalence under the contract, not the implementation
  (ADR-0043, 2026-10-28). Not `#[mutants::skip]`, which needs the `mutants` crate as a
  regular dependency. The gate (`mutants.py` alone) fails on an exclusion without a
  comment or a kind, a WHERE naming no document or item (an item found in its type's
  definition and `impl` blocks alone), and one no longer excluding a mutant by
  cargo-mutants' own regex engine.
- **The exclusions file is a rule file** (2026-10-28): AGENTS.md lists it, and every
  exclusion is approved by the human, its date listed below. It holds the exclusions alone,
  read by its shape: one `exclude_re = [` line, its patterns and comments, a `]`, and
  outside them blank lines and comments (2026-10-18, 2026-11-02); the run's settings live
  in `mutants.py`, so that none changes without an ADR.
- **A property test** kills a mutant only as soundly as it is steady: a run follows a gate
  in which every test passes, and a property test failing in a run is investigated before
  the run is trusted (2026-10-25).

## Consequences

- Closing a milestone takes hours more, run at rest or on GitHub Actions in shards
  (ADR-0034). Nothing checks that the run happened; the milestone's checklist lists it.
- A mutant that only exhausts memory counts as caught, since the guard's kill fails the
  test binary. Doctests run through rustdoc, outside the guard.
- A mutant that slows the tests of one binary and breaks only a later one's can time out
  first; a test of it in a binary run earlier, the crate's unit tests, fails it in seconds
  (P9).

## Exclusions approved

Each by the human, on the date given, the reasons in `.cargo/mutants.toml`; those since
gone with their code were removed with it.

- 2026-10-22: P2's mutants found only slower by the patient run, 1 of brodo's and 14 of
  colino's.
- 2026-10-25: three in `colino::intersect`.
- 2026-10-27: twelve of P5's; three exclusions withdrawn, their equivalence or code gone.
- 2026-10-28: nine left by the final run of P5's fixes.
- 2026-10-31: two of P6's.
- 2026-11-01: six of P7's `.vdb` reader and writer.
- 2026-11-02: those of `colino::distance::on_triangle`'s thin triangles, as `[open]`, its
  documentation saying which point within rounding or a thin triangle's width is given is
  not promised; and four of the tree's margins and two of the nearest query's, only
  slower, left by 0.8.2's run, seven no longer matching removed.
- 2026-11-04: six of P8's, as `[same]`.
- 2026-11-07: eight of P9's: five of a frozen buffer's root checks and a cache file's
  bounds check as `[open]`, and three of a `.vdb` reader's widening of `f64` as `[same]`;
  `cache::read`'s documentation then saying which of several broken rules is named is not
  promised.
- 2026-11-11: six of P12's, as `[same]`: four of the root's empty regions in labelling,
  one of them only slower, and two of a `.vdb` reader's default for a value's distance.
- 2026-11-18: four of P13's: three of an archive's read at an offset on Windows and on
  other platforms, as `[same]` on the Linux the run is made on, and one of a path's span of
  an entry of bytes, as `[open]`.
- 2026-11-26: none new; the exclusion of `+` in the candidate cells' reach, approved on
  2026-10-22, renamed from `candidates` to `near`, the function its line moved to when the
  candidates were found in parallel (issue 22).
- 2026-11-27: none new; two of parity's, approved on 2026-11-27, renamed to the functions
  their lines moved to when a line's crossings were found once for the voxels on it
  (issue 23): `/` in a crossing's height from `height` to `Crossed::above`, and `>=` in
  the count above a point from `inside` to `Line::vote`.
- 2026-11-28: one replaced, approved on 2026-11-28 (issue 24): binary16 found by bit
  arithmetic left no `<` in `to_binary16`, and its exclusion went with it; `>` in the
  shift that keeps no bit of the significand, at exactly 54, is equivalent, the code
  rounding to 0 either way.
- 2026-12-08: six of P14's, as `[same]`: `>` in `Stream::to` (at equality `more` reads
  zero bytes), `+` in `components` (undirected edges walked from the other end), and four
  of `Bvh::touches`'s pruning margin.
- 2026-12-10: three of P15's, as `[same]`: `||` to `&&` in the surface area heuristic's
  cut, where the centres are finite and every bin from the first to the last holds one.
- 2026-12-10: twenty-one more of P15's: seven as `[same]`, of surface nets' corner
  numbering, the mass properties' voxels of no share and Dual Contouring's cells, each
  holding a crossing; and fourteen as `[open]`, where Dual Contouring's vertex sits within
  or near its cell and the rounding of its eigensolver, which ARCHITECTURE.md §8.5 leaves
  not promised.
- 2026-12-10: ten more of P15's, as `[same]`: an offset's tests where no value lies at
  zero, its regions visited from either side, a bound on them only ever greater, and the
  sign of an opening's rebuilt points and a normal across its edge, neither of which Dual
  Contouring tells apart.
- 2026-12-11: one more of P15's, as `[same]`: an offset's test for a leaf all inside, where
  no value lies at zero.
- 2026-12-13: issue 35's, as approved that day: the three of value morphology's
  neighbourhood removed with it, and one `[same]` added, the test for two NaNs' larger
  bits, two NaNs of equal bits being one value.
- 2026-12-15: four of P16's, as `[same]`: mestolo's choice of the stream writer for
  version 3 on standard output, whose bytes `to_bytes` gives as well, and the length of an
  archive read entry by entry, which nothing asks. Of its other eighteen missed, eight were
  killed by tests, ten taken away with code that decided nothing: a test of the length
  before reading the last block, a count kept by comparison in colino's ASCII STL reader,
  and a check that a cache file made from an archive is under 2^32 blocks, a number no
  field holds.

## Amendment: the gate's tests behind the guard, with a CPU time limit

2026-12-04, from the five additions to the audit the owner proposed on 2026-11-21 and
approved at P14's retrospective. The gate's `cargo test` ran unguarded, so a test that
ran away, in memory or in time, could take the machine down or hold the gate without end.
`rss_guard.py` now also takes `RSS_GUARD_CPU_SECONDS`, the CPU time of the binary and its
living descendants summed, read from `ps` on macOS and Linux alike, and logs each run's
CPU seconds beside its peak. The gate puts it in front of every test binary, under
`TEST_GUARD_MIB` and `TEST_GUARD_CPU_SECONDS` in `scripts/audit/project.py`, and fails if
its log holds no binary or no test passed, so that a run unguarded or of nothing is not
read as a pass. Doctests run without it: rustdoc takes no runner on stable.

The limits are 2048 MiB and 1800 s. Measured on 1e6d5d8 under the guard (2026-12-04,
Apple M5, the machine shared with another job): of 52 binaries, `archive_format` reached
505 MiB, the most, and `hermite_reference` 368 CPU seconds, the most. A run of
`archive_format` under 100 MiB and of colino's `convert_reference` under 5 s were each
killed and failed (TESTING.md T3).

## Amendment: exclusions moved with the review's fixes

2026-12-16. The fixes of the review before 3.0.0 left seven exclusions matching no mutant,
which `mutants.py` refuses. The owner approved, on 2026-12-16, as put to them: the four of
`Bvh::touches`'s pruning margin name `Bvh::each_touching`, the function `touches` now calls,
whose margin they are, for the same reason; the three of `>` in `Walk::kinds` and
`Walk::inside` are taken away, the comparison gone from the code, a node's empty places
now its runs and a held pair walked once by `is_forward`.

The mutation run of the files the review's fixes touched (GitHub Actions run 49750943313,
699a3d1, 2839 mutants) missed 44. All but four are killed by new tests or taken away with
code that decided nothing. The owner approved, on 2026-12-16, excluding as `[same]` those
four and the one the patient run found only slower: where `Walk::inside` looks at a pair of
held children from one side by `is_forward`, units are joined alike from either side or
both, and the component compared is never zero.

## Amendment: an exclusion's line follows its mutant

2026-12-24. The exclusion of `+` in the angle `rotate` (`dual.rs`) finds names its line,
since a `+` at the same column of a later line, in the eigenvectors' turn, is no equivalent
and must stay in the run; no pattern without the line tells the two apart. The changes of
issues 41 and 40 put lines above it, so that it matched no mutant, which `mutants.py`
refuses. The owner approved, on 2026-12-24, that its line follow the same mutant with each
of the two; `rotate` and the reason are unchanged.

2026-12-30. Contouring across levels (ADR-0068) put lines above it again, and the owner
approved, that day, that its line follow the same mutant, from 336 to 354; `rotate` and the
reason are unchanged.

## Amendment: four exclusions gone with their code

2026-12-25. An opening's points between its offsets are found by their distance rather
than by the mean of the eight voxels around them (ADR-0064's second amendment of that day),
and four exclusions, of `around` and of `Edge::crossing` in `rebuild.rs`, matched no mutant,
which `mutants.py` refuses. The owner approved, on 2026-12-25, taking them away; nothing
replaces them. They went with the code, in `0110855`, recorded until now in ADR-0064 alone.

## Amendment: the gate's tests are built at opt-level 1 too

- **Date**: 2026-12-31

The gate's tests took most of its time, and were slow by being built unoptimized rather than
by what they do. The owner decided, on 2026-12-31, that `Cargo.toml` build them at opt-level
1, `[profile.test]`, as a mutation run has built them since 2026-11-10, so that every
`cargo test`, the gate's, GitHub Actions' and one by hand, builds them alike.

Measured once each on `7f70313`, by the gate's command under its guard (Apple M5,
2026-12-31):

| | Unoptimized | opt-level 1 |
| :--- | ---: | ---: |
| The tests run | 580 s | 65 s |
| Their CPU time | 2 503 s | 140 s |
| The largest binary's CPU time, `hermite_reference` | 590 s | 29 s |
| Built from nothing | 16 s | 34 s |
| Built after a change to brodo's `lib.rs` | 4 s | 3 s |

The 742 tests, 3 of them ignored, had the same outcomes. Debug assertions and overflow
checks stay on: a test overflowing an `i32` and one failing a `debug_assert!`, tried in a
copy, each panicked at opt-level 1. What a user builds, the benchmarks and the examples run
by hand keep their profiles. A test is harder to follow in a debugger, and is built for one
with `--config=profile.test.opt-level=0`. `mutants.py` still gives the setting itself, since
its verdict reads it in each report. The guard's CPU limit stays, further above the largest.

## Amendment: exclusions moved with their code in P18

- **Date**: 2026-12-31

P18's refactoring of brodo cut `cache/read.rs`, near CODING.md's 500 lines, in two, and the
two exclusions of `decode_meta` name the file it lies in now, `cache/parse.rs`.
It also parted the VDB reader's `values`, and the three exclusions of its match arms
0, 2 and 4 name the function that holds them now, `Inactive::at`.
The mutants and the reasons are unchanged. The owner approved both, on 2026-12-31.

In colino, three of the search tree's walks each took the nearer of a node's children first,
and now share `Stack::nearer_first`. The exclusion of `<=` turned to `>` in `nearest_where`,
only slower there, went: in the shared code two tests catch it, which count the triangles
tested. The owner approved the change to colino's exclusions, on 2026-12-31.

The boxes of the search tree went from `bvh.rs` to `bvh/aabb.rs`, and the tiles inside a
mesh from `convert.rs` to `convert/tiles.rs`; the seven exclusions of the first and the six
of `inside` in the second name those files. The cuts' costs were parted from
`surface_split`, whose exclusion names `costs` too, which holds one of its mutants.

In pentola, the regions an offset makes leaves went from `offset.rs` to `offset/regions.rs`,
and the three exclusions of `prune` and `extent` name that file. The one of `grown` names
`neighbours`, parted from it, and so no longer covers the sum that says how far the regions
reach, which a test holds. `is_forward` serves `forward` too: its three exclusions name
`analysis.rs`, and `forward`'s two, the same mutants, went. The one of `leaf_vertices` names
`pattern_at`, parted from it. The owner approved the changes to pentola's exclusions, on
2026-12-31.

cargo-mutants makes no mutant of a function named `new`, so that `Runs::new` and
`RootRegions::new` had none. Parted, they showed 18 that no test caught, 16 of them in the
joining of a node's empty runs, a gap since those runs were written. A test of a node's
places against a search over them, as the root's regions had, catches 14; the other four give
the same result for every input, and are excluded: `bounds`, its box not grown, and
`Runs::join`, each pair of rows seen from its other row. Each passed the two searches on
20 000 random cases apiece. The owner approved the four, on 2026-12-31. No mutant holds the
body of a function named `new`: cargo-mutants passes over it as one whose mutants are mostly
false positives (its changelog, 0.2.5). The eight such functions of the workspace's
libraries over 12 lines were given another name in a copy on 2027-01-01, and none of their
mutants was missed, nor any of 21 breaks made by hand where the tool makes no mutant.

## Amendment: a long function named `new` is run under another name

- **Date**: 2027-01-01

The eight functions named `new` of over 12 lines had been tried under another name once, and
nothing said that a later one is. The owner decided, on 2027-01-01, that a change which adds
or changes one runs it so, in a copy of the tree (TESTING.md §3). Held by review alone.

## Amendment: the whole run that closes P18

- **Date**: 2027-01-01

The run on GitHub Actions of `966c893` (run 53084986661, 160 shards, 142 minutes) reported
all 7624 mutants: 27 missed, and 17 timed out before any test failed. Seven of those missed
are killed by four new tests and one made wider: an octant that lacks its leaf, an octant
coarsened that was not refined, a full set read back, the edge a broken rule of Hermite data
on levels names, and a normal's part along its edge of the rounding exactly. The other 20
change no result, and so does one of the timeouts, which the patient run found only slower.
The owner approved, on 2027-01-01, excluding those 21 as `[same]`, by 14 patterns; they leave
out no other mutant. Two of them, the capacities in `cells`, name their line, another `==`
lying at the same column. The other 16 timeouts were caught on the owner's machine by the
patient run.
