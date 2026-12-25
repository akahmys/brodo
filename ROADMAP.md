# Roadmap

Where the work is, what is next, and what is still open. Rules are in the phase documents;
the design is in [ARCHITECTURE.md](ARCHITECTURE.md); versions are in
[CHANGELOG.md](CHANGELOG.md).

## 1. Status

Overwritten at the end of every unit of work (PLANNING.md §1). History is in git.

- **Done**: P16 released as 3.0.0 (2026-12-16, `6816626`): brodo, colino, pentola and
  mestolo published on crates.io by the owner, tag `v3.0.0` and its GitHub release made,
  and P16's issues (33, 34, 35 and 37) closed (2026-12-17).
- **Opened**: P17 (§2), by the owner on 2026-12-17, from two of §4's items: the guard's
  `#include` line and Hermite data through pentola's operations, the second's question
  B-034 open (§3); issues 38 to 41 joined it on 2026-12-24, by the owner.
- **Done in P17**: issue 38, an inside voxel on the surface's mesh kept inside by an
  offset (ADR-0064's amendment of 2026-12-24). With it, pentola's benchmark `erode`
  recorded again by the owner's decision, 10.26 to 12.26 ms, its code unchanged; what
  puts it in one of two states about 15 % apart is not found (ADR-0019's amendment of
  2026-12-24). Issue 41, each crossing's group carried to its triangles by Dual
  Contouring (ADR-0064's second amendment of 2026-12-24). Issue 40, Dual Contouring
  without its repair, and offsets, openings, closings and shells measured from that
  mesh, the owner deciding that a MINOR may change their values (ADR-0064's third
  amendment of 2026-12-24). Issue 39, the search for a surface's nearest point public,
  bounded, and taken by offsets and shells (ADR-0064's amendment of 2026-12-25).
- **Hermite data through pentola's operations** (2026-12-25): B-034 answered by
  `spikes/hermiteops/` and ADR-0064's second amendment of that day, and
  `pentola::solid::Solid` made as the owner decided. With it `opening` and `closing`, given
  Hermite data, mended for a radius below about a third of a voxel, where they were wrong by
  up to about a voxel, in 3.0.0 too.
- **The guard's `#include` line** (2026-12-25): the one of OpenVDB's main header passes in a
  spike's C++, as the owner decided (ADR-0044's amendment of that day).
- **P17's retrospective** (2026-12-25): three rules the owner decided, the released `pentola`
  compiled against the current crates (ADR-0011's amendment of that day), a check of a
  difference shown to fail on what is the same (ADR-0020's) and a defect's range measured
  on both sides (ADR-0001's).
- **Unresolved**: GitHub gave no macOS runner to three of P17's pushes, `4f4cace`, `ae9af2d`
  and `54e411d`, whose tests so never ran there; their other jobs passed.
- **P17's refactoring** (2026-12-25): no output changed, 1208 results the same bit for bit
  before and after; its commit says what was found.
- **P17's closing checks** (2026-12-25), the owner choosing two: Miri over pentola's three
  tests (T7), passed; and the mutants of the twelve files P17 changed (T11), 1381, of which
  57 were missed, 24 now caught by tests and 33 excluded, a side beside a blend mended on the
  way (ADR-0064's last amendment of that day). Not run: T6, no reader of untrusted input
  changed, and T14, 3.1.0 being a MINOR.
- **Version 3.1.0** (2026-12-25) is set. **Next**: its run on GitHub Actions seen to pass on
  macOS, then its tag, GitHub release and publication on crates.io (TESTING.md V4).
  Issue 36 still waits for a later MAJOR (§4).

## 2. Milestones

Named after the project group's phases (ADR-0011); the checks a milestone closes with are
TESTING.md §2's and its checklist lists them (ADR-0033). A closed milestone leaves this
file: what it brought is in its version's CHANGELOG.md section, and its checklist in git,
in this file as of `53f69d5` (P0 to P9), `711cf5b` (P10), `e27fd49` (P11), `6f1140a`
(P12), `f0a9c44` (P13), `4d22b4a` (P14), `5e49eb5` (P15) and `6816626` (P16).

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
| P17, Hermite data through pentola's operations, the nearest-point search, and 3.1.0 | 3.1.0 | 2026-12-25 |

### P17 — Hermite data through pentola's operations, and the guard's `#include` line

Opened by the owner on 2026-12-17, for a MINOR adding to the promises without breaking a
user (TESTING.md V2), from two of §4's items: the gap T14's survey found before 2.0.0,
that pentola's offsets, Booleans and shells give an SDF alone, so that their result cannot
be meshed by Dual Contouring with its sharp edges; and `scripts/hooks/provenance_guard.py`
blocking a spike's C++ `#include` of OpenVDB's main header, though building against the
installed library reads none of its source. On 2026-12-24 the owner added four issues
found against 3.0.0, each labelled `owner-approved` by the owner, checked that day
(AGENTS.md S5); their figures are the reporter's, measured by nothing here.

- [x] [Issue 38](https://github.com/akahmys/brodo/issues/38), a fix: a voxel inside by the
      SDF whose centre lies on the surface's mesh stays inside when offset by 0
- [x] [Issue 41](https://github.com/akahmys/brodo/issues/41): Dual Contouring carries each
      crossing's group, and the groups' names, to its triangles
- [x] [Issue 40](https://github.com/akahmys/brodo/issues/40): Dual Contouring without its
      repair, and offsets, shells and the area measured from that mesh; the owner decided
      on 2026-12-24 that a MINOR may change the values offsets and shells give
- [x] [Issue 39](https://github.com/akahmys/brodo/issues/39): the search for a surface's
      nearest point bounded by a distance, public, and taken by offsets and shells, after
      issue 40, which settles the mesh searched; the owner decided its API on 2026-12-25. It
      bears on B-034
- [x] The guard: the owner deciding which `#include` lines of OpenVDB's headers pass, in
      which files; ADR-0044 amended, the guard, its case in `scripts/audit/selftest.py`
      and AUDITING.md in one commit (AGENTS.md, "Changing the rules"), the check shown to
      fire by breaking it once (TESTING.md T3); `spikes/vdbclass/REPORT.md`'s note of the
      line added by hand left as the record of its run
- [x] B-034 answered by a spike, run when the owner asks, and an ADR (PLANNING.md §2, §3)
- [x] Hermite data through pentola's offsets, Booleans and shells as that ADR decides, a
      reference test of each operation's result against Dual Contouring of the same shape
      made directly, and pentola's rows of PROVENANCE.md naming what each draws on (S3)
- [x] The retrospective and refactoring (PLANNING.md §7)
- [x] Closing checks chosen by the owner (TESTING.md §2, ADR-0033): T7 for pentola and T11
  for the files changed
- [ ] The run on GitHub Actions of the commit that sets the version seen to have passed on
      macOS, not only on Linux and Windows, before its tag (TESTING.md V4), run again
      where GitHub gave no runner
- [x] Version 3.1.0 of every crate, CHANGELOG.md telling a user what is added
      (TESTING.md V2–V4)

## 3. Open questions and spikes

Each question is answered by a spike's measurement and an ADR, never in passing by an
implementation (PLANNING.md §2).

None is open.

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
- `spikes/hermiteops/`: B-034, Hermite data through pentola's operations (ADR-0064's second
  amendment of 2026-12-25)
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
- A consideration for the future, recorded by the owner (2026-12-10), outside
  ARCHITECTURE.md §1's scope (AGENTS.md S4): transferring a grid to GPU buffers, its tree
  and its values, with the leaves an edit changes sent again rather than the whole grid.
  Neither planned nor decided.
- A change that breaks a user, held for a later MAJOR, since the workspace crates share
  one version (TESTING.md V1): issue 36 of the milestone "Next MAJOR", a smaller archive
  codec, once `ruzstd` implements levels above its fastest (0.9.1 does not, nor its
  repository on 2026-12-12; ADR-0016, 2026-10-29). The milestone's other issues were
  released in 3.0.0.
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
