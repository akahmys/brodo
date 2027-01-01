#!/usr/bin/env python3
"""The audit's own checks tried on cases of known answer (AUDITING.md, ADR-0003).

Each hand-written check of `scripts/audit/` and `scripts/hooks/` is run on a copy of the
working tree, `target/selftest/`, once as it is, where it must pass, and once with a
defect it exists to find, where it must fail; a guard is given a call it must let through
and one it must block. A check that passes a case it should fail, or fails one it should
pass, fails this, so that a check broken into passing everything is found in every gate.

Not tried here, each held otherwise: `formats.py`, by the tests that run it on every
golden file (TESTING.md T13); `tests.py` and `semver.py`, whose cases need the workspace
built again in the copy; `workspace.py` and `mutants.py --run`, likewise; `project.py`,
settings read by the rest; `verify_compliance.sh`, whose wrapper of betterleaks was tried
when written (ADR-0003's amendment of 2026-12-04).
"""

import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Callable, Optional

ROOT = Path(__file__).resolve().parent.parent.parent
COPY = ROOT / "target" / "selftest"
RAN = COPY / "target" / "gate-ran"
PY = sys.executable


def git(*args: str, cwd: Path = COPY) -> str:
    return subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True,
                          check=True).stdout


def commit(message: str) -> None:
    git("add", "-A")
    git("-c", "user.name=selftest", "-c", "user.email=selftest@invalid",
        "commit", "-q", "--no-verify", "-m", message)


def make_copy() -> None:
    """The working tree, tracked and untracked files git would commit, as a commit of a
    repository of its own, so that a case can be undone by a checkout; and before it one of
    another ROADMAP.md, and before that one of another version too, for `unchanged.py`."""
    shutil.rmtree(COPY, ignore_errors=True)
    COPY.mkdir(parents=True)
    git("init", "-q")
    # The repository's objects, so that a commit a spike's report names resolves (ADR-0001).
    common = git("rev-parse", "--path-format=absolute", "--git-common-dir", cwd=ROOT).strip()
    (COPY / ".git" / "objects" / "info" / "alternates").write_text(f"{common}/objects\n")
    names = git("ls-files", "-co", "--exclude-standard", "-z", cwd=ROOT).split("\0")
    for name in filter(None, names):
        source = ROOT / name
        if source.is_file():
            target = COPY / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, target)
    version = re.search(r'(?m)^version = "([0-9.]+)"$', (COPY / "Cargo.toml").read_text()).group(1)
    changed = ["Cargo.toml", "Cargo.lock", "fuzz/Cargo.lock", "ROADMAP.md"]
    now = {name: (COPY / name).read_text() for name in changed}
    for name, text in now.items():
        own = re.sub(rf'(?m)^(name = "[a-z]+"\n|\[workspace\.package\]\n)version = "{version}"\n(?!source)',
                     r'\1version = "0.0.1"\n', text)
        own = re.sub(rf'(path = "crates/[a-z]+", version = )"{version}"', r'\1"0.0.1"', own)
        (COPY / name).write_text(own + ("\n- selftest\n" if name == "ROADMAP.md" else ""))
    commit("selftest, a version before")
    for name, text in now.items():
        (COPY / name).write_text(text + ("\n- selftest, again\n" if name == "ROADMAP.md" else ""))
    commit("selftest, a document before")
    (COPY / "ROADMAP.md").write_text(now["ROADMAP.md"])
    commit("selftest")
    git("tag", "selftest-start")


def reset() -> None:
    git("reset", "-q", "--hard", "selftest-start")
    git("clean", "-fdq")
    # The passes the gate records: with the tests at the first commit, without at the others,
    # and with each slow check at the second, no release being tagged in the copy.
    passed = COPY / "target" / "gate-passed"
    shutil.rmtree(passed, ignore_errors=True)
    passed.mkdir(parents=True)
    first, second, last = git("rev-parse", "HEAD~2", "HEAD~", "HEAD").split()
    (passed / first).touch()
    (passed / second).write_text("without the tests\n")
    (passed / last).write_text("without the tests\n")
    shutil.rmtree(RAN, ignore_errors=True)
    ran_against("\n")()


def committed(edit: Callable[[], None]) -> Callable[[], None]:
    def both() -> None:
        edit()
        commit("selftest, a defect")
    return both


def only_without_tests() -> None:
    (COPY / "target" / "gate-passed" / git("rev-parse", "HEAD~2").strip()).write_text("without the tests\n")


def ran_against(baseline: str) -> Callable[[], None]:
    def edit() -> None:
        for check in ("T3", "T11", "V9"):
            (RAN / check).mkdir(parents=True, exist_ok=True)
            (RAN / check / git("rev-parse", "HEAD~").strip()).write_text(baseline)
    return edit


def reported(verdict: str) -> Callable[[], None]:
    """A staged change to a crate with a benchmark, its message stating a result and its last
    report newer, giving one item `verdict`."""
    def edit() -> None:
        stage(LIB, "// selftest\n")()
        (COPY / MESSAGE).write_text("Change a source\n\nBenchmarks: selftest\n")
        report = COPY / "out" / "bench" / "brodo" / "report.tsv"
        report.parent.mkdir(parents=True, exist_ok=True)
        report.write_text(f"name\tverdict\nselftest\t{verdict}\n")
    return edit


def append(path: str, text: str) -> Callable[[], None]:
    def edit() -> None:
        (COPY / path).parent.mkdir(parents=True, exist_ok=True)
        with open(COPY / path, "a", encoding="utf-8") as f:
            f.write(text)
    return edit


def replace(path: str, old: str, new: str) -> Callable[[], None]:
    def edit() -> None:
        file = COPY / path
        text = file.read_text()
        if old not in text:
            raise SystemExit(f"selftest: {path} no longer holds {old!r}; update the case")
        file.write_text(text.replace(old, new, 1))
    return edit


def stage(path: str, text: str) -> Callable[[], None]:
    def edit() -> None:
        append(path, text)()
        git("add", path)
    return edit


def hook_call(command: str) -> str:
    return json.dumps({"tool_name": "Bash", "tool_input": {"command": command}})


def written(path: str, content: str) -> str:
    return json.dumps({"tool_name": "Write", "tool_input": {
        "file_path": str(COPY / path), "content": content}})


def clippy_finding(lint: str) -> str:
    return json.dumps({"reason": "compiler-message", "message": {
        "code": {"code": lint}, "level": "warning", "message": "selftest",
        "rendered": f"warning: selftest\n  --> crates/brodo/src/lib.rs:1:1\n",
        "spans": [{"file_name": "crates/brodo/src/lib.rs", "line_start": 1,
                   "is_primary": True}]}})


# The scheme a forbidden source's path takes, built so that this file names none.
FORBIDDEN_PATH = "/src/" + "open" + "foam/src/main.C"
# The line a spike's C++ includes OpenVDB's main header by, built so too, and a file of it.
VDB = "open" + "vdb"
INCLUDE = f"#include <{VDB}/{VDB}.h>\n"
SPIKE = "spikes/selftest/oracle.cpp"
LIB = "crates/brodo/src/lib.rs"

# (name, command, its standard input as it is, its standard input with the defect, the
# defect made to the copy, the exit code expected with it); as it is, every case exits 0.
Case = tuple[str, list[str], Optional[str], Optional[str], Callable[[], None], int]
MESSAGE = "target/selftest-message"  # git-ignored, so the tree stays clean
CASES: list[Case] = [
    ("documents.py: a link that resolves to nothing",
     [PY, "scripts/audit/documents.py"], None, None,
     append("README.md", "\n[selftest](selftest-missing.md)\n"), 1),
    ("documents.py: a table's row broken over two lines",
     [PY, "scripts/audit/documents.py"], None, None,
     replace("TESTING.md", "| **T5** | A performance", "| **T5** | A\nperformance"), 1),
    ("documents.py: a spike's figure not in its output",
     [PY, "scripts/audit/documents.py"], None, None,
     lambda: (append("spikes/selftest/REPORT.md", "# Spike\n\nIt took 12.5 ms.\n")(),
              append("spikes/selftest/output.txt", "took 12.6 ms\n")()), 1),
    ("documents.py: a finished spike keeping its code",
     [PY, "scripts/audit/documents.py"], None, None,
     # Built in two, so that this file does not name the path, which would keep it.
     append("spikes/archive/" + "Cargo.toml", "[package]\nname = \"archive-spike\"\n"), 1),
    ("documents.py: a dependency on another MAJOR told to users",
     [PY, "scripts/audit/documents.py"], None, None,
     append("README.md", '\nbrodo = "0"\n'), 1),
    ("source.py: an assert in production code",
     [PY, "scripts/audit/source.py"], None, None,
     append(LIB, "\npub fn selftest() { assert!(1 + 1 == 2); }\n"), 1),
    ("source.py --errors: a String as an error",
     [PY, "scripts/audit/source.py", "--errors"], None, None,
     append(LIB, "\npub fn selftest() -> Result<(), String> { Ok(()) }\n"), 1),
    ("source.py --ignores: an ignore with no reason",
     [PY, "scripts/audit/source.py", "--ignores"], None, None,
     append("crates/brodo/tests/selftest.rs", "#[test]\n#[ignore]\nfn selftest() {}\n"), 1),
    ("mutants.py: an exclusion with no reason",
     [PY, "scripts/audit/mutants.py"], None, None,
     replace(".cargo/mutants.toml", "exclude_re = [\n", "exclude_re = [\n    'selftest',\n"), 1),
    ("paths.py: a relative path out of the project",
     [PY, "scripts/audit/paths.py"], None, None,
     append("README.md", "\n[selftest](../../selftest.md)\n"), 1),
    ("lint_filter.py: a finding of a named lint",
     [PY, "scripts/audit/lint_filter.py", "clippy::panic"], json.dumps({"reason": "build-finished", "success": True}),
     clippy_finding("clippy::panic"), lambda: None, 1),
    ("commit_msg_check.py: a rule changed with no ADR",
     [PY, "scripts/hooks/commit_msg_check.py", MESSAGE], None, None,
     stage("CODING.md", "\nselftest\n"), 1),
    ("commit_msg_check.py: a benchmark's two runs apart",
     [PY, "scripts/hooks/commit_msg_check.py", MESSAGE], None, None,
     reported("apart"), 1),
    ("git_guard.py: a forced push",
     [PY, "scripts/hooks/git_guard.py"], hook_call("git status"),
     hook_call("git push --force origin main"), lambda: None, 2),
    ("provenance_guard.py: a forbidden source's path",
     [PY, "scripts/hooks/provenance_guard.py"], hook_call("ls crates"),
     hook_call("cat " + FORBIDDEN_PATH), lambda: None, 2),
    ("provenance_guard.py: the main header's include outside a spike",
     [PY, "scripts/hooks/provenance_guard.py"], written(SPIKE, INCLUDE),
     written("spikes/../crates/brodo/oracle.cpp", INCLUDE), lambda: None, 2),
    ("provenance_guard.py: the main header's include in no C++",
     [PY, "scripts/hooks/provenance_guard.py"], written(SPIKE, INCLUDE),
     written("spikes/selftest/REPORT.md", INCLUDE), lambda: None, 2),
    ("provenance_guard.py: text after the main header's include",
     [PY, "scripts/hooks/provenance_guard.py"], written(SPIKE, INCLUDE + "int x;\n"),
     written(SPIKE, INCLUDE.strip() + f" // /src/{VDB}/a.cc\n"), lambda: None, 2),
    ("provenance_guard.py: the main header's include in a shell's command",
     [PY, "scripts/hooks/provenance_guard.py"], written(SPIKE, INCLUDE),
     hook_call(f"cat > {SPIKE} <<X\n{INCLUDE}X"), lambda: None, 2),
    ("pre-push: a push with a change not committed",
     ["sh", "scripts/hooks/pre-push", "origin"], "@PUSH@", None,
     append("selftest-untracked.txt", "selftest\n"), 1),
    ("pre-push: a push of a commit the gate did not pass",
     ["sh", "scripts/hooks/pre-push", "origin"], "@PUSH@", "@PARENT@", lambda: None, 1),
    *[(f"unchanged.py: {what}", [PY, "scripts/audit/unchanged.py"], None, None, defect, 1)
      for what, defect in [
          ("a source changed since the tests passed", committed(append(LIB, "// selftest\n"))),
          ("a crate's README changed", committed(append("crates/brodo/README.md", "\nselftest\n"))),
          ("the formats' document changed", committed(append("docs/formats.md", "\nselftest\n"))),
          ("a dependency changed", committed(replace("Cargo.lock", 'checksum = "', 'checksum = "0'))),
          ("a setting changed", committed(replace("Cargo.toml", 'edition = "2024"', 'edition = "2021"'))),
          ("a change not committed", append("ROADMAP.md", "\nselftest\n")),
          ("no pass with the tests", only_without_tests),
      ]],
    *[(f"unchanged.py {check}: {what}", [PY, "scripts/audit/unchanged.py", check], None, None, defect, 1)
      for check, what, defect in [
          ("T3", "a script changed", committed(append("scripts/audit/paths.py", "# selftest\n"))),
          ("T3", "the version changed", committed(replace("Cargo.toml", '\nversion = "', '\nversion = "9'))),
          ("T3", "a crate's README changed", committed(append("crates/brodo/README.md", "\nselftest\n"))),
          ("T3", "the formats' document changed", committed(append("docs/formats.md", "\nselftest\n"))),
          ("T3", "a change not committed", append("ROADMAP.md", "\nselftest\n")),
          ("T3", "no pass with it", lambda: shutil.rmtree(RAN)),
          ("T11", "a source changed", committed(append(LIB, "// selftest\n"))),
          ("T11", "the design changed", committed(append("ARCHITECTURE.md", "\nselftest\n"))),
          ("V9", "a source changed", committed(append(LIB, "// selftest\n"))),
          ("V9", "the changelog changed", committed(append("CHANGELOG.md", "\nselftest\n"))),
          ("V9", "a release tagged since", ran_against("v0.0.1\n")),
      ]],
    ("rss_guard.py: a process past its memory",
     [PY, "scripts/audit/rss_guard.py", PY, "-c", "import sys; exec(sys.stdin.read())"],
     "import time; time.sleep(0.5)", "x = bytearray(256 << 20); import time; time.sleep(2)",
     lambda: None, 137),
]


def run(command: list[str], stdin: Optional[str], env: dict[str, str]) -> int:
    if stdin in ("@PUSH@", "@PARENT@"):
        # What git gives `pre-push`: the copy's commit, or a commit with no recorded pass.
        sha = git("rev-parse", "HEAD").strip()
        if stdin == "@PARENT@":
            sha = git("-c", "user.name=selftest", "-c", "user.email=selftest@invalid",
                      "commit-tree", "-m", "selftest", "HEAD^{tree}").strip()
        stdin = f"refs/heads/main {sha} refs/heads/main {'0' * 40}\n"
    return subprocess.run(command, cwd=COPY, input=stdin, capture_output=True, text=True,
                          env=env, check=False).returncode


def main() -> int:
    make_copy()
    env = dict(os.environ, RSS_GUARD_MIB="64")
    # The case is the owner's machine's, where the tests may be left out.
    env.pop("GITHUB_ACTIONS", None)
    failures = []
    for name, command, clean_input, broken_input, defect, code in CASES:
        reset()
        (COPY / MESSAGE).write_text("Change a rule\n")
        clean = run(command, clean_input, env)
        defect()
        broken = run(command, clean_input if broken_input is None else broken_input, env)
        if clean != 0 or broken != code:
            failures.append(f"  FAIL: {name}: exit {clean} as it is (0 expected), "
                            f"{broken} with the defect ({code} expected)")
    reset()
    if failures:
        print("\n".join(failures))
        return 1
    print(f"  PASS ({len(CASES)} checks, each passing as it is and failing on its defect)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
