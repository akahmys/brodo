# ADR-0001: The rules and the design are split by the question each document answers

- **Status**: Amended
- **Date**: 2026-10-16

Condensed on 2026-11-08 (this record's last decision): each decision is kept with its
reason and what it set aside; the text before is in git, this file as of `53f69d5`.

## Context

One document answering many questions is where facts get stated twice and drift apart,
and agents forget rules that sit far from the work they govern. A status file updated
every session, kept apart from the plan, drifted from it.

## Decision

The human decided, on 2026-10-16 unless dated otherwise.

- **One question, one document.** AGENTS.md lists the documents and what outranks what.
  The rules are split by the phase of work they govern (planning, coding, testing,
  auditing); the design is in ARCHITECTURE.md, the plan and the status in ROADMAP.md, and
  the reasons in these records. Documents, code and commit messages are in English. Rules
  state what enforces them.
- **The status** is ROADMAP.md §1, overwritten at the end of each unit of work, so that
  status and plan are read in one place. `commit_msg_check.py`, in the hook and the audit,
  refuses a commit that adds an ADR or ticks a box in ROADMAP.md without changing §1
  (2026-11-05: five commits had ended units and left it as it was).
- **A rule changes** only with the human's approval and a record here, in one commit with
  its enforcement; the `commit-msg` hook asks a commit touching a rule file to name an ADR
  it stages. The rule files are listed once, `project.RULE_FILES`, which the hook reads and
  `documents.py` holds every path AGENTS.md names to (2026-11-02).
- **References resolve** (2026-10-17). `documents.py` fails on a `NAME.md §N` naming a
  document without a heading so numbered, a section found by a number followed by a dot or
  a space, so that `4.2` is not `4.2.1`; it reads every committable file that is UTF-8 with
  no NUL, listed once (2026-11-02: lists by suffix had left `.cpp`, `.tsv` and the hooks
  unread).
- **A crate's README** (2026-10-20, 2026-10-22) answers what the crate does and how it is
  used, holds no rule or design, and is its documentation's front page, read in by
  `include_str!` in a `#![doc]` attribute of its `lib.rs`, so that its code runs as a
  doctest and cannot drift from the API. `documents.py` checks that every crate in
  `LAYERS` has one, read in so: brodo had none until asked for one.
- **What an ADR claims** (PLANNING.md §2). Its claims about the code as it is are
  established by running something before the human decides, and one found wrong while
  implementing goes back as an amendment before the work lands (2026-10-20: two ADRs'
  claims, the complement's Betti numbers and the header's room, were wrong). A claim
  holding for every input is measured on each kind of input the design accepts, badly
  oriented, holed or degenerate meshes among them (2026-10-22). A number it sets is tried
  on the case at its edge (2026-10-26). It states as the human's decision only a point the
  human answered in the session (2026-10-29). An open question is answered by a
  measurement, a spike's or another, or set aside for now by the human (2026-11-02).
- **What a spike measures** (PLANNING.md §3): a method's cost at the size and on the shapes
  it will meet, about 10⁵ triangles and slivers (2026-10-26: a report went from 1.69 s to
  92 s once built); before timing a case, that it holds what is said to be measured
  (2026-10-29: a box timed at a sphere's centre met no leaf); and for a format, the inputs
  a reader will refuse or skip as well as those it reads (2026-11-01). Each held by review.
- **Records** (docs/adr/README.md): the context and amendments in the past tense, the
  decision possibly in the present, with no limit of length; a record reversed or narrowed
  in part is amended to name the record that did it (2026-11-02).
- **An ADR records decisions, and may be condensed** (2026-11-08). At 1.0 the records held
  338 KB; ADR-0023 had 21 amendments and ADR-0019 15, eleven of them a milestone's run
  reported, whose facts stood also in the commit, ROADMAP.md and `.cargo/mutants.toml`,
  and a decision was found only by reading every amendment. An ADR records a decision that
  changes the design or a rule, with its reason and what it set aside (PLANNING.md §2);
  what applies a rule, a run's results, a test written for a mutant, a baseline kept or
  recorded again, is stated in the commit and, while open, in ROADMAP.md, and an exclusion
  approved for `.cargo/mutants.toml` adds one line to ADR-0023's list. A record may be
  condensed once, as the owner decides: its decisions kept with their dates, reasons and
  the options set aside, its reports left to git, the record naming the commit holding the
  text before, its number, title and file kept so that every reference holds. Fourteen were
  condensed on 2026-11-08, those of most amendments; ADR-0007, ADR-0010 and ADR-0044, on
  licences and sources, were left whole, their history being their evidence.

## Consequences

The design changes only by ADR. Most of these rules are held by review alone; what
`documents.py` and `commit_msg_check.py` check is AUDITING.md's.

## Amendment: every script of the audit described in AUDITING.md

2026-12-04, from the five additions to the audit the owner proposed on 2026-11-21 and
approved at P14's retrospective. AUDITING.md answers what is checked and by what, yet
`scripts/audit/rss_guard.py` was named there by no path, and two scripts by their bare
names alone. `documents.py` now fails unless every file git tracks under `scripts/audit/`
and `scripts/hooks/` is named in AUDITING.md by its path; what it says of the file is held
by review. With `rss_guard.py`'s path removed from AUDITING.md the check failed, naming it
(TESTING.md T3). The other two parts of the addition needed nothing new: `NAME.md §N`
references already resolve by `documents.py`, and the limits on a test binary are
ADR-0023's amendment of 2026-12-04.

## Amendment: a spike's figures found in its committed output

2026-12-04, from the five additions to the audit the owner proposed on 2026-11-21 and
approved at P14's retrospective, reshaped. A spike's report quoted figures from runs whose
output was kept under `out/`, git-ignored, and lost when it was cleaned; none of the 30
spikes committed its output, so a figure copied wrong could not be found. From now a
spike commits its run's output as `output.txt`, and `documents.py` fails where its report
quotes, outside code, a number with a unit of time, size or a share, or with a decimal
point, that is not a number of the output, read with its thousands' separators dropped.
A ratio the report derives is printed by the run too. ADRs and commits quote the report,
so the report is the one place held.

The 30 spikes run before are listed in `SPIKES_WITHOUT_OUTPUT` and their figures stand as
recorded: their outputs are gone, and running each again would measure another machine
and toolchain, not check what was written. The list only shrinks. A planted spike failed
without an output, passed with one holding its figures, and failed when one figure
differed by its last digit (TESTING.md T3).

## Amendment: a figure found apart from the number before it

- **Date**: 2026-12-06

The first spike held to its output, `spikes/codegen/` (B-033), quoted `109.699` from a line
`cache_map_x256 109.699 ms`, and the check failed: reading a number grouped in thousands,
`8 192`, it read `256 109.699` as one, since a space also ends a word. The owner approved,
on 2026-12-06, that the output's numbers are read both ways, grouped and each apart. The
check without the change failed on that spike, and with it passed; `selftest.py`'s case
of a figure one digit off still fails.

## Amendment: a phase document holds no results

- **Date**: 2026-12-11

TESTING.md §3, which says how each check is run, had gathered what runs had measured:
each of pentola's Miri tests in minutes, a local and a GitHub Actions mutation run's
hours, mutants and job-minutes, by date, commit and run, and the version of each tool,
which `.github/workflows/audit.yml` already held. The owner approved, on 2026-12-11, that
a phase document states what to run and how long to expect in words, not what a run gave,
and names a tool's version only by its home; those figures were taken out, as was its
account of which checks closed each milestone through P4, which ADR-0033 records.

## Amendment: a finished spike keeps its report, not its code

- **Date**: 2026-12-14

Each spike builds against `crates/` by path, so a break of the API leaves the spikes before
it unbuildable: on 2026-12-14, 14 of the 33 failed to build against the crates of 3.0.0,
and two more were rewritten to the API that commit broke, though neither will run again.
Checked at the commit each was last committed at, every spike with a `Cargo.toml` built but
three: `value`, written against the code its own commit replaced, built at that commit's
parent, and `farfield` and `sah`, whose crates `run.sh` makes, were not run. The code in
the tree serves no reader. The report and output are what an ADR quotes, and git keeps
the code at the commit it ran at. The owner decided, on 2026-12-14, as proposed:

- A spike whose question is answered keeps in `spikes/<name>/` its `REPORT.md`, its
  `output.txt`, and any file or directory that a tracked file outside `spikes/` names
  by its path under the spike. For example, `spikes/vdbread/oracle/`, which made test
  vectors, and `spikes/vtk/check.py`, which checks brodo's VTK files. Its other files
  are removed, in the commit that lands its ADR.
- Its report names, in a line `Run at` and a commit, the commit whose tree holds its code
  as it was run. If the spike ran against the crates of another commit, that commit
  follows `against`. `git worktree add <dir> <commit>` gives the spike back as it ran.
- `documents.py` fails where a spike whose report has that line holds another file, or
  where the line names a commit that does not hold `spikes/<name>/REPORT.md`. A spike
  without the line is in progress, and keeps its code.
- The 33 spikes in the tree get the line, and their code is removed, in the commit of
  this amendment.

## Amendment: a defect's range measured on both sides

- **Date**: 2026-12-25

`spikes/hermiteops/` found openings and closings wrong for a small radius and gave the
range as below about a quarter of a voxel; measured again for the fix, over more shapes,
it reached about 0.3. The radii just past the stated end had not been measured on every
shape.

The owner decided, on 2026-12-25, as proposed: a defect's range is stated only once
measured on both sides of where the defect ends, on every shape tried (PLANNING.md §3).
Held by review alone.

## Amendment: a rule's steps apart from its row

- **Date**: 2027-01-01

Three rows of TESTING.md's tables, T11's, V9's and the gate's, had grown to over 1200
characters each, the rule and the steps that carry it out in one cell. The rule stayed in
its row, and its steps went to a list under the table or in §3, in the words they had. No
rule was tightened or loosened. The owner approved it, on 2027-01-01.

## Amendment: the rules taken stock of

- **Date**: 2027-01-01

The owner asked, on 2027-01-01, that the rules be taken stock of. Of the 56 numbered ones, 20
were held by a script whole, 23 in part and 13 by review alone; none was without a word on
what holds it, and none was found unneeded. What was found was in how they were written. The
owner decided, the same day, as proposed:

- A row states its rule, and its steps follow the table, for S1, S5, T3, T6, T10, V4, V8 and
  CODING.md's Rule 4, as the amendment before did for T11 and V9. A spike's rules are a list.
- A condition met for good, a version long passed, is left out of a rule.
- A fact AUDITING.md repeated from TESTING.md is stated in one of them, and the copy of
  `fuzz/Cargo.toml` in TESTING.md is a link to the file.
- T6's row had been broken over two lines since 2026-12-14, which ended its table there where
  it is shown. `documents.py` fails on a row that does not end its line or has not its
  table's number of cells; it found that one and no other.

No rule was loosened and no number changed. Two rules gained a check (ADR-0006, ADR-0011).
