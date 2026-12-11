# ADR-0063: Topology analysis and morphology move to a fourth crate, `pentola`, in 2.0

- **Status**: Amended
- **Date**: 2026-12-02

## Context

brodo holds, besides its tree, fields and files, two modules of operations on them:
`analysis`, connected-component labelling, flood fill and the Euler characteristic
(ADR-0013, ADR-0024), and `morphology`, dilation and erosion of a topology and of values
(ADR-0025). Together they were 1,918 of the 15,935 lines under `crates/brodo/src/`
(`wc -l`, 2026-12-02, at 1ccf1e0 with issue 26's changes). colino calls `analysis::label`
and `analysis::euler` in its topology report and thin-place check.

The owner asked, on 2026-12-02, for a crate within the workspace to hold these operations
apart from brodo's core, and to be where operations on level sets would go should they
ever come into scope.

They reach into brodo's internals: 16 items that are `pub(crate)` today, found by `grep`
on 2026-12-02. From `topology`: `Path`, `Topology::locate_on`, `stamp`, `has_upper_node`,
`has_lower_node`, `upper_places` and `root_keys`. From `tree`: `Place`, `align`,
`child_place`, `LEAF_LOG2`, `LOWER_SPAN_LOG2` and `UPPER_SPAN_LOG2`. From `field`:
`leaf_place`, `Field::check`, `Field::leaves` and `Field::belongs_to`.

## Decision

- A fourth crate, `pentola`, holds topology analysis and morphology: the modules
  `analysis` and `morphology` move from brodo to it whole, with `Connectivity`,
  `AnalysisError` and their tests, reference tests and benchmark items.
- `pentola` depends on brodo by the workspace version, as colino and mestolo do (TESTING.md
  V8), and is released with them. colino depends on `pentola` for labelling and the Euler
  characteristic.
- brodo gives `pentola` the internals it needs as public items under `#[doc(hidden)]`,
  which promise nothing (AGENTS.md): no promise's home names them, and a user calling them
  is not held to semver. The labels, characteristics and topologies `pentola` gives are
  promised as before, their home moving to `pentola`'s rustdoc and ARCHITECTURE.md.
- The move breaks `brodo::analysis` and `brodo::morphology`, so it is version 2.0.0 of
  every crate, in a milestone after P14, whose API stays unchanged. brodo cannot re-export
  `pentola`, which depends on it.
- Operations on level sets stay outside the repository, as B-003 decided (ADR-0012's
  amendment of 2026-11-02), until a decision of their own brings them in; `pentola` is
  where they would then go.

Set aside:

- **Keeping the modules in brodo and gating them by a feature** (ADR-0036): it changes no
  API, but brodo would still hold them, and they pull in no dependency a feature could
  leave out, so only build time is saved.
- **A crate outside the workspace**: brodo's internals would have to be promised in its
  public API, and colino would depend on a crate released apart from it.
- **Making `pentola` now, empty**: a crate nothing uses until 2.0 is dead code
  (PLANNING.md §7).
- **Copying the modules to `pentola` while brodo keeps them**: two mechanisms for one
  purpose (PLANNING.md §2).

## Consequences

- ARCHITECTURE.md §1 and §2 name `pentola`, and §4.5 moves to a section of its own;
  ADR-0012 is amended to name this record. PROVENANCE.md's rows for the moved files (seven
  files after P14's split of `analysis`: `analysis.rs`, `analysis/{euler,leaves,root,units,walk}.rs`
  and `morphology.rs`, 1,957 lines on 2026-12-08) move with them.
- `AnalysisError` moves to `pentola::error` without `TooSpread`, which has not been
  returned since ADR-0013's amendment of 2026-11-11 (issue 32, accepted by the owner on
  2026-12-08).
- The tests move with their code: each crate's `test-list.txt` changes, so the commit
  names this record (TESTING.md T2). `.cargo/mutants.toml`'s exclusions naming the moved
  files take their new paths (ADR-0023).
- Each moved item's output is held to what it was before by the reference tests, unchanged
  but for the crate they call, and the benchmark items `label`, `label_6`, `euler`,
  `dilate` and `erode` move to a `pentola` benchmark on the shared harness (ADR-0019), held
  to their brodo baselines on the move.
- CHANGELOG.md's 2.0.0 tells a user that `brodo::analysis::*` and `brodo::morphology::*`
  are now `pentola::analysis::*` and `pentola::morphology::*`, and that a dependency on
  `pentola` is added.
- brodo's API gains 16 hidden items, which ADR-0013 to ADR-0015 may change in any version.

## Amendment: level-set operations brought in

- **Date**: 2026-12-08

B-003 was answered again by ADR-0064, accepted by the owner on 2026-12-08: operations on
level sets of the owner's own come into the repository, in `pentola`, not in brodo, which
stays a store of sparse volumes. The order of the crates is `brodo`, `colino`, `pentola`,
`mestolo`: colino is the way meshes come in and depends on brodo alone, and `pentola`,
holding the operations on volumes, depends on both.

## Amendment: pentola's README listed

- **Date**: 2026-12-12

AGENTS.md's table of documents names `crates/pentola/README.md`, the crate's
documentation's front page, left out when the crate was added (owner, 2026-12-12).
