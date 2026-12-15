# ADR-0035: The public API is shaped to grow without breaking users

- **Status**: Amended
- **Date**: 2026-10-25

## Context

P4 reviews what brodo and colino show before P5 adds to colino's options and report
(ROADMAP.md §2). The API as it stood (2026-10-25):

- Of 36 public enums, 28 in brodo and 8 in colino, one, `brodo::gather::GhostWidth`, was
  `#[non_exhaustive]`. The other 35 include every error enum, 11 in brodo and 5 in colino,
  so each variant added since P1 broke every `match` over it, as CHANGELOG.md recorded
  again and again.
- 14 structs had public fields: brodo's `GridMeta`, `Slice`, `Image`, `Crossings`,
  `CrossingsView`; colino's `Options`, `Limits`, `Mesh`, `Converted`, `Produced`, `Report`,
  `Region`, `Betti`, `Surface`. A field added to any of them broke code that builds it
  field by field; `Mesh` gaining `groups` in P3 was one such break.
- colino's `bvh`, `distance`, `intersect` and `winding` were public modules, the reference
  tests outside the crate using them.

Measured with two throwaway crates on rustc 1.98.1: from another crate, a
`#[non_exhaustive]` struct cannot be built by a struct expression, even with
`..Default::default()` (E0639), while its public fields can still be read and assigned; a
`#[non_exhaustive]` enum cannot be matched without a wildcard arm (E0004).

## Decision

The owner chose, on 2026-10-25, the recommended option of each point:

- **a. Error enums.** (1) All `#[non_exhaustive]`. (2) As now. *Recommended: (1)*: errors
  grow with every reader and check, and a caller matching them needs a wildcard arm anyway
  to be safe.
- **b. Other enums.** (1) `#[non_exhaustive]` only where variants may be added:
  `Accuracy`, `ColorMap`, `Reference`, `Place`, `Rule`, `Label`; closed sets stay
  exhaustive, so that users' matches over them stay checked: `TileLevel` (the three tile
  levels of the fixed four-level tree, ADR-0013), `Location`, `ViewLocation`,
  `Connectivity`, `Axis`, `Bounds`, `Probe`, `Activation`, `Deactivation`, `NodeKind`,
  `LeafSource`, `TileSource`, `Part`. (2) All of them. *Recommended: (1)*.
- **c. Structs a user reads but never builds** (`Converted`, `Produced`, `Report`,
  `Region`, `Surface`, `Image`): (1) `#[non_exhaustive]`, fields public to read. (2) As
  now. *Recommended: (1)*.
- **d. Structs a user builds** (`Options`, `Limits`, `Mesh`, `GridMeta`, `Slice`):
  (1) `#[non_exhaustive]`, each with a constructor taking what it cannot do without
  (`Options::new(h)`, `Limits::new(triangles, vertices, bytes)`, `Mesh::new(vertices,
  triangles)`, `GridMeta::new(…)`, `Slice::new(…)`), the rest set by assigning its public
  field. (2) Fields private, with a builder. (3) As now. *Recommended: (1)*: it keeps the
  fields readable and assignable, as measured, and costs one constructor each.
- **e. Structs fixed by a format or by mathematics** (`Crossings`, `CrossingsView`, the
  three fields of Hermite data's version 1; `Betti`, three numbers): (1) left exhaustive.
  (2) `#[non_exhaustive]` too. *Recommended: (1)*: a new field there is a new format
  version or a new number, a break by nature.
- **f. colino's building blocks** (`bvh`, `distance`, `intersect`, `winding`): (1) public
  and kept to the same care as the rest. (2) Private to the crate, their reference tests
  moved inside it as unit tests (T2's renames recorded here). (3) Public but
  `#[doc(hidden)]`, promised to no one. *Recommended: (1)*: they parse nothing, so they add
  no attack surface, and a producer of SDFs or Hermite data other than colino may use them;
  `Accuracy` must stay public in any case, being in `Options`.

## Consequences

Every change is breaking once, listed together in CHANGELOG.md for 0.5.0. A test outside
the crates, built against the API as a user would build it, shows that a variant or a
field added later does not break it (P4's acceptance).

## Amendment

- **Date**: 2026-10-25

Building the decision corrected two points of the proposal, within the rule the owner
chose:

- `Label` was listed as an enum that may grow, but a voxel is either in a component or
  excluded, so it stays exhaustive; colino's report matches it whole.
- Expressions that built a struct inline, such as a conversion's options for one call,
  became blocks under assignment alone. `Options`, `Mesh` and `Limits` gained `with_…`
  methods returning a copy with one field changed (`Options::with_origin`, `with_band`,
  `with_accuracy`, `with_unit`; `Mesh::with_unit`, `with_triangles`, `with_groups`;
  `Limits::with_triangles`, `with_vertices`, `with_bytes`), beside their constructors and
  public fields. `Slice::new` and `Image::new` were added for the tests that build them.

## Amendment: the acceptance test

- **Date**: 2026-10-25

`api_growth.rs` in each crate's tests, compiled as a user's crate is, holds P4's
acceptance. Each enum that may grow is matched by naming every variant and a wildcard arm;
each struct a user builds is built by its constructor and set by assignment, and each one a
user reads is read by its fields. Measured: without `#[non_exhaustive]` on `brodo`'s
`Rule` or `colino`'s `Place`, the gate's clippy refused the wildcard as an unreachable
pattern; with a variant added to `MetaError` and a field to `Options`, both tests built and
passed unchanged. With that variant unnamed, clippy's `wildcard_enum_match_arm`, one of the
workspace's lints and not a user's, refused the brodo test, so a variant added later is
added to the test's list too, which keeps the first check true.


## Amendment: hidden items

- **Date**: 2026-11-05

P9's retrospective found `vdb::from_bytes`'s documentation telling a user to write a grid
with `CacheEntry::with_reserved_keys`, hidden by ADR-0057, promising nothing; the gate had
passed, and a survey found it. The owner decided, on 2026-11-05, as proposed: no promise's
home and no other file's doc comment names an item under `#[doc(hidden)]`, which
`scripts/audit/documents.py` checks, by name in backquotes, alone or ending a path, in the
doc comments under `crates/*/src/` but the item's own file's, the crate READMEs,
ARCHITECTURE.md and docs/formats.md. A hidden module, `mestolo`'s, is not held to it. Run
first, it found that documentation alone, which now says only to remove the key.

## Amendment: settings are taken as a struct

- **Date**: 2026-11-17

P13's retrospective compared how the crates take settings. colino takes them one way,
`Options` and `Limits`: `#[non_exhaustive]` structs made by `new` or `Default` and changed
by `with_*`, so that P5 and later added settings without breaking a call. brodo takes them
as arguments and adds a function for each variant: `.vdb`'s `read`, `read_named`,
`from_bytes` and `from_bytes_named`, two axes of settings in four functions, and the
archive's `write` and `write_with`, `to_bytes` and `to_bytes_with`, `push` and
`push_with`, so that a third setting would double them again. mestolo's `Command::Slice`
could not take issue 11's options without breaking a user (ADR-0050).

The owner decided, on 2026-11-17, as proposed: a public function or method added from
1.4.0 on that takes a setting takes its settings as such a struct (CODING.md Rule 22),
unless a family of published functions already takes that setting as an argument, as
brodo's readers take `limit`, so that a family stays one shape. The published functions
are kept, since changing them breaks users (TESTING.md V9); the next MAJOR may reshape them.
Nothing checks it: which argument is a setting is a judgement of review.

## Amendment: the older functions reshaped in 3.0.0

- **Date**: 2026-12-13

Issue 33 asked that the functions published before 1.4.0 take their settings as structs,
which the amendment of 2026-11-17 left to the next MAJOR. P16 is that MAJOR (ROADMAP.md
§2). A survey of the public functions of brodo, colino and pentola (2026-12-13) found the
settings still taken as arguments: the byte `limit` of brodo's readers and of
pentola's `Sdf::from_entry`; `.vdb`'s `unit` and grid `name`, in four functions; the
archive's `Encoding`, in `to_bytes_with`, `write_with` and `Writer::push_with`; and
pentola's `Connectivity` and step count, in its four morphology functions, and
`Connectivity` in `label`, `flood_fill` and `euler`.

The owner decided, on 2026-12-13, as proposed:

- **A byte limit is a struct, `brodo::Limits`**, `#[non_exhaustive]`, made by
  `Limits::new(bytes)` and with no `Default`: how much a reader may take stays the
  caller's choice, as it was. Every reader taking `limit` takes it: `cache::read`, the
  archive's `read`, `from_bytes`, `list`, `read_region` and `region_from_bytes`,
  `GridEntry::thaw`, `vdb::read` and `vdb::from_bytes`, and `Sdf::from_entry`.
- **`.vdb`'s settings are `vdb::Options`**, made by `Options::new(unit, limits)`, the unit
  required since a `.vdb` file holds none, a grid chosen by name with `with_name`.
  `read_named` and `from_bytes_named` are folded into `read` and `from_bytes`.
- **An archive entry's settings are `archive::EntryOptions`**, its encoding, `Exact` by
  `Default`, so that a setting of a codec to come (issue 36) has a place: `Writer::push`,
  `to_bytes` and `write` take one per entry, and `push_with`, `to_bytes_with` and
  `write_with` are folded into them. A file's settings are a `WriteOptions`, taken by the
  cache's and the archive's `Writer::create`, `to_bytes` and `write`; its fields, the
  version written among them, come with issue 37 (TESTING.md V6).
- **Morphology's settings are `Morphology`**, made by `Morphology::new(connectivity,
  steps)`, taken by `dilate`, `erode`, `dilate_values` and `erode_values`, as a shape of
  structuring element or a rule at the border would be added there.
- **`Connectivity` stays an argument of `label`, `flood_fill` and `euler`.** It names
  which labelling or which characteristic is taken, a closed set (point b), not how; a
  struct holding it alone would lengthen every call for nothing.
- **A name, a unit given to a grid, a region read and a gather's width are not
  settings**: they say what a function works on or gives.

CODING.md Rule 22 holds every public function to it from 3.0.0, its exception for the
older families gone; a value naming which operation is done is an argument. Nothing
checks it; review does. The reference tests pass with only their calls changed, and each
crate's `api_growth.rs` builds the new structs as a user's crate does.

## Amendment: settings by reference, and room to run in parallel

- **Date**: 2026-12-14

The review before 3.0.0 found two ways a function would have to break to grow.

Settings were taken two ways: `brodo::Limits`, the cache's and the archive's
`WriteOptions`, `archive::EntryOptions`, `colino::mesh::Limits` and pentola's
`Morphology` by value, each `Copy`; `vdb::Options`, colino's `convert::Options` and
pentola's `csg::Options` and `offset::Options` by reference, the last two `Copy` too. A
`Copy` struct cannot take a field holding memory, a `String` or a `Vec`, without losing
`Copy`, which breaks every call passing it by value: Rule 22's aim, a setting added
without a broken call, held only for settings of numbers. Issue 36's codec is to put its
settings in `EntryOptions`. Passing by reference costs nothing measurable, a call taking
one struct.

`label` and `flood_fill` took their condition as `impl Fn(T) -> bool`, `euler` as `impl
Fn(T) -> bool + Sync`: labelling, the slowest of the three, could not run in parallel
later without adding `Sync`, a break.

The owner decided, on 2026-12-14, as proposed:

- **A setting struct is taken by reference and is not `Copy`**: it derives `Clone`, and
  every public function and method of the four crates working under it takes it as `&`;
  a setting struct holding another, as `vdb::Options` holds `Limits`, is given it by value. `brodo::Limits`,
  both `WriteOptions`, `EntryOptions`, `colino::mesh::Limits`, `Morphology`,
  `csg::Options` and `offset::Options` lose `Copy`; an archive's entries are paired with
  their `EntryOptions` in a slice, as they were. An enum naming a choice within one,
  `Encoding`, `Version`, `Connectivity`, stays `Copy`. CODING.md Rule 22 says so.
- **`label` and `flood_fill` take `impl Fn(T) -> bool + Sync`**, as `euler` does.
- Both are breaks, recorded under CHANGELOG.md's `### Breaking` for 3.0.0.

## Amendment: a crossing made by its constructor

- **Date**: 2026-12-16

The review before 3.0.0 of what would need a later MAJOR found `brodo::hermite::Crossing`
a struct of public fields without `#[non_exhaustive]`, made by a literal in colino, in
pentola and in tests: a field added, as the requests held in ROADMAP.md §4 for exact
crossings or a crossing's triangle could add, would break every caller making one.

The owner decided, on 2026-12-16, as proposed: `Crossing` is `#[non_exhaustive]`, its
fields still public to read and set, and made by `Crossing::new(fraction, normal, group)`.
brodo's `api_growth.rs` builds one so. A break, recorded under CHANGELOG.md's
`### Breaking` for 3.0.0.
