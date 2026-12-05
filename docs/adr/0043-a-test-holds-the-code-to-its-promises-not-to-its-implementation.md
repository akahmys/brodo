# ADR-0043: A test holds the code to its promises, not to its implementation

- **Status**: Amended
- **Date**: 2026-10-28

## Context

T11 passed only when no mutant was missed, and let a mutant be excluded only "when no test
can tell it from the original"; T3 asked a break larger than a test's tolerance; and no
rule said what a test may assert. A mutant that moved a result within rounding, or chose
another of several broken rules to name, could then only be killed, by tightening a
tolerance or pinning an order, and T2 kept what was tightened. Answering P5's final
mutation run (2026-10-28), tests were written that held a wall's thickness to 10⁻¹³ where
`Thin::least` documents no accuracy and its neighbours use 10⁻⁹, an option's refusal to
its message's wording and to limits no document states, and a Hermite set's refusal to
the first of several broken faces in the order they are checked. A review of every test
found these and a few older ones of the same kind; the rest assert promises or reference
computations.

## Decision

The human decided, on 2026-10-28:

- **T12.** A test asserts what a promise states, or what a reference computation in the
  test gives: ARCHITECTURE.md, docs/formats.md, a public item's documentation, or, for a
  unit test, the documentation of the item it tests. A behaviour worth holding that no
  document states is written into one first, in the same commit. A tolerance is no
  tighter than the promise it checks unless the test says why; where several broken rules
  could be named, the test breaks one, unless the order is a promise. Held by review.
- **T11's equivalence is under the contract.** A missed mutant whose difference breaks a
  promise is killed; one that gives the same result for every input, or differs only
  where a promise leaves the result open, or only on input a documented limit refuses, is
  excluded with the human's approval, its comment ending in that kind and where it is
  written. `mutants.py` checks the kind is there; whether it is true, review.
- **T2's way back.** A test that holds more than a promise is brought to the promise, its
  tolerance loosened or its assertion weakened, under this record rather than a new one.

## Consequences

- A test names, in its documentation, the promise it checks when that is not plain from
  its name, so that review can hold it to T12.
- Some mutants that tests killed before are excluded instead, each with where its
  difference is left open, and a promise too loose to say so is tightened in its
  document, not in a test.
- The tests the review found are brought to their promises.

## Amendment: a promise's homes

- **Date**: 2026-10-28

A review of every promise against ARCHITECTURE.md §1 (2026-10-28) found that nothing said
where a promise lives: T12 let a unit test rest on a private item's documentation, so a
doc comment written beside the code made it a promise, and T11's WHERE was checked for its
form only, so seven exclusions rested on a private function, on sections that said
nothing of what they left open, or on items silent about it. The human decided that:

- a promise has three homes, ARCHITECTURE.md for behaviour, docs/formats.md for bytes and
  a public item's rustdoc for its API (AGENTS.md); a private item's documentation
  promises nothing;
- an exclusion's WHERE is one of them, a section that exists or a public item by its path,
  whose text says "not promised" for `open` or "refused" for `unreached`: silence leaves
  nothing open. `mutants.py` checks each;
- a unit test of a private item holds it to its documentation only where a public promise
  rests on it, naming that promise.

The seven are now grounded in words written where a user reads them: §4.9 and §5.1, and
the documentation of `Thin::least`, `Accuracy::Approximate`, `crossing` and `BadOption`.
Shown to fire: before those words were written the check failed on all seven, and on a
module or an item that is not public.

## Amendment: a stated range held at its ends

- **Date**: 2026-12-06

`colino::winding`'s documentation states the sizes of mesh over which the winding number
holds, measured on 2026-10-27 and held by no test. At B-028 (issue 27) a new form of the
far-field term gave NaN from a mesh of 10⁴⁵, inside the range; the spike found it, and a
test of the approximation's range was added with the change. The exact sum's range,
10⁻¹⁰⁰ to 10¹⁰⁰, was still held by none. The owner decided, at P14's retrospective on
2026-12-06, that a range a promise states, of sizes or magnitudes over which a result
holds, is held by a test at each of its ends (TESTING.md T12), and the exact sum's was
given one, `the_exact_sum_holds_over_the_stated_sizes`, which fails at 10⁻¹⁰⁰ with the
solid angle's denominator formed from squared lengths. Which promises state a range,
nothing checks.
