# Roadmap

Where the work is, what is next, and what is still open. Rules are in the phase documents;
the design is in [ARCHITECTURE.md](ARCHITECTURE.md); versions are in
[CHANGELOG.md](CHANGELOG.md).

## 1. Status

Overwritten at the end of every unit of work (PLANNING.md §1). History is in git.

- **Done**: P15 released as 2.0.0 (2026-12-11), then the rules, the decision records, the
  documents and the code reviewed (2026-12-12): what held only before 1.0 taken out of the
  rules, TESTING.md V5 retired, CODING.md Rule 16 given an exception for a bounded
  improvement that promises no end, and colino's ASCII STL reader no longer naming
  `usize::MAX` as the place a text cut short ends: released as 2.0.1, tag `v2.0.1` and
  its GitHub release made and the crates published on crates.io by the owner. The owner
  then decided that brodo builds no viewer, `piatto` (ADR-0018's amendment of 2026-12-12),
  and that a source file is at most 800 lines (CODING.md Rule 23, ADR-0065): the seven files
  over it were cut into files by role, their API unchanged (2026-12-13); and that a
  module's unit tests are a file of their own, its `tests.rs` (TESTING.md T1, ADR-0066),
  to which the 40 test modules moved, and the limit lowered to 500 lines for the coding
  agents that read a file whole (ADR-0065's amendment), the six files over it cut by role
  (2026-12-13).
- **Next**: P16 (§2), opened by the owner on 2026-12-12: the closing items, T14's survey
  first. Done: issue 33, every setting a struct (ADR-0035's amendment of
  2026-12-13, 2026-12-13); issue 35, values' extremes by a total order, along each axis
  for 26-connectivity (ADR-0025's amendment of 2026-12-13, 2026-12-13); issue 34, a
  leaf's neighbours in 112 bytes, `neighbours` returning them by value (ADR-0014's
  amendment of 2026-12-13, 2026-12-13); and issue 37, the cache and archive profiles at
  version 3, the directory last (ADR-0067, 2026-12-14); `mestolo`'s `help` refusing a
  name that is no command's (ADR-0050's amendment of 2026-12-14, 2026-12-14); and T14's
  survey (2026-12-14), whose three gaps the owner took before 3.0.0: mestolo reading a
  pipe, `-` for standard input and output, and a format version chosen by
  `--format-version` and told by `info`, `CacheFile::version` and `Listing::version`
  (ADR-0050's and ADR-0067's amendments of 2026-12-14); and a review of what only a
  major release can change (2026-12-14), whose seven findings the owner took: zerocopy
  out of `Value`'s bounds, colino's `Limits` without `Default`, settings by reference and
  not `Copy` (CODING.md Rule 22), the versions read as `Version`s, `label`'s and
  `flood_fill`'s condition `Sync`, a view's numbers the topology's, and `Offset` in
  `topology` (ADR-0014's, ADR-0026's, ADR-0029's, ADR-0035's, ADR-0042's and ADR-0067's
  amendments of 2026-12-14); and a finished spike keeping its report and output, not its
  code, its report naming the commit it ran at (ADR-0001's amendment of 2026-12-14); and
  the retrospective and refactoring begun (2026-12-14): a review's findings fixed, the
  archive fuzz target reaching every grid of a version 3 archive and the `.vdb` one
  reading every value type, a pipe's limit below its first bytes refusing it as a file's
  does, one large value drawn, `Sdf::from_entry` checking before thawing, an SDF of tiles
  alone summed about its first, an STL loop's extra corners counted, not kept, and the
  code the milestone changed refactored; and the retrospective's proposals decided by the
  owner (2026-12-14): `### Breaking` read against the code and `cargo semver-checks`
  before a version (TESTING.md V3, ADR-0011's amendment of 2026-12-14), a fuzz target
  shown to reach what it reads (T6), and one input reaching a reader two ways tested
  through both (T16, ADR-0020's amendment of 2026-12-14). The readers with two ways in
  surveyed against T16 (2026-12-14), a test of each added at its limits' edges
  (`crates/brodo/tests/two_ways.rs`, `crates/colino/tests/two_ways.rs`): colino's
  `threemf::from_bytes` refused a package longer than its limit, as the other readers do;
  brodo's `read_region` and `vdb::read` count at a path what they read as well as what
  they make, which bytes in memory do not, so that the two ways refuse alike only where
  that count does not decide, as T16 says since (ADR-0020's amendment of 2026-12-15).
  And the four findings that changed a promise taken (2026-12-15): `--version` and
  `--skip-unsupported` refusing what they do not take, `run` checking a `Command` as
  `parse` does (ADR-0050's amendments of 2026-12-15), and `colino::stl::write` replacing
  its file whole through brodo's `cache::replace_file` (ADR-0055's amendment of
  2026-12-15): the retrospective and refactoring done. Then the closing checks the owner
  chose (2026-12-15): each of the nine fuzz targets 900 s with no finding (TESTING.md
  T6), every `miri_*` test passing under Miri (T7), and the workspace's mutation run on
  GitHub Actions (run 49493877073) reporting all 6536 mutants, its 22 missed killed by
  tests, taken away with code that decided nothing, or excluded as `[same]` (T11,
  ADR-0023). Then a review of what would need a MAJOR after 3.0.0 (2026-12-16), whose
  findings the owner decided: `mestolo info` may gain lines in a MINOR (ADR-0050's
  amendment of 2026-12-16), `Crossing` made by `Crossing::new` (ADR-0035's amendment of
  2026-12-16), and issue 36 kept for a MAJOR, a format version raised only so (TESTING.md
  V6). Then a review of the whole code before 3.0.0 (2026-12-16), its findings fixed as
  the owner decided, each with a test that failed before it: a view naming a tile by its
  place, a frozen grid's padding refused, the room a source is read into bounded,
  colino's conversion holding each cell once a thread, Hermite data's crossings at a
  mesh's edges, an SDF's values checked, a void of the background found, offsets and
  labelling taking time as their regions do, the request to label lone leaves faster
  among them, and mestolo naming the grids it leaves out (ADR-0013's, ADR-0023's,
  ADR-0026's, ADR-0027's, ADR-0030's, ADR-0038's, ADR-0042's, ADR-0047's, ADR-0050's and
  ADR-0064's amendments of 2026-12-16); the seven readers they touched fuzzed 900 s each
  with no finding, and the mutation run of the files they touched (run 49750943313) its
  44 missed killed, taken away or excluded as `[same]`. P16's closing checks are done,
  and the version is 3.0.0 (2026-12-16). Its tag, GitHub release and publication on
  crates.io follow (TESTING.md V4). Issue 36 stays held (§4).

## 2. Milestones

Named after the project group's phases (ADR-0011); the checks a milestone closes with are
TESTING.md §2's and its checklist lists them (ADR-0033). A closed milestone leaves this
file: what it brought is in its version's CHANGELOG.md section, and its checklist in git,
in this file as of `53f69d5` (P0 to P9), `711cf5b` (P10), `e27fd49` (P11), `6f1140a`
(P12), `f0a9c44` (P13), `4d22b4a` (P14) and `5e49eb5` (P15).

| Milestone | Version | Closed |
| :--- | :--- | :--- |
| P0, the repository with its rules | 0.1.0 | 2026-10-16 |
| P1, `brodo` | 0.2.0 | 2026-10-17 |
| P2, `colino` | 0.3.0 | 2026-10-22 |
| P3, R11: triangle groups and Hermite data | 0.4.0 | 2026-10-25 |
| P4, the public API, before it grows | 0.5.0 | 2026-10-25 |
| P5, colino: a sign without orientation, thin places, costs | 0.6.0 | 2026-10-28 |
| P6, brodo: archives and quantisation | 0.7.0 | 2026-10-31 |
| P7, brodo: OpenVDB files | 0.8.0 | 2026-11-02 |
| The reviews after P7, no milestone | 0.8.1, 0.8.2 | 2026-11-02 |
| P8, looking inside, and the formats settled | 0.9.0 | 2026-11-04 |
| P9, 1.0 on crates.io | 1.0.0 | 2026-11-08 |
| P10, rounding off 1.0 | 1.1.0 | 2026-11-09 |
| P11, a view's leaves and tiles without thawing | 1.2.0 | 2026-11-10 |
| P12, picking a grid, and fields between topologies | 1.3.0 | 2026-11-12 |
| A fix of 1.3.0, no milestone | 1.3.1 | 2026-11-18 |
| P13, reading only what is needed, and rounding off the issues | 1.4.0 | 2026-11-18 |
| P14, speed and memory, outputs unchanged | 1.5.0 | 2026-12-08 |
| P15, `pentola`, SAH split, and 2.0.0 | 2.0.0 | 2026-12-11 |
| A fix of 2.0.0, no milestone | 2.0.1 | 2026-12-12 |
| P16, settings as structs, a smaller manifest, writers needing no count, and 3.0.0 | 3.0.0 | 2026-12-16 |

### P16 — settings as structs, a smaller manifest, value morphology by axis, writers needing no count, and 3.0.0

Opened by the owner on 2026-12-12, for a MAJOR: brodo's and pentola's published functions
take their settings as structs ([Issue 33](https://github.com/akahmys/brodo/issues/33)),
a leaf's table of neighbours is made smaller
([Issue 34](https://github.com/akahmys/brodo/issues/34)), values are dilated and eroded
along each axis in turn ([Issue 35](https://github.com/akahmys/brodo/issues/35)), and the
cache and archive profiles put their directory last, so that a writer takes no count of
entries ([Issue 37](https://github.com/akahmys/brodo/issues/37)); `owner-approved` checked
2026-12-12 for each. Issue 36, a smaller archive codec, stays in "Next MAJOR" until
`ruzstd` compresses above its fastest level (§4).

- [x] Issue 33: ADR-0035 amended, the owner deciding which arguments are settings; the
      readers taking `limit` (and `.vdb`'s `unit` and `name`), the archive writers taking
      an `Encoding`, and pentola's morphology taking `Connectivity` given structs as
      colino's `Limits` and `Options` are, their `_with` and `_named` variants folded in;
      every reference test passing with only its calls changed
- [x] Issue 35: the speed of the 27-voxel maximum against one along each axis measured
      first, for 26-connectivity, which alone is separable; ADR-0025 amended with which
      NaN, and which of +0 and −0, a voxel ends with; a reference test against the
      27-voxel maximum on random values with NaNs and signed zeros
- [x] Issue 34: a topology's memory a leaf and `Location`'s size measured first;
      ADR-0014 amended with the table's encoding and what `neighbours` returns;
      `manifest_reference` passing unchanged but for that return, and the benchmark items
      on gather and the Euler characteristic held to their baselines
- [x] Issue 37: ADR-0038 amended, or an ADR of its own, with the owner deciding that the
      archive profile's version is raised again when issue 36 lands; docs/formats.md §3,
      §4 and §8 at version 3, the directory last; `Writer::create` taking no count and
      `EntryCount` removed; version 2 still read and written on request (TESTING.md V6);
      committed version 3 test vectors (docs/formats.md §7), a write to a pipe, and the
      version 3 readers fuzzed
- [x] `mestolo`'s `help` refusing a command name it does not know, as any argument it
      does not take is refused (ADR-0050 amended)
- [x] T14 API survey across all four crates and `mestolo`'s command line (TESTING.md T14):
      the gaps found taken (ADR-0050's and ADR-0067's amendments of 2026-12-14)
- [x] A review of what only a major release can change, its findings taken
      (ADR-0014's, ADR-0026's, ADR-0029's, ADR-0035's, ADR-0042's and ADR-0067's
      amendments of 2026-12-14)
- [x] The retrospective and refactoring (PLANNING.md §7)
- [x] Closing checks chosen by the owner, fuzzing (TESTING.md T6) among them since
      untrusted-input readers change
- [x] A review of the whole code, its findings fixed, fuzzed and mutation-tested
      (2026-12-16; §1)
- [x] Version 3.0.0 of every crate, CHANGELOG.md telling a user each changed signature,
      the bytes of version 3 and how to write version 2 (TESTING.md V2–V4)

## 3. Open questions and spikes

Each question is answered by a spike's measurement and an ADR, never in passing by an
implementation (PLANNING.md §2). None is open.

Questions decided "not now", each revisited only when what it names happens:

| # | Question | Decision |
| :--- | :--- | :--- |
| B-019 | Does `colino` move to a repository of its own? | Not now (owner, 2026-10-23; ADR-0012): changes span the crates, as P3's Hermite format and producer did, and a split would duplicate the rules and their audit and take colino's tests out of the gate. Every crate is published to crates.io from this repository (owner, 2026-10-29). A split waits for colino needing what brodo's rules forbid, or for others maintaining it, and is then a milestone of its own that gives colino its own rules, audit and CI (owner, 2026-10-29, kept at 1.0 on 2026-11-04) |
| B-018 | Does model checking with Kani join the closing checks? | Not now (owner, 2026-10-23, kept 2026-11-02 and at 1.0 on 2026-11-04): it fits only integer bit work and `view.rs`'s small helpers, already fuzzed and mutation-tested, and cannot reach rayon or the memory mapping; the defects found up to then were numeric and in design claims. Revisited by a spike if Miri-unreachable unsafe code grows, or an integer coordinate bug escapes the tests |
| B-031 | Does brodo hold a field's frames over time in one file? | Not now (owner, 2026-11-19, from a study in the session against 1.4.0): a sequence of files, one frame each, already works, each frame replaced whole by the writer, topologies shared by `thaw_on` and moved between by `Remap::between`, a time kept in `GridMeta::extra`. One file of many frames would need a format version written without a count of entries and its directory last (ADR-0038), recovery from a file cut short, a new untrusted reader, and decoding back to a key frame on a random read. It pays only if coding along time, an exclusive or with the frame before compressed by LZ4, stores real sequences much smaller than LZ4 frame by frame; sharing a topology saves about 3 % of an `f32` field by its leaves' masks alone. Measured by nothing. A structural identity in place of the stamp was rejected: a leaf removed and made again leaves the structure as it was, so an unremapped field would keep the removed leaf's values silently (ADR-0014). Revisited when a user asks for frames in one file, or when issue 36 measures codes along time; a writer needing no count is [Issue 37](https://github.com/akahmys/brodo/issues/37), a format with the directory last, held for the next MAJOR |

Questions answered, each by its spike and ADR:

- `spikes/remap/`: B-001 and B-008 (ADR-0014)
- `spikes/rootsparse/`: B-025, the root's empty regions without a grid (ADR-0013's
  amendment of 2026-11-11)
- `spikes/merge/`: B-010 (ADR-0014)
- `spikes/ghost/`: B-002, one to three layers (ADR-0015)
- `spikes/threads/`: B-014, rayon kept (ADR-0015)
- `spikes/archive/`: B-005, `lz4_flex` (ADR-0016)
- `spikes/quantise/`: value quantisation in the archive (ADR-0016's amendment on quantised
  values)
- `spikes/region/`: reading a region of an archive (ADR-0016's amendment on a region)
- `spikes/chunkread/`: B-027, a region and a listing read from only the bytes they need
  (ADR-0016's amendment of 2026-11-16)
- `spikes/entryread/`: B-032, a whole read at a path one entry at a time (ADR-0016's
  amendment of 2026-11-28)
- `spikes/farfield/`: B-028, the winding number's far-field term contracted once per node
  (ADR-0027's amendment of 2026-12-03)
- `spikes/rangecode/`: B-029, no encoding by range in 16 bits nor by differences along
  rows (ADR-0016's amendment of 2026-12-03)
- `spikes/sah/`: B-030, colino's tree cut by surface area, in 2.0.0 (ADR-0027's
  amendment of 2026-12-03)
- `spikes/vtk/`: B-012 (ADR-0018)
- `spikes/bench/`: B-007 (ADR-0019)
- `spikes/parvar/`: B-024, a benchmark on the performance cores (ADR-0019)
- `spikes/updrift/`: B-026, the leaf-parallel update's drift between sessions (ADR-0019's
  amendment of 2026-11-12)
- `spikes/codegen/`: B-033, the benchmarks built in one codegen unit (ADR-0019's amendment
  of 2026-12-06)
- `spikes/mutants/`: the audit review's proposal C (ADR-0023)
- `spikes/dilate/`: B-011, no mask (ADR-0025)
- `spikes/sign/`: B-016 (ADR-0027)
- `spikes/thin/` and `spikes/recheck/`: B-020 (ADR-0028)
- `spikes/value/`: B-017 (ADR-0029)
- `spikes/thawmemory/`: the memory mestolo's thawing makes (ADR-0050)
- `spikes/hermitesparse/`: B-023, Hermite data held sparsely (ADR-0051)
- No spike: B-006, by measurement of `vdb-rs`'s dependencies (ADR-0045)
- `spikes/vdb/`: the writing step (ADR-0046)
- `spikes/vdbvec/`: vector, `u8` and `u32` grids in `.vdb` files (ADR-0046's amendment on
  vector grids, ADR-0047)
- `spikes/vdbread/`: the reading step (ADR-0047)
- `spikes/vdbmemory/`: the memory `vdb::read` makes (ADR-0047's amendment of 2026-11-02)
- `spikes/vdbclass/`: a `.vdb` level set read as an SDF (ADR-0047's amendment of
  2026-11-06)
- No spike: B-003 and B-004, both no, questions of scope (ADR-0012's amendment of
  2026-11-02)

No spike is running.

## 4. Administrative items still open

- The repository is public, since 2026-10-25 (the owner; ADR-0034). Kept so: every author
  and committer the noreply address, no path into a home directory and no name of the
  owner's local list of forbidden sources in any commit (the gate's S1 step, ADR-0034),
  the gate's history scans passing, `main` protected against force pushes and deletion,
  and workflows from an outside contributor's pull request held for approval. Patents and
  licences were judged by the owner on a preliminary search (ADR-0007), and again for
  crates.io, unchanged (2026-11-04); they are asked again when the form of distribution
  changes.
- `scripts/hooks/provenance_guard.py` blocks a spike's C++ `#include` of OpenVDB's main
  header, a path naming OpenVDB at no tag, though building against the installed library
  reads none of its source; `spikes/vdbclass/`'s line was added by the owner by hand
  (2026-11-06). Letting such a line pass is a change to a rule, the owner's to decide
  (AGENTS.md, "Changing the rules"), with ADR-0044 amended and the check shown to fire.
- A gap T14's survey found before 2.0.0 (2026-12-10) that a later MINOR adds without
  breaking a user, the owner deciding to record it (2026-12-10): Hermite data carried
  through pentola's offsets, Booleans and shells, so that the result of an operation can
  be meshed by Dual Contouring with its sharp edges; the operations give an SDF alone.
- A consideration for the future, recorded by the owner (2026-12-10), outside
  ARCHITECTURE.md §1's scope (AGENTS.md S4): transferring a grid to GPU buffers, its tree
  and its values, with the leaves an edit changes sent again rather than the whole grid.
  Neither planned nor decided.
- A change that breaks a user, held for a later MAJOR, since the workspace crates share
  one version (TESTING.md V1): issue 36 of the milestone "Next MAJOR", a smaller archive
  codec, once `ruzstd` implements levels above its fastest (0.9.1 does not, nor its
  repository on 2026-12-12; ADR-0016, 2026-10-29). The milestone's other issues are
  P16's (§2).
- Requests from users. Held until one asks: a measure of wall thickness on an SDF, the
  Euclidean depth of each voxel or a local thickness on the medial axis, for a user to
  compare with a thickness of their own, the brought-in check of a minimum left out
  (ADR-0064, amended 2026-12-09); merging into a root tile (ADR-0014); a public way to
  read a bare frozen buffer, a file of its own, into an aligned buffer, which only tests
  now do (P5's review, S1, 2026-10-27); a bound on a conversion's leaves, refused with a
  typed error before memory runs out, where now the caller bounds the cost by choosing h
  (the review of the promises, 2026-10-28). From a user keeping time-stepped fields on
  brodo's tree (2026-10-20), beside its requests met, answered or declined:
  - Asked, not requested: grids of several resolutions with a defined relation between
    coarse and fine voxels. The design does not decide it: a cache file holds several
    grids, each with its own affine transform, and nothing relates their voxels. The owner
    expects it to be requested, a finer grid where a coarse one is not enough (2026-11-04);
    when it is, a spike and an ADR decide it, on a narrow-band SDF among its cases. An
    agent's reading of the design (2026-11-04), measured by nothing: levels of ordinary
    grids, each half the voxel size of the one above, a fine grid refining whole leaves,
    since a leaf has no per-voxel active state. Open: whether a coarse grid keeps its
    leaves under a fine one, since without them a sparse fine level reads its background
    where a coarse tile held the inside, the SDF's sign wrong; how a level is placed at
    voxel corners or centres, the second's offset not exact in `f64`; a band of coarser
    leaves round each level, so that a gather meets one level only; ghost values from a
    coarser level, which need interpolation, a solver's choice (AGENTS.md S4); an edit
    that moves leaves between levels at once; coarse tiles under fine leaves; fine
    coordinates within `i32`; and the check of a set of levels read as untrusted, its
    cost, its limit and its fuzz target (TESTING.md T6). Whether it is within
    ARCHITECTURE.md §1 is the owner's.
  From a user building cut cells on brodo's grid (2026-10-20), its request R11 accepted
  (ADR-0030):
  - Held until asked: a per-triangle table in the cache file, for exact `f64` crossings;
    every crossing along an edge, which the user measured at 0.3 to 1.2 % of crossed
    edges on a turned box (2026-10-20).
