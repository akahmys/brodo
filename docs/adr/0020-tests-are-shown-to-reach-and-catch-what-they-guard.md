# ADR-0020: Tests are shown to reach the cases they are meant for, and to fail where they guard

- **Status**: Amended
- **Date**: 2026-10-17

## Context

P1's retrospective found two ways a passing test had checked less than it seemed to.
Property tests were found, more than once, whose generated cases never reached the input
they were written for, so they passed having tested nothing of it; each was found only
when someone counted the cases. And a T3 break meant to make the `.vtu` writer repeat
points made it fail with an error before the assertion on repeated points ran: the test
failed, but not because it caught the defect.

## Decision

- TESTING.md T9: the commit that adds or changes a property test counts, by temporary
  instrumentation, how many cases reached each kind of input the test names, and states
  the counts in its message.
- TESTING.md T3: the break must fail the test at the assertion that guards the defect,
  not at an error or panic elsewhere.

## Consequences

Both are held by review alone: nothing checks a commit message's counts or where a T3
break failed. A check that counted cases inside every property test was not adopted,
being heavier than the defect it guards.

## Amendment

- **Date**: 2026-10-20

P2's retrospective found two T3 breaks that showed less than they seemed to. One rewrote
an expression into another that computed the same value, `chi - solid_euler` as
`solid_euler - chi + 2 * (chi - solid_euler)`: nothing was broken, and nothing failed.
Another made `cache_format` fail, and `cargo test` stopped there, so whether
`frozen_format` caught the same break was not seen until it was run alone. The human
decided:

- TESTING.md T3: the break is checked to change what the code computes, and each test
  target it may affect is run on its own.

Held by review alone, as the rest of T3 is.

## Amendment

- **Date**: 2026-10-22

P3's retrospective found a property test of `colino::intersect` meant for products that
round equal reached none in 4096 cases: drawn at random, such a case almost never comes. It
was rebuilt to construct them, by Bezout coefficients, and reached 3563. The human decided
that a kind of input reached by under 1 % of a test's cases is built by its generator,
not left to chance (TESTING.md T9). Held by review alone, as the rest of T9 is.


## Amendment: a break made outside the working tree

- **Date**: 2026-12-06

At P14's retrospective, a check of the audit was shown to fire by breaking AUDITING.md in
the working tree, and undoing the break with `git checkout` undid edits to the same file
not yet committed, which were written again. The owner decided, on 2026-12-06, that a
break made to show a test or check fails (T3) is made in a copy of the tree, a
`git worktree` outside it, never in the working tree. Nothing checks it.

## Amendment: fuzz targets shown to reach, and two ways in tested alike

- **Date**: 2026-12-14

P16's retrospective found two more ways a check had passed while checking less than it
seemed to. The archive fuzz target took the count of grids whose regions it read from a
version 2 header's third word, which version 3 leaves zero: run on `archive_v3_grids.bin`,
it read a region of grid 0 alone, where `archive_v2_grids.bin` gave grids 0 and 1, so no
version 3 archive's later grids had been fuzzed. And mestolo read a pipe within its limit
before telling its kind, a file at its path after: under a limit below the 8 bytes that
name a kind, a pipe was refused as of no kind and the file as too large, and no test gave
both ways the same input at that limit.

The owner decided, on 2026-12-14, as proposed:

- **A fuzz target is shown to reach what it reads**, as a property test is (TESTING.md
  T9): the commit that adds or changes one, or adds a format version it reads, runs it
  once on docs/formats.md §7's files of each version it reads, counts by instrumentation
  removed before the commit the reads each reaches, of each grid, index or region, and
  states the counts in its message (TESTING.md T6).
- **One input reaching a reader two ways is tested through both** (TESTING.md T16): at a
  path and as bytes, or from a regular file and from a stream, each kind of input given to
  both at the edges of the limits each takes, a limit below the bytes that name its kind
  among them, the two giving the same result or the same refusal.

Both are held by review alone: what a target reaches is not counted by the gate, which
does not fuzz, and which readers have two ways in is not listed by a script.

A failure seen once in P16, a test reading `/dev/stdin` on Windows, which has none, was
caught by the gate's run on Windows (TESTING.md §4) and fixed the next commit; no rule was
added for it.

## Amendment: a limit one way alone counts

- **Date**: 2026-12-15

Surveying the readers with two ways in against TESTING.md T16 found that two of brodo's
count against their limit at a path what they read as well as what they make, which bytes
in memory do not, as their documentation states: `archive::read_region` the bytes it
reads, and `vdb::read` the file's length. Under a limit below what reading takes, the
path is refused as `FileTooLarge` where the bytes are read, or refused otherwise: asked
for grid 2 of an archive of two under a limit of 0, the path gave `FileTooLarge` and the
bytes `NoGrid`. A refusal's figures differed too, a length counted first from the file
at a path and from what the bytes make, as `CacheError::FileTooLarge` and
`VdbError::FileTooLarge` allow. T16 as written held neither.

The owner decided, on 2026-12-15, as proposed: T16 compares refusals by their kind, their
figures aside, and where a limit counts what one way alone reads, that way may be refused
by it where the other is not, but never the other alone. The survey's tests are
`crates/brodo/tests/two_ways.rs` and `crates/colino/tests/two_ways.rs`; it found
`colino::threemf::from_bytes` taking a package longer than its limit, fixed.

## Amendment: a check of a difference shown to fail on what is the same

- **Date**: 2026-12-25

P17's retrospective found a test asserting that two sets of Hermite data differ by
comparing their `Crossings`, whose equality takes in the stamp of the topology they were
made on. Two sets on topologies of their own always differ so, and the assertion could not
fail. Breaking the code did not show it; another failure did.

The owner decided, on 2026-12-25, as proposed: a check that two things differ is also
shown to fail on two that are the same, made as the test makes them (TESTING.md T3). Held
by review alone.

## Amendment: a reference is shown to hold each of its rules

- **Date**: 2027-01-01

The reference that judges Hermite data on levels left out the crossings' values, and so took
a set the reader refused, rightly. None of 2000 generated cases turned on that rule, and the
gate met one by chance on 2026-12-31. Counting the kinds of input a test names had not shown
it, since the rule was not named. The owner decided, on 2027-01-01, that a reference which
takes or refuses a case by rules is shown to hold each, a test failing with any one left out
(TESTING.md T9). Held by review alone.
