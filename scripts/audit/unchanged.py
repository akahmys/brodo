#!/usr/bin/env python3
"""Whether the gate may leave the tests, or a slow check, out at HEAD (TESTING.md §4,
ADR-0003).

With no argument, the tests. They may be when the last commit before HEAD at which it passed
with them, an empty file `target/gate-passed/<sha>`, differs from HEAD in nothing a test
reads: only in the documents at the root and under `docs/`, but docs/formats.md, and in the
version of the workspace's own crates, in `Cargo.toml` and the two lock files. A crate's README is code
the doctests run, and so no such document. A pass without the tests is a file that says
so, and is no commit to compare with.

With the name of a check of `ALSO_READ`, that check. It may be left out when the last commit
before HEAD at which it ran and the gate passed, a file `target/gate-ran/<check>/<sha>`
holding the release tag then the baseline (TESTING.md V9), differs from HEAD in those
documents alone, no version among them, nor a document the check reads, and the baseline is
the same: a tag set since then gives V9 another release to compare with.

Exits 0 and prints that commit, or exits 1 and prints why the tests or the check run. They
run on GitHub Actions always, with a change in the tree, and wherever this fails.
"""

import os
import re
import subprocess
import sys
from pathlib import Path

from semver import baseline

ROOT = Path(__file__).resolve().parent.parent.parent
PASSED = ROOT / "target" / "gate-passed"
RAN = ROOT / "target" / "gate-ran"
DOCUMENT = re.compile(r"[^/]+\.md|docs/.+\.md")
READ_AS_FORMAT = "docs/formats.md"
# The checks left out by themselves, each with the documents its verdict rests on: `selftest.py`
# reads none, `mutants.py` where a promise is written, `semver.py` the breaks declared.
ALSO_READ = {"T3": [], "T11": ["ARCHITECTURE.md"], "V9": ["CHANGELOG.md"]}
MANIFEST = "Cargo.toml"
LOCKS = ["Cargo.lock", "fuzz/Cargo.lock"]
FILE = "100644"


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=True).stdout


def unversioned(path: str, text: str) -> str:
    """`text` with each version of the workspace's own crates taken out."""
    if path == MANIFEST:
        text = re.sub(r'(?m)^(\[workspace\.package\]\nversion = )"[0-9.]+"$', r"\1", text)
        return re.sub(r'(?m)^([a-z]+ = \{ path = "crates/[a-z]+", version = )"[0-9.]+"', r"\1", text)
    names = "|".join(sorted(p.parent.name for p in ROOT.glob("crates/*/Cargo.toml")))
    # A package of the registry states its source next; one of the workspace does not.
    return re.sub(rf'(?m)^(name = "(?:{names})"\nversion = )"[0-9.]+"\n(?!source = )', r"\1\n", text)


def read(base: str, check: str) -> list[str]:
    """The files changed from `base` to HEAD that `check`, or with none a test, may read."""
    fields = git("diff", "--raw", "--no-renames", "--no-abbrev", "-z", base, "HEAD").split("\0")
    out = []
    for entry, path in zip(fields[::2], fields[1::2]):
        before, after = entry.lstrip(":").split(" ")[:2]
        if DOCUMENT.fullmatch(path) and path not in [READ_AS_FORMAT, *ALSO_READ.get(check, [])] \
                and {before, after} <= {FILE, "000000"}:
            continue
        if not check and path in [MANIFEST, *LOCKS] and before == after == FILE:
            old, new = (unversioned(path, git("show", f"{at}:{path}")) for at in (base, "HEAD"))
            if old == new:
                continue
        out.append(path)
    return out


def comparable(sha: str, check: str) -> bool:
    """Whether the gate passed at `sha` with `check` run, or with none the tests."""
    if check:
        record = RAN / check / sha
        return record.is_file() and record.read_text().strip() == baseline()[0]
    record = PASSED / sha
    return record.is_file() and record.stat().st_size == 0


def main() -> int:
    check = sys.argv[1] if len(sys.argv) > 1 else ""
    if check and check not in ALSO_READ:
        print(f"{check} is no check left out by itself")
        return 1
    if os.environ.get("GITHUB_ACTIONS") == "true":
        print("on GitHub Actions everything runs")
        return 1
    if git("status", "--porcelain"):
        print("the tree holds a change not committed")
        return 1
    for sha in git("rev-list", "HEAD").split()[1:]:
        if comparable(sha, check):
            changed = read(sha, check)
            if changed:
                print(f"{len(changed)} files {check or 'a test'} may read changed since {sha[:7]}: {', '.join(changed[:3])}")
                return 1
            print(sha[:7])
            return 0
    print(f"no commit before HEAD has a pass with {check or 'the tests'} to compare with")
    return 1


if __name__ == "__main__":
    sys.exit(main())
