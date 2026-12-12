#!/usr/bin/env python3
"""Mutation testing at a milestone's close (TESTING.md T11, ADR-0023).

With no argument, the gate's check of `.cargo/mutants.toml`, which holds the exceptions
and nothing else: every pattern in
`exclude_re` is a single-quoted string on a line of its own, under a comment saying why
the mutants it matches are equivalent under the contract, ending in its kind (TESTING.md
T11, ADR-0043): `[same]`, `[open: WHERE]` or `[unreached: WHERE]`, or `As above.` for the
comment before. WHERE is a promise's home: `ARCHITECTURE.md §N` or `docs/formats.md §N`,
a section that exists, or a public item by its path in backticks, `crate::module::Item`
or `crate::module::Type::member`, in a public module, the member in the type's definition
or an `impl` of it, in the module's file or a file of its directory; and its text says so
in words, "not promised" for `open`, "refused" for `unreached`. The pattern excludes at
least one mutant,
by cargo-mutants' own regex engine. A pattern that matches nothing is stale, like an
unfulfilled `#[expect]`.

With `--run [ARGS…]`, the milestone-close run: `cargo mutants --workspace` behind
`rss_guard.py`, with its copies of the tree under `target/`. It fails when a mutant is
missed, or when a mutant timed out before any test failed, since only a failed test shows
that the timeout was the mutant's doing; when the unmutated baseline failed; when the
guard logged nothing; and, but with `--iterate`, unless the report holds every mutant
`cargo mutants --list` gives with ARGS. ARGS go to cargo-mutants (`-f <file>`,
`--iterate`, `--shard k/n`), followed by those of the variable `MUTANTS_ARGS`, split as a
shell splits words but with no expansion, so that a workflow passes them quoted. With
`--report DIR [DIR…] [-- [ARGS]]`, the same verdict on reports already written, one or a
shard each, taken together, each DIR a `mutants.out` beside the guard's `rss_guard.log`;
given `--`, the whole run's ARGS after it, it also fails unless they report every mutant
`cargo mutants --list` gives with ARGS but `--shard`, so that a shard cut off or lost
shows (ADR-0023). A list of no mutant fails. A shard given no mutant, with an empty
`mutants.json` and no `outcomes.json`, reports none and needs no log.

With `--run --patient`, the mutants the last report shows timing out before any test
failed run again, alone, under `PATIENT_TIMEOUT` seconds each, into `out/mutants/patient`:
one caught is killed; one whose tests all pass is only slower, and is listed in
`.cargo/mutants.toml` as equivalent with that reason; one still timing out fails. The
verdict is the last report's missed mutants and the patient run's (ADR-0023). With
`--patient --from DIR [DIR…] [-- ARGS]`, the reports are those, a sharded run's, held to
every mutant as `--report` holds them; a `--shard k/n` among ARGS runs one of n parts of
the timeouts, so that they run again in parallel (ADR-0034). The patient run, or each part
of it, fails unless it reports every timeout it was given, or cargo-mutants deals the part.

Every run builds the tests at opt-level 1, `OPTIMIZED`, and every report must hold an
unmutated baseline that passed, its tests built so. Any other argument is refused.
"""

import json
import os
import re
import shlex
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Optional

from documents import section

ROOT = Path(__file__).resolve().parent.parent.parent
CONFIG = ROOT / ".cargo" / "mutants.toml"
OUT = ROOT / "out" / "mutants"
GUARD = ROOT / "scripts" / "audit" / "rss_guard.py"
# The file holds the exceptions only, so that a setting of the run, which is a rule, is
# changed here with an ADR (AGENTS.md, "Changing the rules"): one `exclude_re = [` line,
# its patterns and comments, a `]`, and outside them blank lines and comments alone, so
# that no key, bare or quoted, and no table, is read by cargo-mutants.
OPENING = "exclude_re = ["
# An exclusion's kind, at the end of its comment (TESTING.md T11, ADR-0043): the same
# result for every input, or a difference only where a promise leaves it open or only on
# input a documented limit refuses, naming where that is written.
KIND = re.compile(r"\[(same|(open|unreached): ([\w./-]+\.md §\d[\d.]*|`[^`]+`))\]$")
# A promise's homes (AGENTS.md, "Which document answers what"), and the words its text
# uses for each kind (ADR-0043).
HOMES = ("ARCHITECTURE.md", "docs/formats.md")
SAYS = {"open": "not promised", "unreached": "refused"}
DEFINES = r"^\s*pub(?:\(crate\))? (?:struct|enum|trait|type|fn|const|static) {}\b"
# An `impl` of a type, of a trait for it or not, its generics aside.
IMPL = r"^impl(?:<[^>]*>)?\s+(?:[\w:<>, ]+\s+for\s+)?{}\b"
MEMBER = r"^\s*(?:pub (?:fn|const) {0}\b|pub {0}\s*:|{0}\s*[({{,]|{0}\s*$)"
# Thirty times the unmutated suite's largest peak, 32 MiB (2026-10-18, ADR-0023).
GUARD_MIB = 1024
# Two jobs: four, with no guard, took the machine down (ADR-0023).
JOBS = 2
# Twice the unmutated suite's time: each mutant still running then had already failed a
# test (ADR-0023).
TIMEOUT_MULTIPLIER = "2.0"
# The patient run's timeout, in seconds: long enough for a search made exhaustive, such as
# a bounding-volume test that never prunes, to finish the suite (ADR-0023).
PATIENT_TIMEOUT = "1800"
PATIENT_OUT = ROOT / "out" / "mutants" / "patient"
# Every feature, as the gate's `cargo test` builds: code behind an opt-in feature is
# mutated whatever the features, and its tests run only with them (ADR-0023).
FEATURES = "--all-features"
# The tests built at opt-level 1, debug assertions and overflow checks kept: every mutant's
# outcome the same as unoptimized, in a quarter of the time (2026-11-10, ADR-0023).
OPTIMIZED = "--config=profile.test.opt-level=1"


def patterns() -> tuple[list[str], list[str]]:
    """The `exclude_re` patterns, and what is wrong with how they are written."""
    lines = CONFIG.read_text().splitlines()
    starts = [i for i, l in enumerate(lines) if l.strip() == OPENING]
    if len(starts) != 1:
        return [], [f"  .cargo/mutants.toml: no single '{OPENING}' line"]
    ends = [i for i, l in enumerate(lines) if i > starts[0] and l.strip() == "]"]
    inside = range(starts[0], ends[0] + 1) if ends else range(starts[0], len(lines))
    settings = [n for n, l in enumerate(lines, start=1)
                if n - 1 not in inside and l.strip() and not l.strip().startswith("#")]
    if settings:
        return [], [f"  .cargo/mutants.toml:{n}: a setting; only 'exclude_re' belongs here, "
                    "the run's settings are in mutants.py" for n in settings]
    found, errors = [], []
    comment: list[str] = []
    kind = ""
    for n, raw in enumerate(lines[starts[0] + 1:], start=starts[0] + 2):
        line = raw.strip()
        if line == "]":
            return found, errors
        if line.startswith("#"):
            comment.append(line)
            continue
        if not (line.startswith("'") and line.endswith("',") and line.count("'") == 2):
            errors.append(f"  .cargo/mutants.toml:{n}: not a single-quoted pattern on its own line")
        elif not comment:
            errors.append(f"  .cargo/mutants.toml:{n}: no comment above saying why it is equivalent")
        else:
            if comment != ["# As above."]:
                ends = KIND.search(comment[-1])
                kind = ends.group(1) if ends else ""
                wrong = unsaid(ends.group(2), ends.group(3)) if ends and ends.group(2) else None
                if wrong:
                    errors.append(f"  .cargo/mutants.toml:{n}: {wrong} (T11)")
            if kind:
                found.append(line[1:-2])
            else:
                errors.append(f"  .cargo/mutants.toml:{n}: its comment does not end in its kind, "
                              "[same], [open: WHERE] or [unreached: WHERE] (T11)")
        comment = []
    return found, errors + ["  .cargo/mutants.toml: 'exclude_re' is not closed"]


def owned(lines: list[str], defined: Optional[int], name: str) -> list[int]:
    """The lines of a type's own blocks, its definition at `defined`, if in this file, and
    each `impl` of it, wherever in the file, each up to the unindented `}` closing it."""
    impls = [i for i, l in enumerate(lines) if re.match(IMPL.format(re.escape(name)), l)]
    starts = ([] if defined is None else [defined]) + impls
    out: list[int] = []
    for start in starts:
        end = start if lines[start].rstrip().endswith(";") else next(
            (j for j in range(start, len(lines)) if lines[j] == "}"), len(lines) - 1)
        out += range(start, end + 1)
    return out


def documented(path: str) -> Optional[str]:
    """The documentation of a public item, `crate::module::Item[::member]`; nothing when the
    module is not public or the item is not found."""
    parts = path.split("::")
    if len(parts) not in (3, 4):
        return None
    src = ROOT / "crates" / parts[0] / "src"
    if not (src / "lib.rs").exists() or f"pub mod {parts[1]};" not in (src / "lib.rs").read_text():
        return None
    lines = (src / f"{parts[1]}.rs").read_text().splitlines()
    at = next((i for i, l in enumerate(lines) if re.match(DEFINES.format(parts[2]), l)), None)
    if at is None:
        # Defined in a private child, the module's directory, and re-exported by name.
        exported = re.compile(rf"^pub use (\w+)::.*\b{re.escape(parts[2])}\b")
        child = next((m.group(1) for l in lines if (m := exported.match(l))), None)
        if child is None or not (src / parts[1] / f"{child}.rs").exists():
            return None
        lines = (src / parts[1] / f"{child}.rs").read_text().splitlines()
        at = next((i for i, l in enumerate(lines) if re.match(DEFINES.format(parts[2]), l)), None)
    if at is None or "pub(crate)" in lines[at]:
        return None
    if len(parts) == 4:
        member = MEMBER.format(re.escape(parts[3]))
        found = next((i for i in owned(lines, at, parts[2]) if re.match(member, lines[i])), None)
        # Or in an `impl` of it in a child file, the module's directory.
        for child in sorted((src / parts[1]).glob("*.rs")) if found is None else []:
            other = child.read_text().splitlines()
            found = next((i for i in owned(other, None, parts[2]) if re.match(member, other[i])), None)
            if found is not None:
                lines = other
                break
        if found is None:
            return None
        at = found
    doc = []
    for line in reversed(lines[:at]):
        stripped = line.strip()
        if stripped.startswith("///"):
            doc.append(stripped[3:])
        elif not stripped.startswith("#["):
            break
    return " ".join(reversed(doc))


def unsaid(kind: str, where: str) -> Optional[str]:
    """What is wrong with an exclusion's WHERE: not a promise's home, or not saying so."""
    if where.startswith("`"):
        text, home = documented(where.strip("`")), f"public item {where}"
    else:
        name, number = where.split(" §")
        text = section(name, number) if name in HOMES else None
        home = where
    if text is None:
        return f"{where} is not a promise's home: {', '.join(HOMES)} or a public item"
    words = SAYS[kind]
    if words not in " ".join(text.split()):
        return f"{home} does not say \"{words}\""
    return None


def count(*args: str) -> int:
    out = subprocess.run(
        ["cargo", "mutants", "--workspace", "--list", "--no-config", *args],
        cwd=ROOT, capture_output=True, text=True, check=True,
    ).stdout
    return len(out.splitlines())


def check() -> int:
    found, errors = patterns()
    every = count()
    for p in found:
        if count("--exclude-re", p) == every:
            errors.append(f"  .cargo/mutants.toml: matches no mutant: '{p}'")
    if errors:
        print("\n".join(errors))
        return 1
    print(f"  PASS ({len(found)} patterns, each with its reason, its kind and a mutant; {every} mutants)")
    return 0


def host() -> str:
    out = subprocess.run(["rustc", "-vV"], capture_output=True, text=True, check=True).stdout
    return next(l.split()[1] for l in out.splitlines() if l.startswith("host:"))


def mutants(args: list[str], out: Path) -> None:
    """Runs cargo-mutants over the workspace behind the guard, writing to `out`."""
    tmp = ROOT / "target" / "mutants-tmp"
    shutil.rmtree(tmp, ignore_errors=True)
    tmp.mkdir(parents=True)
    out.mkdir(parents=True, exist_ok=True)
    log = out / "rss_guard.log"
    log.unlink(missing_ok=True)
    env = dict(os.environ)
    env[f"CARGO_TARGET_{host().upper().replace('-', '_')}_RUNNER"] = str(GUARD)
    env["RSS_GUARD_MIB"] = str(GUARD_MIB)
    env["RSS_GUARD_LOG"] = str(log)
    env["TMPDIR"] = str(tmp)
    subprocess.run(["cargo", "mutants", "--workspace", FEATURES, f"--cargo-arg={OPTIMIZED}",
                    "-j", str(JOBS), "-o", str(out), *args], cwd=ROOT, env=env, check=False)


def guarded(out: Path) -> list[str]:
    log = out / "rss_guard.log"
    if not (log.exists() and log.read_text().strip()):
        return ["  rss_guard.py logged nothing: the test binaries ran unguarded"]
    return []


def run(args: list[str]) -> int:
    if args[:1] == ["--patient"]:
        return patient(args[1:])
    mutants(["--timeout-multiplier", TIMEOUT_MULTIPLIER, *args], OUT)
    out = OUT / "mutants.out"
    # `--iterate` leaves out the mutants an earlier run caught.
    whole = [] if "--iterate" in args else unreported([out], args, shards=True)
    return report(verdict(out) + guarded(OUT) + whole)


def escaped(name: str) -> str:
    """A mutant's name as a regex matching it alone; a space needs no escape."""
    return re.sub(r"([\\.+*?()|\[\]{}^$#&\-~])", r"\\\1", name)


def patient(args: list[str]) -> int:
    """The last report's unexplained timeouts, run again under `PATIENT_TIMEOUT`."""
    reports, whole = [OUT / "mutants.out"], None
    if args[:1] == ["--from"]:
        rest = args[1:]
        split = rest.index("--") if "--" in rest else len(rest)
        reports, args = [Path(d).resolve() for d in rest[:split]], rest[split + 1:]
        whole = args
    failures_before = verdicts(reports, whole) + logged(reports)
    missed = [f for f in failures_before if not f.startswith("  timed out before any test")]
    prefix = "  timed out before any test failed: "
    slow = [f.removeprefix(prefix) for f in failures_before if f.startswith(prefix)]
    if not slow:
        return report(missed)
    pattern = "^(" + "|".join(escaped(n) for n in slow) + ")$"
    # A part runs the timeouts cargo-mutants deals it; the parts together run them all.
    mine = slow
    if "--shard" in args:
        listed = set(listing(["--re", pattern, *args]))
        mine = [n for n in slow if n in listed]
    mutants(["--timeout", PATIENT_TIMEOUT, "--re", pattern, *args], PATIENT_OUT)
    failures = []
    written = PATIENT_OUT / "mutants.out" / "outcomes.json"
    if not written.exists() and not mine:
        # A part of the timeouts with none of them to run writes no report.
        print("  this part holds none of the timeouts")
        return report(missed)
    rerun = json.loads(written.read_text()) if written.exists() else {"outcomes": []}
    failures += baseline(rerun["outcomes"])
    if written.exists():
        failures += optimized(written.parent, rerun["outcomes"])
    names = {o["scenario"]["Mutant"]["name"] for o in rerun["outcomes"] if o["scenario"] != "Baseline"}
    lost = [n for n in mine if n not in names]
    if lost:
        failures.append(f"  not run again, {len(lost)} timeouts, such as: {lost[0]}")
    for o in rerun["outcomes"]:
        if o["scenario"] == "Baseline":
            continue
        name = o["scenario"]["Mutant"]["name"]
        # `--re` lets a deleted struct field through, whatever its name: only the named count.
        if name not in slow:
            continue
        if o["summary"] == "MissedMutant":
            failures.append(f"  only slower, its tests passing: {name}")
        elif o["summary"] == "Timeout":
            failures.append(f"  still timing out after {PATIENT_TIMEOUT} s: {name}")
    print(f"  {len(mine)} of {len(slow)} timeouts given to this run, under {PATIENT_TIMEOUT} s each")
    return report(missed + failures + guarded(PATIENT_OUT))


def verdicts(outs: list[Path], args: Optional[list[str]]) -> list[str]:
    """What several reports, the shards of one run, show was not caught, each once, and,
    given the run's ARGS, the mutants none of them reports."""
    seen: list[str] = []
    for out in outs:
        seen += [f for f in verdict(out) if f not in seen]
    return seen + (unreported(outs, args) if args is not None else [])


def logged(outs: list[Path]) -> list[str]:
    """What the guard's logs beside several reports show: a report of mutants run with no
    log beside it ran unguarded."""
    return [f for out in outs if outcomes(out) for f in guarded(out.parent)]


def baseline(reported: list[dict]) -> list[str]:
    """A failed or missing unmutated baseline, without which no mutant shows anything."""
    base = [o for o in reported if o["scenario"] == "Baseline"]
    if not base:
        return ["  no unmutated baseline: no mutant was tested against a passing tree"]
    if any(o["summary"] != "Success" for o in base):
        return ["  the unmutated baseline failed: no mutant was tested"]
    return []


def optimized(out: Path, reported: list[dict]) -> list[str]:
    """A baseline whose tests were not built with `OPTIMIZED`, which every mutant's were
    not either: its times and timeouts are not the run's."""
    for o in reported:
        if o["scenario"] != "Baseline":
            continue
        text = (out / o["log_path"]).read_text(errors="replace")
        commands = [l for l in text.splitlines()
                    if l.startswith("*** ") and re.search(r"\bcargo (test|nextest run)\b", l)]
        if not commands or any(OPTIMIZED not in c.split() for c in commands):
            return [f"  the baseline's tests were not built with {OPTIMIZED}: {out}"]
    return []


def unshard(args: list[str]) -> list[str]:
    """ARGS without `--shard k/n`: what the whole run, every shard of it, lists."""
    out, skip = [], False
    for a in args:
        if skip:
            skip = False
        elif a == "--shard":
            skip = True
        elif not a.startswith("--shard="):
            out.append(a)
    return out


def listing(args: list[str]) -> list[str]:
    """The mutants `cargo mutants --list` gives over the workspace with ARGS."""
    return subprocess.run(
        ["cargo", "mutants", "--list", "--workspace", FEATURES, *args],
        cwd=ROOT, capture_output=True, text=True, check=True,
    ).stdout.splitlines()


def unreported(outs: list[Path], args: list[str], shards: bool = False) -> list[str]:
    """The mutants `cargo mutants --list` gives with ARGS, `--shard` aside unless `shards`,
    that no report holds: a shard cut off, lost or never run. A list of none fails, since a
    run of nothing shows nothing."""
    listed = listing(args if shards else unshard(args))
    if not listed:
        return ["  cargo mutants --list gives no mutant with these arguments"]
    reported = set()
    for out in outs:
        reported.update(o["scenario"]["Mutant"]["name"] for o in outcomes(out))
    missing = [n for n in listed if n not in reported]
    print(f"  {len(listed) - len(missing)} of {len(listed)} mutants listed are reported")
    if not missing:
        return []
    return [f"  in no report, {len(missing)} mutants, such as: {missing[0]}"]


def outcomes(out: Path) -> list[dict]:
    """A report's mutants' outcomes, the baseline left out. A shard given no mutant writes
    no `outcomes.json`, only an empty `mutants.json`, and reports none (ADR-0023)."""
    written = out / "outcomes.json"
    if not written.exists() and json.loads((out / "mutants.json").read_text()) == []:
        return []
    return [o for o in json.loads(written.read_text())["outcomes"] if o["scenario"] != "Baseline"]


def verdict(out: Path) -> list[str]:
    """What a cargo-mutants report shows was not caught."""
    failures = []
    written = out / "outcomes.json"
    if written.exists():
        every = json.loads(written.read_text())["outcomes"]
        failures += baseline(every) + optimized(out, every)
    reported = outcomes(out)
    for o in reported:
        name = o["scenario"]["Mutant"]["name"]
        if o["summary"] == "MissedMutant":
            failures.append(f"  missed: {name}")
        elif o["summary"] == "Timeout":
            text = (out / o["log_path"]).read_text(errors="replace")
            if not any(l.startswith("test ") and l.endswith(" ... FAILED") for l in text.splitlines()):
                failures.append(f"  timed out before any test failed: {name}")
    print(f"  {len(reported)} mutants reported")
    return failures


def report(failures: list[str]) -> int:
    if failures:
        print("\n".join(failures))
        print("  kill each with a test (T3), or list it in .cargo/mutants.toml with its reason")
        return 1
    print("  PASS (none missed)")
    return 0


def main() -> int:
    if shutil.which("cargo-mutants") is None:
        print("  cargo-mutants is not installed: cargo install --locked cargo-mutants@<the version .github/workflows/audit.yml installs>")
        return 1
    if not sys.argv[1:]:
        return check()
    argv = sys.argv[1:] + shlex.split(os.environ.get("MUTANTS_ARGS", ""))
    if argv[:1] == ["--run"]:
        return run(argv[1:])
    if argv[:1] == ["--report"] and len(argv) >= 2:
        rest = argv[1:]
        split = rest.index("--") if "--" in rest else len(rest)
        outs = [Path(d).resolve() for d in rest[:split]]
        whole = rest[split + 1:] if "--" in rest else None
        return report(verdicts(outs, whole) + logged(outs))
    print("  usage: mutants.py [--run [--patient [--from DIR… [-- ARGS]]] [ARGS] | --report DIR… [-- ARGS]]")
    return 2


if __name__ == "__main__":
    sys.exit(main())
