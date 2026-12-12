# ADR-0065: A source file is at most 800 lines

- **Status**: Amended
- **Date**: 2026-12-13

## Context

CODING.md held a function to 50 lines (Rule 1) and a file to nothing. Files grew with the
features they held: on 2026-12-12, by `wc -l`, seven of the 75 files under `crates/*/src/`
were over 800 lines, `brodo`'s `tree.rs` (1 378), `cache.rs` (1 182), `topology.rs` (954),
`view.rs` (925), `hermite.rs` (893) and `vdb_read.rs` (875), and `colino`'s `bvh.rs` (937).
P14's refactoring had cut `archive.rs` and `analysis.rs` into files by role, as one
reviewer judged them too long (ADR-0004), with no rule to say when.

On 2026-12-12 the owner asked whether the rules limited a file's lines, and chose a limit
of 800 lines over one of 1 000, which only `tree.rs` and `cache.rs` passed.

## Decision

Accepted by the owner on 2026-12-12.

- **A file under `crates/*/src/` is at most 800 lines** (CODING.md Rule 23), so that it is
  read whole. Every line is counted, its comments, blank lines and test module among them:
  the count is the one any tool gives, and a file's documentation and tests are read with
  its code.
- **No exception.** A longer file is cut into files by role, its module's directory
  holding them, as P14 cut `archive.rs`; its public items are re-exported where they were,
  so that no path a user names changes. A unit test moves with the code it tests, since a
  test stays in its file's test module (TESTING.md T1).
- **Tests, benchmarks, examples and scripts are not held to it.** They are read a test or
  a case at a time.
- **`scripts/audit/source.py` checks it**, over each `src/` file git would commit.

## Consequences

The seven files were cut first, their items and API unchanged: `tree.rs` into `tree/edit.rs`
and `tree/mask.rs`; `cache.rs` into `cache/read.rs` and `cache/write.rs`, the rest of the
crate importing their crate-internal items from them; `topology.rs` into
`topology/edit.rs`; `view.rs` into `view/check.rs`; `hermite.rs` into `hermite/check.rs`;
`vdb_read.rs` into `vdb_read/nodes.rs` and `vdb_read/compression.rs`; and `bvh.rs` into
`bvh/build.rs`. What names a file followed it: the excluded mutants' patterns, the
directories of `UNTRUSTED_INPUT`, the fuzz targets' comments and PROVENANCE.md's rows.
The mutants check, which reads a public member's documentation to see that an exclusion's
reason is promised, finds the member in an `impl` in a file of its module's directory too,
since `GridView::new` is now defined in `view/check.rs`.

## Amendment: tests in a file of their own

- **Date**: 2026-12-13

A module's unit tests moved to a file of their own, its `tests.rs` (ADR-0066, TESTING.md
T1). A module's file no longer holds its test module, and a `tests.rs` is held to the 800
lines as any `src/` file; a file cut by role takes its tests' file with it.
