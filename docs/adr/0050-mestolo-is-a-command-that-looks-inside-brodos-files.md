# ADR-0050: `mestolo` is a command that looks inside brodo's files

- **Status**: Amended
- **Date**: 2026-11-03

## Context

Someone who receives a cache file, an archive or a `.vdb` and writes no Rust had no way to
see what it holds: brodo is a library, and the viewer `piatto` is held (ROADMAP.md §3,
B-021), so the command could use no GPU and no GUI (the owner, 2026-11-02). P8 lists the
command with three subcommands, `info`, `slice` and `convert` (ROADMAP.md §2), its ADR first.

The workspace had no application crate (`scripts/audit/project.py`'s `APPLICATIONS` was
empty). brodo's readers of the three files are fuzzed and take a limit, `vdb::read`'s
bounding what reading makes since ADR-0047's amendment of 2026-11-03. The name `mestolo`
was found unregistered on crates.io on 2026-11-03.

## Decision

The owner decided, on 2026-11-03, the first three points; the rest were proposed with
them and accepted as proposed.

- **Where it lives**: a crate of its own, `crates/mestolo`, an application crate in
  `APPLICATIONS`, above colino in `LAYERS`, so that it may print and needs no rule's
  exception that a library crate would. A library and a thin `main`: the tests call the
  library. A `[[bin]]` in brodo would have put printing into a library crate and the command
  into `cargo install brodo`; `xtask` is not published, and would not reach its user.
- **Arguments**: parsed with `std` alone, no dependency: three subcommands and a few
  options. A path is kept as an `OsString`, and an option or input it does not take is an
  error naming it (CODING.md Rule 21). `lexopt` and `clap` were the alternatives; each is a
  dependency to approve, and `clap` a large tree.
- **Output**: `info` writes text in a fixed form to standard output; `slice` and `convert`
  write to the path `-o` names, refusing a file already there unless `--force` is given,
  written to a hidden file beside it and renamed over it, as a cache file is.
- **Input**: a file's kind is told by its magic number, not its name: a cache file, an
  archive or a `.vdb`. A cache file is read with `CacheFile::read`, not mapped, since its
  caller cannot promise that a file received stays unchanged (ADR-0036). Every file is read
  through brodo's fuzzed readers, under a limit of 4 GiB that `--limit` changes. The crate
  parses no bytes itself, so no module of it is in `UNTRUSTED_INPUT`.
- **What it builds with**: brodo without its default features, with `archive`, `vdb`,
  `slice-png` and `vtk`; without `mmap`, and so without brodo's unsafe module.
- **Errors**: an enum of its own, with `thiserror`; no `anyhow`.
- **Tests**: golden files, each subcommand's output from committed inputs held byte for
  byte to a committed one; the binary itself run, by `CARGO_BIN_EXE_mestolo`, for its
  arguments, its exit status and its refusal to overwrite.

## Consequences

The workspace has a third crate, with a README, a PROVENANCE.md row for each source file
and a test list, as the audit asks of every crate. `convert` writes `.vdb` for `f32` and
`f64` grids only, as brodo's writer does, and refuses the others by name. Whether mestolo
is published to crates.io with brodo and colino, and at which version, is P9's (ROADMAP.md
§2).

The crate landed the same day: `scripts/audit/project.py` lists it in `LAYERS` and
`APPLICATIONS`, and the workspace's `brodo` dependency takes no default features, so that
mestolo leaves `mmap` out, colino asking for it as before.

## Amendment: what the limit bounds, strings escaped, and the voxels counted

- **Date**: 2026-11-03

The owner's review of the crate, before its first commit, found three things:

- **Strings from a file**: `info` quoted and escaped grid names, but wrote the unit and
  each metadata key and value as they were, so that a control character could move the
  terminal or make a line of the fixed form. Every string read from a file is now
  written quoted and escaped as Rust's `{:?}` escapes it; brodo's errors already wrote
  each such string so, and mestolo's do too.
- **What `--limit` bounds**: its usage said it bounded what reading makes, but a cache
  file's or an archive's grids were then thawed outside it. The spike
  `spikes/thawmemory/` measured thawing: a tile about 139 bytes, a leaf of `f32` about
  2 381, and a node about twice the bytes it takes in the file. The choice was to count
  what can be counted, rather than only say what is not: each grid's leaves and tiles are
  counted from its view before it is thawed, a leaf its values' bytes and 1 024 more, a
  tile 256, as ADR-0047 counts a `.vdb`'s, and more than `--limit` is refused. Nodes,
  which `GridView` does not count, are not, and make about twice the file's bytes; the
  file is within the limit too. A count of nodes from brodo's public API is a proposal
  for P9's review of it.
- **Active voxels**: the line counted the voxels tiles cover with those of leaves,
  without saying so. It is now `voxels: N, L in leaves and T in tiles`.

The same review's mutation run found the slice's size, its colour map and the extremes'
ties untested; the first two are functions of their own with unit tests, and of equal
extremes, 0 and −0, the first in leaf order, then tile order, is written.


## Amendment: what its library promises

- **Date**: 2026-11-05

A survey before 1.0 found every module of `mestolo`'s library public, so that publishing it
would make each a promise under semantic versioning, though they are public only for its
tests. The owner decided, on 2026-11-05, that its promises be `run`, `USAGE`, `args` and
`error`, and that `convert`, `draw`, `info`, `load` and `output` stay public but
`#[doc(hidden)]`, promising nothing, as its README says.

## Amendment: the gaps T14's survey found

- **Date**: 2026-11-06

T14's survey (2026-11-05), by running the program, found four gaps that 1.0 takes: a slice
at a plane beyond the grid drew an image of the background alone and succeeded;
`convert` to `.vdb` named only the first grid of a type `.vdb` does not hold; the program
run with no argument wrote the usage and exited 0; and `convert` wrote no cache file or
archive. The owner decided, on 2026-11-06, as proposed:

- A slice at a plane beyond the grid's leaves and tiles along its axis is refused, as
  `OutsideGrid`, naming the grid, the plane and the span, and the command fails; a plane
  at either end of the span is drawn.
- `convert` to `.vdb` refuses naming every grid of a type it does not hold, with its value
  type, in the file's order: `NotWritten` holds them all. Writing the others and skipping
  those stays a request a later MINOR may take (ROADMAP.md §4).
- No argument is a command line refused, `NoCommand`: the usage on standard error and
  status 2; `help` writes it to standard output and succeeds.
- `--as vdb|vtu|cache|archive` names the format `convert` writes, before the output's
  name, which with no `--as` gives `.vdb` or `.vtu` as before; a cache file and an
  archive have no name of their own, so `--as` names them. A cache file's or an archive's
  entries are copied as they were (`CacheEntry::copy`, `CacheEntry::copy_bytes`,
  ADR-0060), its grids and then its entries of bytes, not thawed, so that a Hermite set or
  an SDF passes whole; a `.vdb`'s grids are written as read, an SDF read as stating the
  convention among them (ADR-0047). `--grid` writes the one grid it names. An archive's
  grids are written exact; choosing a quantised encoding is a request a later MINOR may
  take (ROADMAP.md §4).

## Amendment: rounding off the command line

- **Date**: 2026-11-08

The owner decided, on 2026-11-08, as proposed for P10:

- `--version` or `-V` writes `mestolo` and its version; `help <command>`, and `-h` or
  `--help` among a command's arguments before `--`, write that command's usage. `help`
  with no command or another still writes the whole usage, so that no command line it
  took is refused.
- `convert --skip-unsupported` writes as `.vdb` the grids it holds and names each other
  with its value type, a conversion leaving none refused as without it. The flag is held
  by `Output`, which is `#[non_exhaustive]`, since a field added to `Command::Convert`
  would break the 1.0.0 tests that build it (TESTING.md V9). The grids left out are
  named on standard output, the one writer `run` has, not on standard error as first
  proposed.
- `info` showing Hermite data and an archive's encodings changes its output, which
  §6.3 promises and the 1.0.0 tests compare whole (V9), so it waits for the next MAJOR
  (ROADMAP.md §4).

## Amendment: the slice's options

- **Date**: 2026-11-17

Issue 11 asked which options `slice` lacks. The owner chose, on 2026-11-17, those that
serve checking a file received, ADR-0018's purpose for the slice, over those that serve
its look:

- `--component x|y|z|magnitude` draws a component of a vector grid, or its length, as a
  scalar grid of its values: a solver's velocity, refused before, is checked as its other
  fields are. A scalar grid named a component is refused.
- `--range MIN,MAX` draws the sequential map over a range given, whatever the grid, so
  that slices of several files or steps are drawn to one scale; ADR-0018 gives the range
  to the caller so that results do not drift, which the range read from each grid's values
  does.
- `--region U0,V0,U1,V1` draws a part of the plane, the grid's beyond its bounds as
  background, so that a plane above the image's size of 2²⁶ pixels can be checked a part
  at a time.
- Set aside: a scale of pixels per voxel, which an image viewer gives and which §6.1's one
  voxel to a pixel does not; `--at` in world coordinates, whose rounding would need
  deciding for little gain, `info` giving the voxel bounds; and a choice of colour map,
  which `--range` gives.

The options are held by `Output`'s new `drawing`, as `--skip-unsupported` and
`--encoding` are, since a field added to `Command::Slice` would break a user who names its
fields (V9). The owner judged this untidy but kept 1.x rather than make a MAJOR for it
alone, brodo and colino sharing the version (V1); moving them is recorded for the next
MAJOR (ROADMAP.md §4).

## Amendment: 2.0.0's output and options

- **Date**: 2026-12-10

The two changes kept for a MAJOR (issues 30 and 31) were made for 2.0.0, as the owner
approved on 2026-12-10:

- `info` writes, after the entries of bytes, a line for each set of Hermite data a cache
  file or an archive holds, `hermite: "<name>", <n> crossings, groups <names>` (`none`
  where it has no group table), or `hermite: "<name>", refused: <why>` for a set brodo's
  reader refuses, so that a broken set does not hide the rest of the file; and, under each
  of an archive's grids, `encoding: exact|binary16|8bit` after its type. A cache file's and
  a `.vdb`'s grids have no encoding line, holding their values exact. brodo gained
  `HermiteView::names`, the sets a file holds, and `HermiteView::len`, so that mestolo
  reads neither the format's keys nor its bytes.
- `Command::Info`, `Slice` and `Convert` each hold a `#[non_exhaustive]` struct of their
  own, `args::Info`, `args::Slice` and `args::Convert`, built by `new` and filled by
  name; `--component`, `--range` and `--region` are `Slice`'s, `--skip-unsupported` and
  `--encoding` `Convert`'s, and `Output` holds the path and `--force` alone. `Drawing` is
  gone. `Info` takes a struct though it has no option, so that one added is not a break.
  The command line is unchanged.

The test `args::tests::a_drawing_equals_one_of_the_same_parts` went with `Drawing`; its
place is taken by `a_slice_equals_one_of_the_same_parts`, which holds `Slice`'s equality,
a range's values bit for bit, part by part.

## Amendment: a closed reader

- **Date**: 2026-12-10

T14's survey before 2.0.0 found `mestolo info <file> | head` reporting a broken pipe and
failing. The owner decided, on 2026-12-10, that standard output closed by its reader ends
the program quietly with status 0, as other programs whose output is read in part do; a
broken pipe writing the output file is an error as before.

## Amendment: `help` refuses what it does not take

- **Date**: 2026-12-14

The amendment of 2026-11-08 kept `help` writing the whole usage for any argument, so that
no command line it took then was refused; `help look` succeeded, though `look` names no
command and any other command refuses an argument it does not take. 3.0.0 may break that.
The owner decided, on 2026-12-14, as proposed for P16:

- `help`, `-h` or `--help` takes at most one argument. With none, or one naming help
  itself (`help`, `-h` or `--help`), it writes the whole usage; with a command's name,
  that command's usage.
- Another first argument is refused as `UnknownCommand`, as it is in a command's place,
  and a second as `Extra`: the usage on standard error and status 2. `Extra`'s message no
  longer speaks of the input file alone.
- The change is a break, recorded under CHANGELOG.md's `### Breaking` for 3.0.0.

## Amendment: pipes, `-`, and the format version

- **Date**: 2026-12-14

T14's survey before 3.0.0 found three gaps. `mestolo info /dev/stdin` fed by a pipe failed,
"the file's length is inconsistent", though brodo's readers read a pipe whole: mestolo
read a file's first bytes to tell its kind, then opened the path again, a pipe's first
bytes then gone. No command wrote to a pipe, though brodo's `StreamWriter`s write to any
`Write`: an output was written to a hidden file beside it and renamed, refused at
`/dev/stdout`, and `-o -` made a file named `-`. And a user who writes no Rust could
neither see a file's format version nor write version 2 for an older reader, as
CHANGELOG.md tells them to. The owner decided, on 2026-12-14, as proposed for P16:

- **A pipe is not opened twice.** A file's first bytes tell its kind; a regular file is
  then read at its path by brodo's reader, which reads it in parts where it can, and a
  pipe, a device or `/dev/stdin` read whole from the handle its first bytes came from,
  within `--limit`, its bytes given to brodo's reader.
- `run` takes a second writer, for what `convert` names beside a file `-o -` writes to the
  first, a break of the library.
- **`-` names standard input as the input and standard output as `-o`.** A file named `-`
  is named `./-`. With `-o -`, `convert` needs `--as`, there being no name to tell the
  format by, and is refused without it; `--force` with `-o -` is a command line refused.
  A cache file or an archive of version 3 is written to it one entry at a time by its
  `StreamWriter`; any other output is made whole and then written. What a command writes
  to standard output besides its file, `--skip-unsupported`'s names, goes to standard
  error instead. Standard output closed by its reader while the file is written is an
  error, status 1, the file being cut short; `info`'s closed reader still ends quietly.
- **`info` writes `version: N` after `kind:`**, a cache file's or an archive's format
  version as the file states it (ADR-0067's amendment of 2026-12-14); a `.vdb`'s is not
  written.
- **`convert --format-version 2|3`** writes a cache file or an archive of that version, 3
  unless given; without `--as cache` or `--as archive` it is a command line refused, as
  `--encoding` without `--as archive` is. A file's version is not copied from the input.
- The first is a fix. `-` and the line `info` adds are breaks, recorded under
  CHANGELOG.md's `### Breaking` for 3.0.0.

## Amendment: `--version` refuses what follows it

- **Date**: 2026-12-15

P16's retrospective found that `--version` and `-V` wrote the version and ended with status
0 whatever followed them: `mestolo --version extra` and `mestolo -V --bogus` each wrote
`mestolo 2.0.1`, where `help info extra` is refused as `Extra` since the amendment of
2026-12-14. An argument not taken was dropped silently, as CODING.md Rule 21 forbids.

The owner decided, on 2026-12-15, as proposed: an argument after `--version` or `-V` is
refused as `Extra`, naming the first, the usage on standard error and status 2, as `help`
refuses its second. The change is a break, recorded under CHANGELOG.md's `### Breaking`
for 3.0.0.

## Amendment: `--skip-unsupported` refused where nothing is skipped

- **Date**: 2026-12-15

P16's retrospective found that `convert --skip-unsupported` was taken and ignored where the
file written is not a `.vdb`: with `--as cache`, `--as archive` or `--as vtu`, or an output
named `.vtu`, as CODING.md Rule 21 forbids, where `--encoding` without `--as archive` and
`--format-version` without a profile are refused. The format may be told by the output's
name, known only once `convert` runs, not when the command line is parsed.

The owner decided, on 2026-12-15, as proposed: `--skip-unsupported` where the file written
is not a `.vdb` is refused as `SkipNotVdb`, a command line refused, status 2, checked where
`convert` tells the format, before its input is read, so that a format told by `--as` and
one told by the name are refused alike. The change is a break, recorded under
CHANGELOG.md's `### Breaking` for 3.0.0.

## Amendment: `run` checks the command it is given

- **Date**: 2026-12-15

P16's retrospective found that the rules on which options go together lived in `parse`
alone. A library caller that made a `Command` itself, by `Convert::new` and its public
fields, and gave it to `run` had none of them applied: an encoding other than `exact` for
a `.vdb`, a format version for a `.vtu`, `-o -` with `force` or without a format, and
`HelpOn` naming no command were each taken, the encoding and version ignored and the
whole usage written, as CODING.md Rule 21 forbids.

The owner decided, on 2026-12-15, as proposed: one function checks a `Command` against
those rules, and both `parse` and `run` call it, refusing as the command line is refused,
by the same errors: `EncodingNotArchive` for an encoding other than `exact` without the
archive format, `VersionNotProfile` for a version other than 3 without a profile,
`ForceStandardOutput`, `StandardOutputFormat`, and `UnknownCommand` for `HelpOn`. `parse`
still refuses `--encoding` and `--format-version` given at their defaults without the
format they choose for, which a `Command` cannot show. The change is a break of the
library, recorded under CHANGELOG.md's `### Breaking` for 3.0.0.

## Amendment: `info` grows by lines

- **Date**: 2026-12-16

The review before 3.0.0 of what would need a later MAJOR found that `info`'s output said
what it writes, one fact a line, and nothing of how it may grow: the `version: N` line
3.0.0 adds was a break, and so would be any fact added later, a codec's name or a set's
new count among them.

The owner decided, on 2026-12-16, as proposed: a line once written keeps its name, its
form and its place after the lines before it, and a later MINOR may add a line, or a
value a line did not take, such as an encoding added to `encoding:`. A reader finds a fact
by its name, not by its line's number. Removing, renaming or reshaping a line stays a
break. ARCHITECTURE.md §6.3 says so.

## Amendment: the review's findings in mestolo

- **Date**: 2026-12-16

The review before 3.0.0 found seven places where mestolo lost a file, a grid or a status,
or read more than it needed. The owner chose, in the session, as proposed:

- `convert` writes the file before it names the grids `--skip-unsupported` left out:
  standard output closed by its reader, as by `head`, lost the names and with them the
  file, the program ending with 0.
- Converting every grid of a `.vdb` holding grids brodo does not read, to a `.vdb`, a
  cache file or an archive, is refused naming them, as `NotRead`, as a grid of a type
  `.vdb` does not hold is; `--skip-unsupported` leaves them out and names each. They were
  dropped without a word. `--skip-unsupported` is so taken for a cache file and an
  archive, and refused, as `SkipNotVdb`, for `.vtu` alone, which holds one grid.
- `--skip-unsupported` leaving no grid, of a file holding none among them, is refused as
  `NoneLeft`, where an empty `.vdb` was written.
- `slice` takes its automatic range from finite values: an infinity made it infinite and
  every value one colour.
- Standard error closed loses the error's message, not the status, where writing it
  panicked and the program ended with 101.
- `-h` or `--help` given as an option's value, as in `-o -h`, is the value, where it
  asked for the usage.
- The check both `parse` and `run` make refuses a slice's range and region as `parse`
  refuses them, and `--skip-unsupported` for `.vtu`, before the output is looked at, as
  `SkipNotVdb`; a caller of `run` had them checked after or not at all.

A pipe, a device or standard input is refused once its first bytes are read where they
name no kind mestolo reads, where it was read to its limit first, never ending for a
device such as `/dev/zero`.
