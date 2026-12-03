# ADR-0004: A retrospective and refactoring close every milestone

- **Status**: Amended
- **Date**: 2026-10-16

## Context

The same kinds of error recur unless something collects them: claims written from memory
and later corrected by measurement, checks that pass having checked nothing, and
procedures redone. Duplication also builds up across units of work.

## Decision

- A unit of work that is a retrospective, then refactoring, is held before every
  milestone closes and whenever a unit leaves duplication behind (PLANNING.md §7).
- The retrospective turns each corrected claim, vacuous check and redone procedure into a
  proposal, which the human decides as any rule change.
- Refactoring changes no behaviour: tests stay as they are and the gate passes before and
  after.

## Consequences

Each milestone's checklist in ROADMAP.md carries the item; nothing else enforces it.
Lessons that are not decided into a rule or a check leave no record beyond git.

## Amendment: which checks a milestone closes with

- **Date**: 2026-11-02

From P5 on, the human chooses which of the closing checks this record holds a milestone
to, by its content, and the milestone's checklist lists them (ADR-0033).

## Amendment: never left out, and checked

- **Date**: 2026-11-12

P10, P11 and P12 closed without a retrospective, none of their checklists having listed
it, while in those days a release's tag left V9's set-aside tests stale and failed the gate
on GitHub after the push, two readers of the Hermite format agreed while both were wrong,
and a benchmark's drift was described as between processes when it was between sessions.
The owner decided, on 2026-11-12, that every milestone closes with the retrospective and
refactoring again, whatever closing checks it is given (ADR-0033), and that it be checked:
`scripts/audit/documents.py` fails where a milestone in ROADMAP.md §2 does not list
`The retrospective and refactoring (PLANNING.md §7)`, or ticks its version before it.
Whether the unit was done well stays held by review.

## Amendment: what refactoring looks at

- **Date**: 2026-11-18

PLANNING.md §7 said only that refactoring changes no behaviour, not what it looks at, and
P12's and P13's refactoring looked for repetition alone. Saying that nothing needs tidying
means something only once what is looked at is fixed. The owner decided, on 2026-11-18,
that refactoring looks at the code the milestone changed for repetition, names, shape,
dead code and stale comments, that its commit says what was found under each, and that
the public API stays as it is. What it looked at is held by review, not checked: a check
on the commit message would pass a list written without looking.

## Amendment: the workspace refactored whole, and the tooling with it

- **Date**: 2026-12-03

The owner set, on 2026-12-03, a refactoring of the whole workspace in P14, looking beyond
the code a milestone changed: every crate, the audit and hooks, and the documents. Within
the code little was repeated: colino's bounded read of a file, the same steps as brodo's,
now calls brodo's, hidden as ADR-0057 hides an item, promising nothing; and `archive.rs`
and `analysis.rs`, of about 1 500 and 950 lines, are cut into files by role, their items
and API unchanged, the exclusions and lists that name their files moving with them. In the
tooling a provision for an `xtask` crate that never existed, in five rules of CODING.md and
four scripts, is removed, so that a rule names only what is there; an `xtask`, if one is
added, brings its rules back with it. The mutants check, which reads a public item's
documentation to see that an exclusion's reason is promised, follows the parent module's
`pub use` into the child file that defines the item, since a split module's items are
defined there.

The byte cursors of `cache.rs` and `vdb_read.rs`, first in the scope, stayed two: one seeks
and names what it reads at each call, the other is consumed and names it once, and made one
their calls grew longer and which error a malformed file is refused by could change. The
owner decided so on 2026-12-03. The guard's renaming and its letting a push be piped or
redirected, a change to the agents' own guard, were left to the owner to apply under
ADR-0003.
