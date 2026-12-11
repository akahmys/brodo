# Roadmap

Where the work is, what is next, and what is still open. Rules are in the phase documents;
the design is in [ARCHITECTURE.md](ARCHITECTURE.md); versions are in
[CHANGELOG.md](CHANGELOG.md).

## 1. Status

Overwritten at the end of every unit of work (PLANNING.md §1). History is in git.

- **Done**: the closing checks: every `miri_*` test passes under Miri (TESTING.md T7),
  pentola's report on a slab moved within one leaf to finish, and the workspace's
  mutation run on GitHub Actions misses none, its last timeout, in colino's tree, now
  caught (T11; runs 48647983083 and 48729166665, 2026-12-11).
- **Next**: P15's closing checks are done, and the version is 2.0.0. Its tag, GitHub
  release and publication on crates.io follow (TESTING.md V4), pentola's for the first
  time.

## 2. Milestones

Named after the project group's phases (ADR-0011); the checks a milestone closes with are
TESTING.md §2's and its checklist lists them (ADR-0033). A closed milestone leaves this
file: what it brought is in its version's CHANGELOG.md section, and its checklist in git,
in this file as of `53f69d5` (P0 to P9), `711cf5b` (P10), `e27fd49` (P11), `6f1140a`
(P12), `f0a9c44` (P13) and `4d22b4a` (P14).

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

### P15 — `pentola`, SAH split, and 2.0.0

Opened by the owner on 2026-12-08: topology analysis and morphology move from brodo to a
fourth crate, `pentola` (ADR-0063), `AnalysisError::TooSpread` is removed
([Issue 32](https://github.com/akahmys/brodo/issues/32), `owner-approved` checked
2026-12-08), colino's tree cuts by surface area (B-030, ADR-0027's amendment of
2026-12-03, [Issue 29](https://github.com/akahmys/brodo/issues/29)), and mestolo's `info`
output and command options are updated
([Issue 30](https://github.com/akahmys/brodo/issues/30) and
[Issue 31](https://github.com/akahmys/brodo/issues/31), `owner-approved` checked
2026-12-08; ADR-0050). Operations on level sets of the owner's own, brought in on
2026-12-08, join `pentola`, and colino becomes the way meshes come in (ADR-0064).

- [x] ADR-0063 accepted by the owner, ADR-0012 amended to name it
- [x] brodo's internals that `pentola` needs given as public items under `#[doc(hidden)]`
- [x] `analysis` and `morphology` moved whole to `pentola` with `AnalysisError::TooSpread`
      removed (issue 32), with their tests, PROVENANCE.md rows, mutant exclusions and
      benchmark items; every reference test passing unchanged but for the crate it calls,
      and each moved item held to its brodo baseline
- [x] colino depending on `pentola`; ARCHITECTURE.md §1, §2 and §4.5 naming it
- [x] ADR-0064 accepted by the owner, ADR-0012 and ADR-0063 amended to name it, B-003
      answered by it; ARCHITECTURE.md follows each step as it lands
- [x] The order `brodo`, `colino`, `pentola`, `mestolo`: colino's topology report and
      check of thin places moved to `pentola` with their tests, rows and benchmark items;
      colino depending on brodo alone; its tree of boxes, distances, intersections and
      winding number given to `pentola` as items under `#[doc(hidden)]`
- [x] colino writing binary STL, from the owner's code brought in on 2026-12-08
- [x] The brought-in grid operations' base in `pentola`: the `Sdf` type, `SdfError`, and
      a grid's zero set as a colino `Mesh` by surface nets; no sources, `Dual`, `Probe`
      or `Sens`, and no word of the original project (ADR-0064 and its amendment of
      2026-12-09)
- [x] Booleans: hard, blended by a rolling ball and chamfered, an upper node's tiles split
      and a root's refused (ADR-0064, amended 2026-12-09)
- [x] Hermite data's surface by Dual Contouring (Ju et al. 2002) with its repair of
      self-intersections; colino's nearest-point search kept, by a benchmark of both
      (ADR-0064, amended 2026-12-09)
- [x] Offsets, openings and closings, Hermite data taken if given, surface nets otherwise
      (ADR-0064, amended 2026-12-09)
- [x] Shells, the cavity's tiles removed (ADR-0064, amended 2026-12-09)
- [x] Mass properties and closed voids (no minimum wall thickness: ADR-0064's amendment
      of 2026-12-09)
- [x] colino's `Bvh::new` cutting each node by the surface area heuristic, binned by 16,
      as `spikes/sah/sah.patch` (issue 29), with a test holding the cut to its least cost
      on known cases, and colino's benchmark items held to their baselines, an item on a
      mesh of thin triangles added first
- [x] mestolo's `info` showing Hermite data and an archive's encodings (issue 30), and
      command options moved out of `Output` into `#[non_exhaustive]` option structs per
      `Command` variant, keeping the library API (issue 31, ADR-0050 amended)
- [x] T14 API survey across all four crates and `mestolo`'s command line (TESTING.md T14)
- [x] The retrospective and refactoring (PLANNING.md §7)
- [x] Closing checks chosen by the owner: Miri (TESTING.md T7) and mutation testing
      (TESTING.md T11); fuzzing (T6) omitted as no untrusted-input parser changes
- [x] Version 2.0.0 of every crate, CHANGELOG.md telling a user each moved path, each
      breaking API or output change, and the bytes the cut by surface area may change,
      signs and Hermite data by winding number near w = 1/2 on open meshes (TESTING.md
      V2–V4)

### Held — `piatto`

Not built for now (owner, 2026-10-24; ADR-0018; §3, B-021). If it is, then:

- [ ] Its dependencies approved and measured against CODING.md Rules 12 and 13 on every
      target (§4); B-013 answered first
- [ ] The first version, and no more (ARCHITECTURE.md §6.2): an isosurface by ray marching,
      a slice moved by the user, a choice of grid; a library and a thin windowed program
- [ ] A `GridView` buffer read on the GPU as it is (TESTING.md §1); what cannot be read is
      recorded as a question on the frozen layout

## 3. Open questions and spikes

Each question is answered by a spike's measurement and an ADR, never in passing by an
implementation (PLANNING.md §2). None is open.

Questions decided "not now", each revisited only when what it names happens:

| # | Question | Decision |
| :--- | :--- | :--- |
| B-019 | Does `colino` move to a repository of its own? | Not now (owner, 2026-10-23; ADR-0012 keeps two crates in one repository): changes span both, as P3's Hermite format and producer did, and before 1.0 a split would turn each into two releases, duplicate the rules and their audit, and take colino's tests out of brodo's gate. Revisited when brodo's API and formats settle (1.0), both are on crates.io, colino needs what brodo's rules forbid, or others maintain it. Publishing does not split them: both crates are published from this repository (owner, 2026-10-29). A split waits for colino needing what brodo's rules forbid, or for others maintaining it, and is then a milestone of its own that gives colino its own rules, audit and CI (owner, 2026-10-29). Kept before 1.0 (owner, 2026-11-04) |
| B-021 | Does brodo build `piatto`? | Not now (owner, 2026-10-24; ADR-0018): no user has asked for a viewer, the slice as PNG and VTK for ParaView serve checking, `.vdb` from P7 would open in common tools, and a GPU, window and GUI stack is costly. Revisited when a user asks for a viewer or for drawing to embed, or grids too large for VTK and `.vdb` must be looked at |
| B-013 | Which crates handle `piatto`'s window, input and GUI parts? | Left with B-021: `winit` and `egui`, to be measured against Rules 12 and 13 if `piatto` is built (ADR-0018) |
| B-018 | Does model checking with Kani join the closing checks? | Not now (owner, 2026-10-23, kept 2026-11-02 and before 1.0 on 2026-11-04): it fits only integer bit work and `view.rs`'s small helpers, already fuzzed and mutation-tested, and cannot reach rayon or the memory mapping; this milestone's defects were numeric and in design claims. Revisited by a spike if Miri-unreachable unsafe code grows, an integer coordinate bug escapes the tests, or before 1.0 |
| B-031 | Does brodo hold a field's frames over time in one file? | Not now (owner, 2026-11-19, from a study in the session against 1.4.0): a sequence of files, one frame each, already works, each frame replaced whole by the writer, topologies shared by `thaw_on` and moved between by `Remap::between`, a time kept in `GridMeta::extra`. One file of many frames would need a format version written without a count of entries and its directory last (ADR-0038), recovery from a file cut short, a new untrusted reader, and decoding back to a key frame on a random read. It pays only if coding along time, an exclusive or with the frame before compressed by LZ4, stores real sequences much smaller than LZ4 frame by frame; sharing a topology saves about 3 % of an `f32` field by its leaves' masks alone. Measured by nothing. A structural identity in place of the stamp was rejected: a leaf removed and made again leaves the structure as it was, so an unremapped field would keep the removed leaf's values silently (ADR-0014). Revisited when a user asks for frames in one file, or when B-029's spike or issue 36 measures codes along time; a writer needing no count is [Issue 37](https://github.com/akahmys/brodo/issues/37), a format with the directory last, held for the next MAJOR |

Questions answered, each by its spike and ADR:

- `spikes/remap/`: B-001 and B-008 (ADR-0014)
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
- No spike: B-006, by measurement of `vdb-rs`'s dependencies (ADR-0045)
- `spikes/vdb/`: the writing step (ADR-0046)
- `spikes/vdbread/`: the reading step (ADR-0047)
- `spikes/vdbmemory/`: the memory `vdb::read` makes (ADR-0047's amendment of 2026-11-02)
- `spikes/vdbclass/`: a `.vdb` level set read as an SDF (ADR-0047's amendment of
  2026-11-06)
- No spike: B-003 and B-004, both no, questions of scope (ADR-0012's amendment of
  2026-11-02)

No spike is running.

## 4. Administrative items still open

- Dependencies, each to be approved before it is added (CODING.md Rule 20): after
  P1, for `piatto` if it is built: a GPU, window and GUI stack (B-013).
- The repository is public, since 2026-10-25 (the owner; ADR-0034). Kept so: every
  author and committer the noreply address, no path into a home directory and no name of
  the owner's local list of forbidden sources in any commit (the gate's S1 step, ADR-0034), the gate's history scans passing, `main`
  protected against force pushes and deletion, and workflows from an outside
  contributor's pull request held for approval. Patents and licences were judged by the
  owner on a preliminary search (ADR-0007), and again for crates.io, unchanged
  (2026-11-04); they are asked again when the form of distribution changes.
- `scripts/hooks/provenance_guard.py` blocks a spike's C++ `#include` of OpenVDB's main
  header, a path naming OpenVDB at no tag, though building against the installed library
  reads none of its source; `spikes/vdbclass/`'s line was added by the owner by hand
  (2026-11-06). Letting such a line pass is a change to a rule, the owner's to decide
  (AGENTS.md, "Changing the rules"), with ADR-0044 amended and the check shown to fire.
- Gaps T14's survey found before 1.0 that a later MINOR adds without breaking a user
  (2026-11-05), split by the owner (2026-11-08): those that round off what is there were
  P10's, released in 1.1.0; those that add a capability are GitHub issues 1 to 12, taken as any issue
  is (AGENTS.md S5).
- A gap T14's survey found before 2.0.0 (2026-12-10) that a later MINOR adds without
  breaking a user, the owner deciding to record it (2026-12-10): Hermite data carried
  through pentola's offsets, Booleans and shells, so that the result of an operation can
  be meshed by Dual Contouring with its sharp edges; the operations give an SDF alone.
- A consideration for the future, recorded by the owner (2026-12-10), outside
  ARCHITECTURE.md §1's scope (AGENTS.md S4): transferring a grid to GPU buffers, its tree
  and its values, with the leaves an edit changes sent again rather than the whole grid.
  Neither planned nor decided.
- Changes that break a user, held for a later MAJOR made for a reason of its own, since
  the workspace crates share one version (TESTING.md V1): the remaining GitHub issues of
  the milestone "Next MAJOR", issues 33 to 37 (the owner, 2026-11-18, 2026-11-19 and
  2026-12-08), among them a smaller archive codec once `ruzstd` implements levels above
  its fastest (0.9.1 does not; ADR-0016, 2026-10-29).
- Requests from users. Held until one asks: a measure of wall thickness on an SDF, the
  Euclidean depth of each voxel or a local thickness on the medial axis, for a user to
  compare with a thickness of their own, the brought-in check of a minimum left out
  (ADR-0064, amended 2026-12-09); merging into a root tile (ADR-0014);
  labelling many lone leaves faster, each one's upper node costing `label` about 1.3 ms
  and 0.4 MiB of empty places under 6-connectivity (`spikes/rootsparse/REPORT.md`,
  Finding 5; ADR-0013); a public
  way to read a bare frozen buffer, a file of its own, into an aligned buffer, which only
  tests now do (P5's review, S1, 2026-10-27); a bound on a conversion's leaves, refused
  with a typed error before memory runs out, where now the caller bounds the cost by
  choosing h (the review of the promises, 2026-10-28). From a
  user keeping time-stepped fields on brodo's tree, received 2026-10-20 against v0.2.0,
  highest priority first, each with its proposed answer:
  - R2, `[f64; 3]` as a value type, frozen files included: done (ADR-0029).
  - R9, ghost data up to three voxels away: done, `gather_wide`, one to three layers,
    decided by B-002's spike (ADR-0015); reads beyond the window through `ValueAccessor`.
  - R4, two dimensions: answered, no mode of its own; a grid one leaf thick is the
    supported way and is not expected to change (ARCHITECTURE.md §1, ADR-0012).
  - R8, splitting every tile in a region in one edit: answered, met by `split_tile` per leaf
    origin within one `TopologyEditor`, one `Remap` at `commit`; shown by a test and
    documented (ARCHITECTURE.md §4.2). An operation of its own only if a benchmark shows
    the calls cost.
  - R7, vector fields in VTK output: done, `[f32; 3]` and `[f64; 3]` as three-component
    `Vectors` (ADR-0018).
  - R10, several fields of one leaf gathered at once: declined. Looking up the neighbours
    took 1.2 to 2.9 % of a gather, and sharing it gained nothing beyond the pairs' spread
    (`spikes/ghost/REPORT.md`, ADR-0015).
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
  From a user building cut cells on brodo's grid, received 2026-10-20, answered the same
  day:
  - R11, a group per triangle read from OBJ, STL and 3MF, and Hermite data on the corners
    of an SDF's voxels (signs, and per crossed edge a fraction, normal and group):
    accepted, ADR-0030, stored as `f32`, `[f32; 3]`, `u32` and `u8` fields.
  - Held until asked: a per-triangle table in the cache file, for exact `f64` crossings;
    every crossing along an edge, which the user measured at 0.3 to 1.2 % of crossed
    edges on a turned box (2026-10-20).
  From a user's solver reading callers' cache files as untrusted, received 2026-10-26
  against v0.5.0:
  - R12, a grid read from a cache file turned back into an owned topology and field, at a
    cost that follows the file, not the grid's bounds: accepted, ADR-0042, `GridView::thaw`,
    `thaw_on` and a public `same_topology`, in 0.6.0.
