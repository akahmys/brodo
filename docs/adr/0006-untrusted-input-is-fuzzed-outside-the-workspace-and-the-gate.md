# ADR-0006: Untrusted input is fuzzed, outside the workspace and the gate

- **Status**: Amended
- **Date**: 2026-10-16

## Context

A crate that reads input the project did not write meets only the hostile inputs its
tests think of. A fuzzer finds the reads past the end, overflows, endless loops and
unbounded allocations that tests do not. `cargo-fuzz` builds on nightly and links
libFuzzer, which is C++, while the gate runs on a pinned stable toolchain and Rule 12
keeps C and C++ out of what the project builds.

## Decision

- Every crate listed in `UNTRUSTED_INPUT` has a fuzz target for each way in which it
  reads untrusted input. A refusal is an answer; a panic, a hang past 60 s or an
  allocation past 2 GiB is a finding.
- `fuzz/` is a crate of its own, outside the workspace and with its own `[workspace]`
  table, as `spikes/` is. Nothing in `crates/` depends on it, so libFuzzer never reaches
  what the project builds, Rule 12 and `deny.toml` have nothing new to judge, and the gate
  keeps its toolchain.
- Before a milestone closes, every target runs 900 s with no finding (TESTING.md T6); a
  finding becomes a test that fails without its fix. There is no hosted CI, so nothing
  runs it nightly.
- The audit checks that the fuzzer exists and reaches each such crate; it does not run it.

## Consequences

Running the fuzzer needs nightly and `cargo install cargo-fuzz`; the gate does not. A
project that grows a runner (an `xtask fuzz` that seeds corpora and counts findings)
records it by amending this record. The corpus and findings are not committed.

## Amendment

- **Date**: 2026-10-16

`UNTRUSTED_INPUT` lists parsing modules rather than crates (ADR-0009); the crate of each
listed module is fuzzed. Miri, which also builds on nightly, runs outside the gate in the
same way (ADR-0008).

## Amendment

- **Date**: 2026-10-22

P3 added a target for Hermite data in a cache file, which random bytes almost never reach:
a valid cache file with ten keyed grids is far from any short random input. The human
decided that a target whose input has such a structure starts from the committed files
under `crates/brodo/tests/data/` as seeds (TESTING.md §3). Held by nothing; the
milestone's checklist lists the fuzz round.

## Amendment: a 3MF package's seeds

- **Date**: 2026-10-27

P5's review found that the 3MF target started from random bytes and earlier runs' corpus
alone: a ZIP archive holding XML, its model part reached only once the archive's records
and the package's relationships hold, is a structure random bytes rarely reach, as a
cache file is. The human decided that it starts from seeds too: two packages committed
under `crates/colino/tests/data/`, a mesh placed by components and by build items, its
model part stored in one and deflated in the other, which a Format-tier test holds to
the packages they are made from and reads.

## Amendment: which checks a milestone closes with

- **Date**: 2026-11-02

From P5 on, the human chooses which of the closing checks this record holds a milestone
to, by its content, and the milestone's checklist lists them (ADR-0033).

## Amendment: each module's fuzz targets are listed

- **Date**: 2027-01-01

The audit checked that `fuzz/` reached each crate that parses untrusted bytes, not that each
module had a target, so that a module added to `UNTRUSTED_INPUT` could go without one. The
owner decided, on 2027-01-01, that `FUZZ_TARGETS` in `scripts/audit/project.py` gives each
such module its targets, and that `workspace.py` fails where a module has none, or where the
targets listed, those `fuzz/Cargo.toml` declares and the files of `fuzz/fuzz_targets/` are not
the same. That there is one for each way in, and that it reaches the module, stay with review.
