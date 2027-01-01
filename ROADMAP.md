# Roadmap

Where the work is, what is next, and what is still open. Rules are in the phase documents;
the design is in [ARCHITECTURE.md](ARCHITECTURE.md); versions are in
[CHANGELOG.md](CHANGELOG.md).

## 1. Status

Overwritten at the end of every unit of work (PLANNING.md §1). History is in git.

- **Done**: 3.1.1 released (2026-12-26, `f13df88`), a fix of 3.1.0 closing no milestone
  (TESTING.md V2): its run on GitHub Actions seen to pass on Linux, macOS and Windows before
  the tag, brodo, colino, pentola and mestolo published on crates.io by the owner, tag
  `v3.1.1` and its GitHub release made, and issues 42 and 43 closed, each labelled
  `owner-approved` by the owner, checked 2026-12-26 (AGENTS.md S5).
  Since then the gate on the owner's machine leaves three slow checks out where only
  documents they do not read changed (ADR-0003).
  The first part of B-035's spike, local refinement by levels of grids, was run on 2026-12-30
  (`spikes/refine/REPORT.md`): reading across levels and changing the region met their
  criteria, one tree of leaves of several sizes was set aside, and Hermite data cut to a region
  was found to need a rule of its own. The second part, a surface across levels, closes in
  every case, and misses its criterion only where a slit under a voxel leaves the region. The
  third, what levels are worth, met its criterion for a flow, and for shapes from h/4 on. The
  fourth, signs read from a coarser level, holds for sound meshes and Booleans, and not for an
  offset of what a level is too coarse to see, nor with faces turned over. The fifth, a region
  converted alone, gives the whole's bits, in under half its time at h/2 and h/4. The
  sixth, a voxel read across two to five levels (2026-12-31), gives the right answers; a reader
  that keeps its last leaf takes about a third of what a user writes takes over a leaf's voxels
  in order, and is slower than it for voxels at random.
  From them the owner chose levels of ordinary grids (ADR-0068, 2026-12-30), and `brodo`'s
  part is built: the relation, the faces between levels, a change of the refined region and
  the set's file format (ARCHITECTURE.md §4.10, docs/formats.md §11), with a fuzz target. So
  is Hermite data's rule for levels, with its format (§4.9; docs/formats.md §12) and a fuzz
  target, `pentola`'s contouring across levels (§8.5), `colino`'s conversion of a region
  alone (§5.1), and a voxel read across levels (§4.10), which closes B-035.
  README.md and ARCHITECTURE.md §7 name major version 3, and the gate checks
  that they name the workspace's; and the gate's tests are built at opt-level 1, P18's
  first three items; the four crates are refactored, its next four; no
  gap was found in the tests of the longer functions named `new`, its eighth; each
  crate's private names and comments are held to what the code does, its ninth; the
  formats' reader is cut by format, and the longest rows and lists of TESTING.md and
  ARCHITECTURE.md §4.7 are parted, its tenth; and the dependencies' compatible updates are
  taken, every output unchanged, its eleventh. Its retrospective gave five rules (ADR-0003,
  ADR-0005, ADR-0019, ADR-0020, ADR-0023), and its refactoring found four repeats.
  The rules were taken stock of after it (ADR-0001), rewritten where a row held its steps too,
  and two gained a check (ADR-0006, ADR-0011). An agent may publish a version once the owner
  has approved it (ADR-0040).
- **Unresolved**: GitHub gave no macOS runner to four of P17's pushes, `4f4cace`, `ae9af2d`,
  `54e411d` and `91da865`; the tests passed there on later commits holding their changes.
  And pentola's benchmark `erode` lies in one of two states about 15 % apart, what puts it
  there not found (ADR-0019's amendment of 2026-12-24); so do brodo's `archive_write_8bit`
  and `archive_write_binary16`, seen on 2027-01-01, before and after the dependencies' update.
- **Version 3.2.0** (2027-01-01) is set. **Next**: its run on GitHub Actions seen to pass on
  macOS, then, once the owner approves, its tag, GitHub release and publication on crates.io
  (TESTING.md V4). Issue 36 waits for a later MAJOR (§4).

## 2. Milestones

Named after the project group's phases (ADR-0011); the checks a milestone closes with are
TESTING.md §2's and its checklist lists them (ADR-0033). A closed milestone leaves this
file: what it brought is in its version's CHANGELOG.md section, and its checklist in git,
in this file as of `53f69d5` (P0 to P9), `711cf5b` (P10), `e27fd49` (P11), `6f1140a`
(P12), `f0a9c44` (P13), `4d22b4a` (P14), `5e49eb5` (P15), `6816626` (P16) and
`9dddf36` (P17).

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
| P18, the workspace refactored whole, and local refinement | 3.2.0 | 2027-01-01 |
| A fix of 3.1.0, no milestone | 3.1.1 | 2026-12-26 |

### P18 — the workspace refactored whole, and local refinement released

Opened by the owner on 2026-12-31, for a MINOR (TESTING.md V2): it releases B-035's local
refinement, built since 3.1.1, after a refactoring of every crate, the audit's scripts and
the documents, wider than the code the milestone changed (PLANNING.md §7), so that the
closing checks run once, on the code as released. The public API and every output stay as
they are, and a change that makes a benchmark slower is dropped. Each item lands in commits
of its own.

- [x] README.md and ARCHITECTURE.md §7 name the major version users depend on, 3; they
      named 2 since 3.0.0
- [x] A check that they name the workspace's major version (TESTING.md V8, ADR-0040),
      approved by the owner on 2026-12-31
- [x] The gate's slowest tests looked at, six of them about 69 % of its tests' 2 520 CPU
      seconds (`target/rss_guard-gate.log`, 2026-12-31), and made faster: slow by being
      built unoptimized, they are built at opt-level 1, none changed (ADR-0023)
- [x] `brodo` refactored: the names of a set's levels and of its Hermite data listed in one
      place; `cache/read.rs` and `cache/write.rs`, near CODING.md's 500 lines, cut by role,
      `cache/parse.rs` and `cache/encode.rs` taken out; the VDB reader's `values`, which
      read and restored, parted; comments pointing at a closed milestone; and helpers its
      tests repeated kept in `tests/support/`
- [x] `colino` refactored: the leaf's walk that `Bvh`'s searches and the winding number
      share, and the readers' checks of their limits, in one place; `bvh.rs` and
      `convert.rs`, near CODING.md's 500 lines, cut by role, `bvh/aabb.rs` and
      `convert/tiles.rs` taken out; the longest functions parted; comments pointing at a
      closed milestone; and helpers its tests repeated kept in `tests/support/`
- [x] `pentola` refactored: the last steps offsets and shells share in one place, and the
      regions they make leaves in `offset/regions.rs`; the longest and deepest functions
      parted, a gap in the labelling's tests this showed closed; comments pointing at a
      closed milestone; and helpers its tests repeated kept in `tests/support/`
- [x] The longer functions named `new`, which cargo-mutants passes over, looked at for gaps
      in their tests: none found (ADR-0023)
- [x] `mestolo` refactored: `args.rs`, at 500 lines, cut by role, `args/request.rs`,
      `args/options.rs` and `args/check.rs` taken out; the longest functions parted; and a
      grid found by its name, and a file's kind told, each in one place
- [x] In each crate, its names, and its comments against what the code does, read through;
      comments that pointed at closed milestones in this file; helpers its tests repeated,
      kept in `tests/support/`; and `.cargo/mutants.toml`'s patterns tied to a column, none
      of which the code moved
- [x] The audit's scripts and the documents: `scripts/audit/formats.py` cut by format, as the
      owner approved; ARCHITECTURE.md §4.7 and TESTING.md's longest rows made easier to
      read, their meaning kept
- [x] The dependencies' compatible updates taken; lz4_flex 1.0, which may change the bytes
      written, left out
- [x] The retrospective and refactoring (PLANNING.md §7)
- [x] The rules taken stock of: rows parted from their steps, what was stale or said twice
      mended, and a check each for V7, T6's targets and a broken table
- [x] Closing checks chosen by the owner (TESTING.md §2, ADR-0033), 2027-01-01, on `966c893`:
      T6, each of the 11 targets run 900 s with no finding; T7, the seven tests passing; T11,
      every mutant reported, those missed killed by new tests or excluded (ADR-0023). T14
      was not chosen, no MAJOR being raised
- [ ] The run on GitHub Actions of the commit that sets the version seen to have passed on
      macOS, not only on Linux and Windows, before its tag (TESTING.md V4), run again
      where GitHub gave no runner
- [x] Version 3.2.0 of every crate, CHANGELOG.md telling a user what is added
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
- `spikes/refine/`: a finer grid laid as levels, and a voxel read across them (ADR-0068)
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
    coarse and fine voxels. Answered by levels of grids (ADR-0068, 2026-12-30), and
    a voxel read across them (its amendment of 2026-12-31).
  From a user building cut cells on brodo's grid (2026-10-20), its request R11 accepted
  (ADR-0030):
  - Held until asked: a per-triangle table in the cache file, for exact `f64` crossings;
    every crossing along an edge, which the user measured at 0.3 to 1.2 % of crossed
    edges on a turned box (2026-10-20).
