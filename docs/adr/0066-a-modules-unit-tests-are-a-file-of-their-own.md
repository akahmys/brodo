# ADR-0066: A module's unit tests are a file of their own

- **Status**: Accepted
- **Date**: 2026-12-13

## Context

TESTING.md T1 held a module's unit tests in a test module written at the end of its file,
`#[cfg(test)] mod tests { … }`, and refused any test file in `src/`. On 2026-12-13, by
`wc -l`, 40 of the 85 files under `crates/*/src/` had one, and in some the tests were most
of the file: `brodo`'s `tree/edit.rs` held 506 lines of tests in 720, `pentola`'s
`repair.rs` 364 in 744.

The owner asked whether the tests were in files of their own, and weighed the two ways.
Tests beside their code are read with it, and one file tells what a function promises and
how it is held to it. Tests in a file of their own leave the code's file the code alone.
The repository is written and read mostly by coding agents, for whom every line read
fills a context of fixed size: a change to a function needed the whole file read, its
tests too, and a fixed place for the tests is found and kept without asking which way a
file chose. A choice left to each file, the tests moved only where they were long, was set
aside for that reason, and the owner chose that every module's tests move.

## Decision

Accepted by the owner on 2026-12-13.

- **A module's unit tests are a file of their own, `tests.rs`** (TESTING.md T1):
  `<module>/tests.rs` for `<module>.rs`, and `src/tests.rs` for a crate root, where
  `mod tests;` finds it. The module declares it as its last item, `#[cfg(test)]` and
  `mod tests;` on two lines, so that its path, `<module>::tests::<test>`, is the one the
  test had in place, and a test sees the module's private items as it did.
- **No other `src/` file holds a test, and none writes a test module in place.** An item
  gated by `#[cfg(test)]` in the module's own file, a helper the tests call, stays there.
- **A `tests.rs` is held to what any `src/` file is**: CODING.md Rule 23's 800 lines and a
  row in PROVENANCE.md (AGENTS.md S3), which names what its module draws on.
- **`scripts/audit/source.py --ignores` checks it**: a `#[test]` outside a `tests.rs`, a
  test module written in place, and a `tests.rs` no module declares last. The gate's
  search for test files in `src/` no longer names `tests.rs`. `source.py` reads all of a
  file but a `tests.rs` as production code (CODING.md Rules 2 and 15).

## Consequences

The 40 test modules moved, their code unindented and their strings unchanged, and 32
modules gained a directory to hold their `tests.rs`. `mestolo` has two crate roots,
`lib.rs` and `main.rs`, and one `src/tests.rs`: the writer `main.rs` watched for its reader
closing it moved to a module of the program's own, `watched.rs`, with its test, so that
test's path became `watched::tests::only_a_broken_pipe_is_taken_for_the_reader_closing`.
Every other test kept its path. cargo-mutants lists the 6 500 mutants it listed before
(`scripts/audit/mutants.py`, 2026-12-13): a `tests.rs` under `#[cfg(test)]` is not mutated,
as a test module in place was not. ADR-0065's count of a file's lines no longer holds its
tests.
