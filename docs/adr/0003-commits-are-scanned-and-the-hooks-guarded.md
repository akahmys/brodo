# ADR-0003: Commits are scanned for secrets, personal data and outside paths, and the hooks are guarded

- **Status**: Amended
- **Date**: 2026-10-16

Condensed on 2026-11-08 (ADR-0001): each decision is kept with its reason and what it set
aside; the text before is in git, this file as of `53f69d5`.

## Context

A secret, the owner's name or an absolute path into a home directory, once committed,
stays in the history. Commit hooks are skipped with one flag, and an agent skips them
readily when they fail.

## Decision

The owner decided, on 2026-10-16 unless dated otherwise.

- **What is scanned.** betterleaks scans the staged change (`pre-commit`), the message
  (`commit-msg`), and in the audit the working tree and the whole history. Every text file
  git would commit, staged or in the history, and every SVG, is also passed to
  `betterleaks stdin` by `leak_input.py`, where no path is matched (2026-11-02):
  betterleaks' default allow-list skips `.svg`, `.gltf`, `node_modules/` and more by name.
- **The rules.** The project's extend betterleaks' default, never replace them. Each call
  names `-c .betterleaks.toml`, and the count passes only when more rules load from the
  file than the default holds (2026-11-05: betterleaks 1.10.0 reads the file only when
  given it, and four calls of the gate had run on the default rules alone, which also met
  the former bound of 100). The owner's name is matched by rules kept outside the
  repository, since a committed rule naming a person leaks the name. Commit messages are
  held to the project's rules too (2026-11-02).
- **Paths.** A relative path is resolved against the file holding it and fails when it
  leads outside the project (`scripts/audit/paths.py`). The output directories are listed
  once, `OUTPUT_DIRS` in `scripts/audit/project.py`, and `paths.py` fails when one is
  missing from `.gitignore` or from `.betterleaks.toml`'s allow-list, which names each
  where `.gitignore` ignores it, at the root alone (2026-10-17, 2026-11-02: three lists
  had drifted apart, and `out/` at any depth let `crates/x/out/` be committed unscanned).
  `paths.py` and `documents.py` read the files git would commit, SVGs among them.
- **Everything fails closed**: a missing scanner or rule file stops the commit.
- **The guards are a convenience; the backstop is the audit** (2026-11-02). The audit fails
  while the hooks are not installed. A Claude Code hook, `claude_guard.py`, runs on every
  tool, splits words as the shell does, finds `git` wherever it stands in a command
  (quoted, as a path, after `env`, `sudo`, `command`, shell keywords and in subshells),
  and blocks `--no-verify` however abbreviated or quoted, a change to `core.hooksPath` but
  installing the hooks, git's configuration changed by the environment, an include or an
  alias, a remote's URL, and plumbing that runs no hook. A command written to evade it can
  pass; the audit holds each commit not yet pushed, and on GitHub each commit a push
  brought, to `commit_msg_check.py`, and the history scan holds every commit.
- **Pushing** (2026-10-22). An agent pushes what the gate has passed: `git push origin`
  with `main` or a tag of the form `vX.Y.Z` (TESTING.md V4), and nothing else; any option
  before or after `push` but `-C`, a `+` or `:` in a ref, another remote or ref, and a bare
  `git push` stay blocked. A redirection and its target are dropped before the command is
  split, so that `2>&1` is not read as a ref.
- **The commit message** (2026-11-02) is read up to `git commit -v`'s scissors line, and
  must name an ADR that is staged where a rule file changes; files are listed without
  rename detection, a lint level written as a table is read, and CJK punctuation is
  refused as not English.

## Consequences

Each guard's gaps found by review, 11 of 25 commands, then 10 more, then 13 of 63, were
closed one by one before the guard was made a convenience behind the audit; the audit's
checks of commits and history, not the guard, are what hold.

## Amendment: three texts brought in line with what holds

- **Date**: 2026-11-16

Issue 17 reported three texts behind the checks; read against the files on 2026-11-16,
each was. `.betterleaks.toml`'s comment said the audit failed when fewer than 100 rules
loaded, while `verify_compliance.sh` fails unless more rules load from the file than
betterleaks' default holds (467 against 466, `betterleaks config check`). The gate's
workspace step named V1 and V3 but not V7 and V8, which `workspace.py` checks too. And
AGENTS.md's table of documents left out mestolo's README. The owner approved, on
2026-11-16, each text corrected; no check changed.

## Amendment: Antigravity PreToolUse hooks

- **Date**: 2026-11-29

Antigravity does not read `.claude/settings.json`; its workspace lifecycle hooks live in
`.agents/hooks.json`, pass tool arguments under `toolCall.args` (with shell commands in
`CommandLine` or `command` / `Arguments.command`), and read a JSON decision
(`{"decision": "deny" | "allow", ...}`) from stdout. The owner approved adding
`.agents/hooks.json` and an `--antigravity` flag on `scripts/hooks/claude_guard.py` and
`scripts/hooks/provenance_guard.py` so both guards run in Antigravity with the same rules
and without duplicating logic; `.agents/hooks.json` is listed in `RULE_FILES` and
`AGENTS.md` alongside `.claude/settings.json`.


## Amendment: the guard named for what it guards, and a push followed by a pipe

Dated 2026-12-03. `scripts/hooks/claude_guard.py` became `scripts/hooks/git_guard.py`: it
serves Claude Code and Antigravity alike, through `.claude/settings.json` and
`.agents/hooks.json`, and what it guards is git. A push of `main` to `origin` followed by
a redirection or a pipe, as in `git push origin main 2>&1 | tail -3`, is no longer
refused: a duplication of a descriptor and a redirection to a file are read past before
the push's own arguments are judged, so that what is pushed, and where, is judged as
before; a push with `-q`, `--force`, a `+` refspec or another branch is still refused. The
owner applied the change, since it is to the agents' own guard.

## Amendment: the audit's checks tried on known cases, and a scan of nothing refused

2026-12-04, from the five additions to the audit the owner proposed on 2026-11-21 and
approved at P14's retrospective. A check was shown to fire once, when written (TESTING.md
T3), and nothing held it to firing after. Tried on cases of known answer, betterleaks
exited 0 on a directory that does not exist and on empty input, and the gate piped
`leak_input.py` into it without `pipefail`, so that `leak_input.py` stopping early would
have read as no leak found.

- The gate sets `pipefail`, and the function that gives both halves of the tree and history
  to betterleaks stops at the first that fails.
- Every betterleaks scan of the gate goes through one function, which fails on a finding,
  on an error, and on a scan its log says read no byte; a missing directory, empty input
  and a producer that failed each failed it, plain text passed and a secret failed.
- `scripts/audit/selftest.py`, the gate's second step, copies the working tree under
  `target/selftest/` and runs eleven checks of `scripts/audit/` and `scripts/hooks/` on it,
  each passing as the tree is and failing on a defect it exists to find, the guards
  letting one call through and blocking another. The checks it does not try are named in
  its documentation with what holds each. It took 55 s (2026-12-04, Apple M5), 43 of
  them `mutants.py`'s two listings. With `source.py`'s assert check made to find nothing,
  it failed, naming that case.

## Amendment: a push only of what the gate passed

2026-12-04, from the five additions to the audit the owner proposed on 2026-11-21 and
approved at P14's retrospective, reshaped. That the gate ran before a push, and on what
was pushed rather than on a tree with edits in it, was held by nothing. The gate now
records a pass at HEAD, `target/gate-passed/<sha>`, when the tree held no change from its
start to its end and HEAD did not move; `scripts/hooks/pre-push` refuses a push while the
tree holds a change, tracked or not ignored, and refuses each commit pushed, a tag's
included, that has no such record.

The hook runs no gate itself, as proposed: the gate takes minutes (about 14 on
2026-12-04, Apple M5), longer than an agent's command may run, so a push that ran it
would be cut off midway; refusing and naming the command keeps the push quick. So no
step of the gate moves to the version step: none runs at a push. `selftest.py` holds the
hook to a clean tree with a pass, which it lets through, a file not committed and a commit
with no pass, each refused. On GitHub nothing is pushed, and the record is not read.

## Amendment: the gate run once, after the commit

- **Date**: 2026-12-10

P15's retrospective found the gate run twice for most commits, once on the tree with the
change uncommitted and again on the clean tree the push asks for, about 15 minutes each
(2026-12-10, Apple M5). The owner decided, on 2026-12-10, that the gate runs once a change
is committed, on the clean tree, and that a failure is mended by a further commit gated
again before the push: what lands is what is pushed (TESTING.md §4), and `pre-push`
already refuses a commit with no pass. Before committing, the formatter, the linters and
the tests of the crates changed are run, as the hooks do not run them. Nothing new
enforces it; the hook's refusal is what holds it.

## Amendment: the tests left out where nothing they read changed

- **Date**: 2026-12-25

At 3.1.0 the owner asked whether the version's commit needed the gate: of its 45 minutes
the tests took about 29 (2026-12-25, Apple M5), on the source they had just passed on, and
GitHub Actions ran them again after the push. Of the 106 commits from 2026-12-01 on, 27
changed `.md` files alone. The owner decided, on 2026-12-25:

- **The gate on the owner's machine leaves out `cargo test`**, and nothing else, where only
  documents and the version of the workspace's own crates changed since a commit the tests
  passed at. `scripts/audit/unchanged.py` decides from git, and the tests run wherever it
  fails or cannot tell.
- **What counts as read by a test**: a crate's README, whose code the doctests run;
  docs/formats.md, to be safe, though no test opens it; a dependency's version, a setting,
  a script, a test's data. Comparing with a pass that itself left them out is refused, so
  that every comparison is with a commit they ran at.
- **The tag waits for GitHub's run** on Linux, macOS and Windows, where the tests always
  run (TESTING.md V4, whose order was not said before).

What is given up: a failure of the owner's machine alone, not of the code, is not seen
until the source next changes. Set aside: a gate left out whole, which would lose the scans
only that machine can make (ADR-0034), and the checks a version's number decides.

## Amendment: the gate deletes build output no longer used

- **Date**: 2026-12-25

`target/` had grown to 147 GB and filled the owner's disk: 114 GB in `target/debug`, of it
65 in `incremental` and 47 in `deps`, and 27 in `target/semver-checks`, which held every
release since 1.0.0 (2026-12-25). The owner decided, on 2026-12-25, that the gate begins by
deleting `target/debug` once it is past 20 GiB, by `cargo clean --profile dev`, and from
`target/semver-checks` what belongs to neither the baseline nor the workspace's version. The
records of passes, the logs and the rest of `target/` are kept. The tests and clippy built
again from nothing in 32 s (2026-12-25, Apple M5).

Set aside: building without incremental compilation, which took 16 s in place of 7 after a
line changed in brodo and would leave `deps` growing.

Shown to act (2026-12-25), on a copy with made-up directories: with the limit lowered,
`target/debug` alone was deleted, and of the releases' directories only those of others.

## Amendment: three slow checks left out where only documents they do not read changed

- **Date**: 2026-12-26

The owner asked whether a change to documents needed the whole gate. With the tests left out
it took 333 s (2026-12-26, Apple M5), of them 121 in `semver.py` (V9), 88 in `selftest.py`
(T3), 66 in the scans for secrets and personal data and 35 in `mutants.py` (T11). Of the 122
commits from 2026-12-01 on, 28 changed only documents that none of the three reads, and 2
more only documents that one or two of them do not. The owner decided, on 2026-12-26:

- **The gate on the owner's machine leaves each of the three out** where only documents
  changed since a commit it passed at with that check run: the documents the tests' rule
  above names, less ARCHITECTURE.md for T11, which holds an exclusion to it, and
  CHANGELOG.md for V9, which reads there the breaks declared. A change of the version runs
  all three, though it leaves the tests out.
- **Each check has a record of its own**, `target/gate-ran/<check>/<sha>`, holding the
  release tag V9 compared with: once a release is tagged, the pass before it says nothing of
  the new baseline (TESTING.md V4).
- **The scans stay**, since a document may hold a secret or a forbidden name as well as a
  source may, and so does every check of a few seconds.

What is given up: `selftest.py` tries its cases on a copy of the tree, documents included, so
a document that upsets a case is seen on GitHub Actions, where everything always runs, and on
the owner's machine only at the next change of another file.

Shown to fire (2026-12-26): `selftest.py` holds `unchanged.py` to eleven cases more, each a
change after which a check must run; with the documents of T11 and V9, the version and the
baseline each no longer looked at, the four cases on them failed.

The commit that brought this, `3a6a758`, passed on the owner's machine and failed on GitHub
Actions (2026-12-26): `unchanged.py`, now run before `selftest.py`, imports `semver.py`, and
Python left a `__pycache__` in the tree, which went into the copy `selftest.py` tries its
cases on. The owner's Python writes its caches outside the tree, and so showed nothing. The
gate now runs Python with `PYTHONDONTWRITEBYTECODE` set. With the caches written beside the
scripts, as on Linux, the same 13 cases failed on the owner's machine without it, and all 37
passed with it.

## Amendment: the quick checks run before a long one

- **Date**: 2027-01-01

In P18 a breach of CODING.md's Rule 3 was found after hours of measuring, which were run again
on the mended code, and an exclusion gone stale failed the gate after its 720 tests. The
owner decided, on 2027-01-01, that formatting, clippy by feature and the audit's quick
scripts pass before a benchmark, a mutation run or the gate (TESTING.md §4). Held by review
alone.
