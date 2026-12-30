# Architecture decision records

Why a rule or the design is the way it is. The design itself is in
[ARCHITECTURE.md](../../ARCHITECTURE.md); what needs a record is PLANNING.md §2.

## Writing one

- **One topic per record.** Before adding a record, check whether an existing one on the
  topic can be amended: add a dated `## Amendment` section and set its Status to
  `Amended`. A new record is for a new topic, or for reversing an old one.
- **Past tense** for the context and the amendments; a decision may be stated in the
  present. What the design is now belongs in ARCHITECTURE.md, not in a record.
- A record is not deleted, nor its number reused. A reversed one is marked
  `Superseded by ADR-NNNN`; one reversed or narrowed in part is amended to name the record
  that did it.
- A record is a decision, not a report of a run (PLANNING.md §2). One grown long may be
  condensed once, as the owner decides: its decisions kept with their dates, reasons and
  the options set aside, a line under its header naming the commit that holds the text
  before (ADR-0001).

```
# ADR-NNNN: <the decision, as a statement>

- **Status**: Proposed | Accepted | Amended | Superseded by ADR-NNNN
- **Date**: YYYY-MM-DD

## Context
## Decision
## Consequences
```

A record is `Proposed` until the human accepts it.

## Index

| # | Decision |
| :--- | :--- |
| [0001](0001-the-rules-are-split-by-question.md) | The rules and the design are split by the question each document answers |
| [0002](0002-code-rules-held-by-the-compiler-and-clippy.md) | Code rules are held by the compiler and clippy, and Power of 10 is adopted in part |
| [0003](0003-commits-are-scanned-and-the-hooks-guarded.md) | Commits are scanned for secrets, personal data and outside paths, and the hooks are guarded |
| [0004](0004-a-retrospective-and-refactoring-close-every-milestone.md) | A retrospective and refactoring close every milestone |
| [0005](0005-dependencies-are-pure-rust-and-permissively-licensed.md) | Dependencies are pure Rust, permissively licensed, and declared once |
| [0006](0006-untrusted-input-is-fuzzed-outside-the-workspace-and-the-gate.md) | Untrusted input is fuzzed, outside the workspace and the gate |
| [0007](0007-copyleft-sources-are-never-read.md) | Copyleft and sibling sources are never read, and every source file records what it drew on |
| [0008](0008-unsafe-is-confined-to-the-memory-mapping-module.md) | Unsafe code is confined to one module, brodo's memory mapping, and run under Miri |
| [0009](0009-indexing-is-banned-in-parsing-modules.md) | Indexing is banned, and fuzzing required, per parsing module rather than per crate |
| [0010](0010-the-licence-is-mit-or-apache-2.md) | brodo is licensed MIT OR Apache-2.0 |
| [0011](0011-milestones-follow-the-project-group-and-versions-are-in-the-changelog.md) | Milestones are the project group's phases, and versions are recorded in CHANGELOG.md |
| [0012](0012-brodo-is-a-standalone-sparse-volume-base.md) | brodo is a standalone sparse-volume base, its crates in one repository |
| [0013](0013-the-tree-has-four-levels-with-tiles-in-arenas.md) | The tree has four fixed levels with tiles, nodes in arenas, and a BTreeMap root |
| [0014](0014-topology-and-values-are-separate.md) | Topology and values are separate, and a topology edit returns a remap |
| [0015](0015-parallel-updates-and-gather-work-per-leaf.md) | Parallel updates and stencil gathers work per leaf, with a fixed-order mode |
| [0016](0016-a-frozen-view-and-two-file-profiles.md) | A frozen grid is one aligned byte buffer, stored by two file profiles |
| [0017](0017-colino-reports-topology-changes-and-does-not-repair.md) | colino converts meshes to narrow-band SDFs and reports topology changes without repairing them |
| [0018](0018-visualisation-is-checking-output-in-brodo-and-a-viewer-in-piatto.md) | Visualisation is checking output in brodo, and no viewer |
| [0019](0019-benchmarks-run-on-a-std-only-harness-of-brodos-own.md) | Benchmarks run on a std-only harness of brodo's own, and fail 10 % behind their baseline |
| [0020](0020-tests-are-shown-to-reach-and-catch-what-they-guard.md) | Tests are shown to reach the cases they are meant for, and to fail where they guard |
| [0021](0021-the-gate-covers-every-target-feature-set-and-way-to-ignore-a-test.md) | The gate covers every target, every feature set, and every way to ignore a test |
| [0022](0022-every-test-is-listed-so-a-deleted-test-needs-an-adr.md) | Every test is listed, so that a deleted test needs an ADR |
| [0023](0023-mutation-testing-closes-a-milestone-behind-a-memory-guard.md) | Mutation testing closes a milestone, behind a memory guard |
| [0024](0024-the-euler-characteristic-counts-the-cells-each-lattice-vertex-owns.md) | The Euler characteristic counts the cells each lattice vertex owns |
| [0025](0025-dilation-and-erosion-work-on-whole-leaves-without-a-mask.md) | Dilation and erosion work on whole leaves, without a per-voxel mask |
| [0026](0026-colino-reads-meshes-as-given-under-limits.md) | colino reads meshes as given, under limits, and welds by exact position |
| [0027](0027-colino-converts-by-exact-distance-and-fast-winding-numbers.md) | colino converts by exact distance and fast winding numbers, into a band |
| [0028](0028-the-topology-report-counts-betti-numbers-and-region-connectivity.md) | The topology report counts Betti numbers and region connectivity |
| [0029](0029-f64-vectors-are-a-value-type.md) | `[f64; 3]` is a value type |
| [0030](0030-colino-keeps-triangle-groups-and-gives-hermite-data-on-voxel-corners.md) | colino keeps triangle groups and gives Hermite data on voxel corners |
| [0031](0031-colino-reads-triangle-meshes-not-step.md) | colino reads triangle meshes, not STEP |
| [0032](0032-hermite-data-is-a-brodo-format-any-producer-writes.md) | Hermite data is a brodo format that any producer writes |
| [0033](0033-a-milestones-closing-checks-are-chosen-by-its-content-after-p4.md) | A milestone's closing checks are chosen by its content after P4 |
| [0034](0034-the-gate-and-the-mutation-run-can-run-on-github-actions.md) | The gate and the mutation run can run on GitHub Actions |
| [0035](0035-the-public-api-is-shaped-to-grow-without-breaking-users.md) | The public API is shaped to grow without breaking users |
| [0036](0036-what-a-user-does-not-need-is-not-built-or-reached.md) | What a user does not need is not built or reached |
| [0037](0037-the-file-formats-are-specified-in-one-document-apart-from-the-code.md) | The file formats are specified in one document apart from the code |
| [0038](0038-a-format-version-is-raised-so-that-producers-and-readers-can-move-in-turn.md) | A format version is raised so that producers and readers can move in turn |
| [0039](0039-whether-the-narrow-band-sdf-conventions-are-a-public-convention.md) | The narrow-band SDF's conventions are a public convention |
| [0040](0040-users-pin-a-release-tag-and-small-releases-are-cut-on-request.md) | Users pin a release tag, and small releases are cut on request |
| [0041](0041-whether-brodos-files-get-media-type-names.md) | brodo's files get media type names, stated but not registered |
| [0042](0042-a-frozen-view-thaws-into-a-topology-and-a-field.md) | A frozen view thaws into a topology and a field |
| [0043](0043-a-test-holds-the-code-to-its-promises-not-to-its-implementation.md) | A test holds the code to its promises, not to its implementation |
| [0044](0044-openvdb-from-12-0-is-read-for-its-file-format.md) | OpenVDB from 12.0 on is read for its file format, and never copied |
| [0045](0045-brodo-reads-and-writes-vdb-files-itself.md) | brodo reads and writes `.vdb` files itself, not through `vdb-rs` |
| [0046](0046-how-brodo-writes-vdb-files.md) | How brodo writes `.vdb` files |
| [0047](0047-how-brodo-reads-vdb-files.md) | How brodo reads `.vdb` files |
| [0048](0048-where-files-go-is-checked.md) | Where files go at the root and where scripts lie is checked |
| [0049](0049-code-is-not-taken-from-outside-and-an-issue-is-a-report.md) | Code is not taken from outside, and an issue is a report |
| [0050](0050-mestolo-is-a-command-that-looks-inside-brodos-files.md) | `mestolo` is a command that looks inside brodo's files |
| [0051](0051-hermite-data-holds-its-crossings-sparsely.md) | Hermite data holds its crossings sparsely |
| [0052](0052-version-2-of-the-frozen-layout-checks-every-writer-rule.md) | Version 2 of the frozen layout and the cache profile checks every writer rule |
| [0053](0053-metadata-keys-beginning-brodo-are-reserved.md) | Metadata keys beginning `brodo.` are reserved |
| [0054](0054-version-1-of-the-frozen-layout-cache-and-archive-is-not-read.md) | Version 1 of the frozen layout, the cache and the archive is not read |
| [0055](0055-every-format-reads-and-writes-in-one-shape.md) | Every format reads and writes in one shape |
| [0056](0056-a-value-type-is-named-by-an-enum.md) | A value type is named by an enum, and a field of any stored type is one |
| [0057](0057-a-cache-files-grids-are-reached-as-its-entries-of-bytes-are.md) | A cache file's grids are reached as its entries of bytes are |
| [0058](0058-errors-are-of-one-shape-in-one-place.md) | Errors are of one shape, in one place, and built with what gives them |
| [0059](0059-a-tile-is-removed-and-a-grid-made-from-its-parts.md) | A tile is removed in one call, and a grid is made from its parts |
| [0060](0060-an-entry-read-is-written-again-as-it-was.md) | An entry read is written again as it was, and names need not be unique |
| [0061](0061-brodo-colino-and-mestolo-are-released-as-1-0-0.md) | brodo, colino and mestolo are released as 1.0.0 |
| [0062](0062-what-rounds-off-1-0-is-added.md) | What rounds off 1.0 is added |
| [0063](0063-topology-analysis-and-morphology-move-to-pentola.md) | Topology analysis and morphology move to a fourth crate, `pentola`, in 2.0 |
| [0064](0064-level-set-operations-join-pentola-and-colino-takes-meshes-in.md) | Operations on level sets join `pentola`, and `colino` is the way meshes come in |
| [0065](0065-a-source-file-is-at-most-800-lines.md) | A source file is at most 500 lines |
| [0066](0066-a-modules-unit-tests-are-a-file-of-their-own.md) | A module's unit tests are a file of their own |
| [0067](0067-the-cache-and-archive-profiles-put-their-directory-last.md) | The cache and archive profiles put their directory last |
| [0068](0068-a-finer-grid-is-laid-as-levels-of-ordinary-grids.md) | A finer grid is laid as levels of ordinary grids |
