# Planning

> **Phase: planning.** How work is sized, started, stopped and decided. The rules for the
> code itself are in [CODING.md](CODING.md).

A rule here that names no check is held by review alone (ADR-0001).

## 1. A unit of work

1. **Start** by reading [ROADMAP.md](ROADMAP.md) §1 (status), after AGENTS.md; a task
   handed to a subagent carries the rules it needs instead.
   A GitHub issue becomes work only once the owner has labelled it `owner-approved`
   (AGENTS.md S5).
2. **Size** a unit as about one test made to pass.
3. **End** by overwriting ROADMAP.md §1: what was done, the next step, and every
   unresolved problem. It is a snapshot, not a log; history is in git. A commit that adds
   an ADR or ticks a box in ROADMAP.md changes §1, which `commit_msg_check.py` checks in
   the hook and the audit; whether §1 is true, nothing.
4. **Stop when stuck.** After three attempts that fail to explain a failure or a mismatch,
   stop. Record in ROADMAP.md §1 what fails, where, by how much, what was tried, and the
   hypothesis. Do not loosen the tolerance or the test (TESTING.md T2).

## 2. What needs an ADR

An ADR ([docs/adr/README.md](docs/adr/README.md)) is written, and accepted by the human,
before any of these:

1. **A change to the design** ([ARCHITECTURE.md](ARCHITECTURE.md)).
2. **Answering an open question** (ROADMAP.md §3). A measurement answers one, a spike's or
   another the ADR records, or the human sets it aside for now; an implementation that
   settles it in passing is a defect.
3. **An exception** that a rule in CODING.md or TESTING.md says needs one.
4. **A second mechanism for a purpose one already serves.** The ADR removes one of them.
5. **A change to a rule** (AGENTS.md, "Changing the rules").

What only applies a rule is not an ADR nor an amendment: a run's results, a test written
for a mutant, a baseline kept or recorded again go in the commit and, while open, in
ROADMAP.md; an exclusion approved for `.cargo/mutants.toml` adds one line to ADR-0023's
list (ADR-0001). Held by review alone.

An ADR's claims about the code as it is (a size, a layout, what a function returns or what
can be counted) are established by running something before the human decides, as
AGENTS.md's "Measurement outranks documentation" asks; a claim found wrong while
implementing goes back to the human as an amendment before the work lands. A claim that
holds for every input is measured on each kind of input the design accepts, such as a
badly oriented, holed or degenerate mesh (ADR-0026), not only on well-made ones. A number
an ADR sets, a distance, a threshold or a bound, is tried on the case at its edge before
it is proposed. An ADR states as the human's decision only a point the human answered in
the session, each put to the human before it is written. Held by review alone (ADR-0001).

## 3. Spikes

A spike is a throwaway prototype that answers an open question by measurement. It is run
only when the human asks, lives in `spikes/`, and is never imported by `crates/`. Its
deliverables are a measurement report and the ADR built on it. A report that weighs a
method's cost measures it at the size and on the shapes the method will meet: for a mesh,
one of about 10⁵ triangles and one of slivers (ADR-0001). Before it times a case, a spike
asserts that the case holds what its report says is measured, such as the chunks a region
reads, so that a timing of nothing stops the run. A spike that decides how a format is
read measures, from what the producers to be read write, the inputs the reader will refuse
or skip as well as those it reads. A defect's range, in a spike's report or any other, is
stated only once measured on both sides of where the defect ends, on every shape tried.
Its run's output is committed as `output.txt` beside
its report, and every figure the report quotes is found in it, so that a figure copied
wrong, or kept from a run before the last, is caught; a figure derived from others, a
ratio or a difference, is printed by the run too. An ADR or a commit quoting a spike
quotes its report. Enforced by `scripts/audit/documents.py`: the output exists and holds
every figure of the report outside code, a number with a unit or a decimal point, but for
the spikes run before the rule, listed in `SPIKES_WITHOUT_OUTPUT` in
`scripts/audit/project.py`, whose figures stand as recorded; that the output is the run's,
and the rest, review alone (ADR-0001).

Once its ADR lands, a spike keeps only its report, its output, and what a file outside
`spikes/` names by its path under it; its report names the commit it ran at, `Run at
<commit>`, and the commit of the crates it ran against if another, `against <commit>`,
from which `git worktree add` gives it back. Enforced by `scripts/audit/documents.py`: a
report with the line beside any other file, or naming a commit that does not hold it,
fails; that the commit is the one run, review alone (ADR-0001).

## 4. Keeping it small

Before adding a decision, a type or a mechanism, look for an existing one it can join
(§2, item 4; AGENTS.md S4).

## 5. Writing a plan

Before a structural change, state:

1. **The goal**, and what outcome counts as reaching it.
2. **What needs a decision** (§2), as a question for the human.
3. **The changes**, by crate, marked `[NEW]`, `[MODIFY]` or `[DELETE]`.
4. **The check that would fail if the change were wrong.** A verification plan that
   cannot fail is a list of commands.

Decisions go to `docs/adr/`, sequencing to ROADMAP.md. There is no standing plan file.

## 6. Finding out how something works

Never guess at an implementation, a schema, an API, or a library's behaviour.

1. **Run something.** Names, doc comments and documents are claims about the code.
2. **Read the documentation** of a dependency, format or paper before relying on or
   describing it, and cite it with its version; for a dependency, run it as well. Read
   only what AGENTS.md S1 allows. Memory is not a source.
3. **Say where you looked.** A search feels exhaustive from inside its own boundary.
4. **Make a search find something before trusting that it finds nothing.** A wrong
   pattern and an absent thing look the same.
5. **Read whole definitions**: structs, enums and traits entire, and what `lib.rs`
   exports and `Cargo.toml` declares.
6. **Look up, never recall, anything outside the repository** (a release, a crate, a
   format's specification, a paper) **and compute any figure** (a size, a count, a magnitude)
   before writing it.
7. **Compare results as numbers** (by bits, or within a tolerance), never as text: how a
   number is printed differs between languages and formats.

## 7. Retrospective and refactoring

A unit of work that looks back, then tidies up, held before every milestone closes and
whenever a unit leaves duplication behind (ADR-0004). Unlike the closing checks the human
chooses (ADR-0033), it is never left out.

1. **The retrospective** sets what happened since the last one against the rules: every
   claim a measurement later corrected, every check found passing without checking, every
   procedure that had to be redone. Each becomes a proposal for a rule, a check or a
   procedure, and the human decides it (AGENTS.md, "Changing the rules"). What is
   decided lands in the ADR on its topic; the rest is not recorded, since history is in
   git.
2. **Refactoring looks at the code the milestone changed**, `git diff v<previous>..HEAD`
   under `crates/`, for:
   - **repetition**: the same steps written twice, kept in one place;
   - **names**: one thing named two ways, or a name that no longer says what the item does;
   - **shape**: a function doing two things, or two like items that take or return their
     values differently;
   - **dead code**: an item, feature, mutant exclusion or test-list entry nothing needs
     any more;
   - **comments** that describe code as it was.

   Its commit says what was found under each, or that nothing was.
3. **Refactoring changes no behaviour.** Outputs and the public API stay as they are. Tests
   are not changed, beyond TESTING.md T2. The gate passes before and after. A change that
   alters an output or the API is not refactoring, and is planned as its own unit.

Enforced by `scripts/audit/documents.py`: every milestone in ROADMAP.md §2 lists
`The retrospective and refactoring (PLANNING.md §7)`, ticked before its version is; whether
the unit was done well, and what its refactoring looked at, **nothing**.
