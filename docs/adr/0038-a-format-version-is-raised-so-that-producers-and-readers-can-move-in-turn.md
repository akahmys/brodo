# ADR-0038: A format version is raised so that producers and readers can move in turn

- **Status**: Amended
- **Date**: 2026-10-25

## Context

Each layout and file profile carries its own format version (TESTING.md V6), and every
reader accepts its own version only, refusing another with an error naming it (ADR-0016,
ADR-0032). Some users pass files across process boundaries, a producer and a reader
possibly built against different releases. When a version is raised, a reader of the old
one refuses every new file, and a reader of the new one every old file.

## Decision

The owner chose, on 2026-10-25, the recommended option, (1):

- (1) **Read the current version and the one before it.** A release that raises a version
  still reads the previous one, and can write it on request; the version before that is
  refused, naming it. Producers and readers can then upgrade in either order across one
  release.
- (2) **Read every version ever published.** No file ever becomes unreadable; each old
  reader stays in the code and in the fuzzer for good.
- (3) **Read the current version only, as now**, the error naming the file's version and
  the one expected; a converter in the crate rewrites an old file to the new version.
- (4) **As now, with nothing more.**

*Recommended: (1)*: it gives every pair of processes one release to move in, at the cost
of one previous reader at a time, each kept fuzzed and tested on its golden file.

## Consequences

Whatever is chosen is stated in the format document (ADR-0037) and in TESTING.md V6, and
held by a Format-tier test reading each version the policy keeps.

## Amendment: a Hermite set's shared nodes

- **Date**: 2026-10-27

P5's review found that version 1's reader leaves nodes shared between entries unchecked
(docs/formats.md §2.5): two root entries naming one upper node, or nodes whose children's
or tiles' ranges overlap. A reader walking the whole tree, as checking a Hermite set does,
then walks the shared nodes once per entry: a file of a few megabytes asked for tens of
gigabytes, and a leaf reached twice was checked at one of its origins only. B-022 had left
such checks for a version raised for another reason. The human decided that a Hermite set
is refused when the walk from its sign grid's root table reaches a node, a leaf or a tile
value twice (§4.2, rule 11, `FormatError::Shared`), at version 1: brodo writes no such
set, and waiting would leave the reader to such files. A frozen grid read voxel by voxel,
whose cost sharing does not raise, keeps version 1's checks.


## Amendment: a Hermite set's unreached values

- **Date**: 2026-10-27

P5's review also found that the nine fields beside a Hermite set's signs could hold more
leaves or tiles than the signs, their nodes being the same bytes: the values beyond were
reached by no node and checked by nothing. The human decided that such a set is refused,
the ten fields holding as many leaves and as many tiles (§4.2, rule 3,
`HermiteError::OtherTopology`), at version 1, as for shared nodes: brodo writes no such
set.

## Amendment: what changes within a version

- **Date**: 2026-10-28

Version 1 of the frozen layout and of Hermite data changed twice without a raise: type code
6 was added, which brodo 0.2.0 refuses, and Hermite rules 3 and 11 were added, refusing
files version 1 had taken that brodo never wrote. docs/formats.md said only that a release
reads the version before it, so a reader written from an earlier text could disagree with
brodo at the same version. A review of the promises against ARCHITECTURE.md §1
(2026-10-28) found it, with a reader's rebuilding checks that §2.5 did not list. The human
decided that within a version only those two kinds of change are made, each recorded in
CHANGELOG.md, any other raising the version; that a cache file's version fixes its frozen
buffers'; and that the checks a reader rebuilding the tree adds are listed (§2.6). The
first made under that rule refuses a cache file whose bounds' least corner passes its
greatest, which brodo never wrote, in the crate's reader and in the document's,
`scripts/audit/formats.py`.

## Amendment: set aside before 1.0

- **Date**: 2026-11-05

The owner decided, on 2026-11-05, that before 1.0 a format's earlier versions may be left
unread, the decision recorded in an ADR, so that a change made once before 1.0 need not
be carried by every release after it. TESTING.md V6 says so. It was used once, for Hermite
data and the SDF convention, whose keys moved under `brodo.` (ADR-0053).

## Amendment: the set-aside ended with 1.0

- **Date**: 2026-12-12

The leave of the amendment before, which held only before 1.0, is taken out of TESTING.md
V6 (owner, 2026-12-12; ADR-0011). Every format version is now read by the release after
it.

## Amendment: the bytes after a frozen grid's tile values

- **Date**: 2026-12-16

The review before 3.0.0 found, by running it, that a frozen buffer's bytes after its tile
values, to its last block boundary, were read with any value: docs/formats.md §2.5's
rule 7 named the header's, the background's, the root entries' and the nodes' padding,
not this, though `freeze` writes zeros there (§1). Two buffers then read as one grid, and
a cache entry copied kept the other bytes. The tile values are the only section whose
length need not be a multiple of a block.

The owner decided, on 2026-12-16, as proposed: rule 7 also asks those bytes to be zero,
and a reader refuses a buffer with another there, as `Inconsistent("padding")`. No writer
of brodo ever wrote another, so the version stays 2, the rule refusing only what brodo
never wrote. `scripts/audit/formats.py`, the reader written from the document alone,
checks it too.
