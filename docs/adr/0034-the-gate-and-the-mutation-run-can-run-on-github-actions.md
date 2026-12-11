# ADR-0034: The gate and the mutation run can run on GitHub Actions

- **Status**: Amended
- **Date**: 2026-10-24

Condensed on 2026-11-08 (ADR-0001): each decision is kept with its reason and what it set
aside; the text before is in git, this file as of `53f69d5`.

## Context

P3's mutation run took about 45 hours on the owner's machine, two jobs at a time, and
82 of brodo's 96 timeouts came before any test failed, the machine's other work slowing
the suite past its timeout (2026-10-23). GitHub's documents (2026-10-24) gave: a job runs
six hours at most; standard runners are free for a public repository, a private one's
2,000 minutes a month then $0.006 a minute. cargo-mutants' `--shard k/n` runs one of n
parts of the mutants, leaving their reports to be taken together. Two of the gate's checks
read files kept only on the owner's machine: the local list of forbidden sources
(AGENTS.md S1) and the personal rules (AUDITING.md §2), which cannot be put on a remote
machine without leaking what they guard.

## Decision

The owner decided, on 2026-10-24 unless dated otherwise.

- **Two workflows.** `.github/workflows/audit.yml` runs the gate, and
  `.github/workflows/mutants.yml` the mutation run in shards, a last part taking their
  reports together. On GitHub Actions the gate skips the two checks that read the owner's
  local files and says so; the gate run on the owner's machine before every push still
  runs them, so no check is lost (shown, 2026-10-25, by the gate with `GITHUB_ACTIONS=true`
  passing and failing at exactly those two without it).
- **When they run.** `audit.yml` runs on each push to `main` and by hand, from
  2026-10-25, when the repository went public and standard runners became free; it passes
  the gate the commits the push brought, `COMMIT_RANGE`, held to `commit_msg_check.py`
  (2026-11-02). `mutants.yml` runs by hand only. No pull request starts either, so no
  fork's code runs on the repository's runners. Before going public, the owner had the
  history rewritten by `git filter-repo --replace-text`, the names of the local list's
  projects and of one project's component leaving every commit, and force-pushed `main`
  and the tags.
- **Other platforms** (2026-11-04). `audit.yml`'s job `platforms` runs the gate's
  `cargo test --workspace --all-features` on `macos-15` (arm64) and `windows-2025`
  (x86-64), each to its end whatever the other gives: the `mmap` feature, paths and
  `mestolo`'s refusals had never run on Windows. The rest of the gate does not depend on
  the platform and runs on Linux alone, as do fuzzing, Miri, the mutation run and the
  benchmarks.
- **The mutation run's shape.** 160 shards by default, about 23 mutants each, within six
  hours (2026-10-27: at 80 two of colino's heaviest were cut off); the timeouts run again
  under 1800 s in a matrix of 20 parts, `--shard k/20`, since GitHub Free runs 20 jobs at
  once and one job running them all was cut off. A part lists the mutants it is dealt and
  fails unless it reports each timeout among them (2026-11-02); a deleted struct field,
  which `--re` lets through, is run but not judged. Further arguments reach `mutants.py`
  through `MUTANTS_ARGS`, split as a shell splits words with nothing expanded, and each
  shard keeps `rss_guard.log` beside its report (2026-11-02: unquoted, a glob was
  expanded by the shell). `mutants.py --report` and `--patient --from` take the shards'
  reports (ADR-0023).
- **What runs is pinned** (2026-10-24, after a review by Anthropic's article on
  attack-surface reduction found two ways in for someone controlling a dependency of the
  build). Each action is pinned to a release's commit, the release named beside it, not a
  movable tag. betterleaks is fetched from its release and checked against the SHA-256
  GitHub states for the asset.
- **One version of each tool** (2026-11-07). The gate fails where the betterleaks that runs
  is not the version `audit.yml`'s URL names, or the running `cargo-deny`,
  `cargo-mutants` or `cargo-semver-checks` not the version `audit.yml`'s `cargo install`
  line names, or where a workflow installs another version of one: those lines are each
  version's one home. The gate on GitHub had failed ten times in two days, unread, after
  Homebrew raised the owner's betterleaks to 1.10.0 while `audit.yml` installed 1.9.0,
  which read the configuration file unasked.
- **The run read** (2026-11-07). The last push's run, every job, is read before the next
  commit lands, and a failure fixed first (TESTING.md §4), held by nothing since the gate
  needs no GitHub access.
- **The workflows are rules**: AGENTS.md lists `.github/workflows/`, and the `commit-msg`
  hook asks an ADR of a commit touching them.

## Consequences

- A private repository's 2-core runner took about 5.3 minutes a mutant against about 2 on
  the owner's machine (2026-10-25); public, the runs cost nothing, and a whole run takes
  about its work over 20 jobs.
- What the gate checks on Linux alone is assumed not to depend on the platform.

## Amendment: a mutation run can be timed under cargo-nextest

2026-11-09. The run on `d6422e2` took about 9 hours and 7673 job-minutes. The shards of
the run on `f58a490`, cancelled once superseded, show where the time went: of 4656 mutants,
the tests of the 4137 caught by a test spent about 10330 minutes in test binaries that
passed before the one that failed, and 1740 in that one, since `cargo test` runs the
binaries in a fixed order and stops only at a failed one. cargo-mutants can run the tests
under cargo-nextest, which runs each test in its own process, across binaries at once, and
with `--max-fail=1:immediate` (0.9.111 on) ends the run at the first failure.

The owner decided, on 2026-11-09:

- **`mutants.yml` takes `test_tool`**, `cargo` by default or `nextest`, given to
  cargo-mutants as `--test-tool` in each job; with `nextest`, the shard and patient jobs
  install it. The verdict is unchanged (TESTING.md T11): a run under each is timed and
  their outcomes compared before either is made the default, which would amend ADR-0023.
- **`cargo-nextest` is pinned as the other tools are**, in `audit.yml`'s `cargo install`
  line, its one home, and held by the gate's `[Tools]` step to the version that runs
  (0.9.151, 2026-11-03, Apache-2.0 OR MIT), so the owner's machine runs it too.
- nextest reads the runner `rss_guard.py` is put in as, `CARGO_TARGET_<triple>_RUNNER`, and
  calls it while listing tests as well, when it must write nothing to standard output;
  the guard writes to standard error alone. nextest runs no doctest; in the run on
  `f58a490` none caught a mutant.

## Amendment: no name of the local list in the repository, checked

2026-12-04, from the five additions to the audit the owner proposed on 2026-11-21 and
approved at P14's retrospective. That no name of the local list of forbidden sources
reaches a commit had been checked by hand, last on 2026-11-02. The gate's S1 step now also
runs `provenance_guard.py --scan`: every text file git would commit, every text blob of
the history and every commit message, author and committer are searched for the list's
names without regard to case, and a finding is reported by place, a path, a blob or a
commit, never by name, so that the gate's output writes no name either. A scan that read
no file, blob or commit fails rather than passes. On GitHub the step is skipped with the
rest of S1, the list staying on the owner's machine; the run before a push holds it.

A file planted with a name of a scratch list, and a scratch list naming a phrase found only
in one commit message, each failed the scan, reported by path and by commit (TESTING.md T3).

## Amendment: the gate's tools named whole

- **Date**: 2026-12-12

AUDITING.md's list of the tools the gate needs now names `cargo-nextest`, which the
gate's `[Tools]` step fails without, though it was left out of the list (owner,
2026-12-12).
