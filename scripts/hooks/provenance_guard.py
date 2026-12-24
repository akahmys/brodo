#!/usr/bin/env python3
"""PreToolUse hook on every tool (`.claude/settings.json` for Claude Code, `.agents/hooks.json`
for Antigravity with `--antigravity`). Exit 2 blocks the call in Claude Code;
`{"decision": "deny", "reason": ...}` on stdout blocks it in Antigravity.

It stops an agent from reading what AGENTS.md S1 forbids: the sources of OpenVDB and
OpenFOAM, and of the projects in the owner's local list, one name a line, `#` starting a
comment, at `$BRODO_FORBIDDEN_SOURCES` or `~/.config/brodo/forbidden-sources`. The list
stays outside the repository, which names no other project of its owner's (ADR-0007). It
matches names, never a directory on this machine: a path or URL with a segment, after a
`/`, or a `:` or `=` joining a path to what is before it (`<tag>:<name>/...`,
`--dir=<name>`), that starts with one of the names (`~/x/<name>/src`, `../<name>-design.md`,
`github.com/<org>/<name>/...`) is blocked. The project sites (`www.openvdb.org`) are
hosts, not such segments, so their public documentation stays readable. OpenVDB passes at a
tag from `v12.0.0` on, its Apache-2.0 releases (ADR-0044): a segment `vMAJOR.MINOR.PATCH`
among the two after its name, or a directory `openvdb-vMAJOR.MINOR.PATCH`, MAJOR 12 or more,
the repository's own directories under that tag with it; a path that climbs with `..` is
judged segment by segment. A path ends at white space, a quote, or a shell's `();,&|<>` or
backtick.

Read: every string in the call's input, of each tool `.claude/settings.json` sends here:
the reading tools, Bash, and every MCP tool, a terminal's command and a browser's URL among
them. A name without a `/`, `:` or `=` before it passes; the rule binds regardless.

A spike's C++ may include OpenVDB's main header, to call the installed library: a line that
is that `#include` in angle brackets and nothing else passes in what Claude Code's Write or
Edit puts in a C++ file under `spikes/`, and nowhere else (ADR-0044). What a compiler then
prints of the header, no name shows: S1 binds, and nothing here checks it.

With `--check`, the audit's: fails unless the local list exists and names a project.
With `--scan`, the audit's too: fails where a name of the local list is in a text file git
would commit, a text blob of the history or a commit message, matched without regard to
case; it prints how many and where, a path, a blob or a commit, and never the name, so that
the repository's output stays free of it (ADR-0034).
"""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LEAK_INPUT = ROOT / "scripts" / "audit" / "leak_input.py"

BUILT_IN = ("openvdb", "openfoam")
# OpenVDB's first release under Apache-2.0 (ADR-0044).
OPENVDB_FROM = 12
TAG = re.compile(r"v(\d+)\.\d+\.\d+")
# The one line a spike's C++ names OpenVDB by, and where it passes: the fields of the tools
# that write a file, and the files' suffixes (ADR-0044).
INCLUDE = re.compile(
    r"^[ \t]*#[ \t]*include[ \t]*<{0}/{0}\.h>[ \t]*$".format(BUILT_IN[0]), re.MULTILINE)
WRITTEN = {"Write": ("content",), "Edit": ("old_string", "new_string")}
CPP = (".cpp", ".cc", ".h", ".hpp")
# What ends a path: white space, a quote, or a shell's punctuation, so that a tagged
# directory followed by `;` or `)` in a command is still that directory (ADR-0044).
ENDS = " \t\n'\"();,&|<>`"
SPLIT = re.compile("[" + re.escape(ENDS) + "]")


def local_list() -> Path:
    named = os.environ.get("BRODO_FORBIDDEN_SOURCES")
    return Path(named) if named else Path.home() / ".config" / "brodo" / "forbidden-sources"


def local_names() -> list[str]:
    try:
        lines = local_list().read_text().splitlines()
    except OSError:
        return []
    names = (line.split("#", 1)[0].strip() for line in lines)
    return [n for n in names if n]


def forbidden() -> re.Pattern[str]:
    names = "|".join(re.escape(n) for n in (*BUILT_IN, *local_names()))
    # A `:` of C++'s `::` joins no path.
    return re.compile(rf"(?:/|(?<!:):|=)({names})[^/{re.escape(ENDS)}]*", re.IGNORECASE)


def relicensed(match: re.Match[str], value: str, pattern: re.Pattern[str]) -> bool:
    """Whether a match names OpenVDB within a path or URL whose first OpenVDB segment is at a
    tag from `OPENVDB_FROM` on, so that the repository's own `openvdb/` directories under
    that tag pass with it."""
    if match.group(1).lower() != "openvdb":
        return False
    start = max(value.rfind(c, 0, match.start()) for c in ENDS) + 1
    if "/.." in SPLIT.split(value[start:], maxsplit=1)[0]:
        # A path that climbs out may leave the tagged directory: each segment on its own.
        return tagged(match, value)
    first = next(m for m in pattern.finditer(value, start) if m.group(1).lower() == "openvdb")
    return tagged(first, value)


def tagged(match: re.Match[str], value: str) -> bool:
    """Whether an OpenVDB segment is at a tag from `OPENVDB_FROM` on: its own segment
    `openvdb-vX.Y.Z`, or `vX.Y.Z` among the two segments after it."""
    segment = match.group(0)[1:].lower()
    if segment.startswith("openvdb-"):
        own = TAG.fullmatch(segment[len("openvdb-"):])
        return bool(own) and int(own.group(1)) >= OPENVDB_FROM
    if segment != "openvdb":
        return False
    rest = SPLIT.split(value[match.end():], maxsplit=1)[0]
    for part in rest.split("/")[1:3]:
        tag = TAG.fullmatch(part)
        if tag:
            return int(tag.group(1)) >= OPENVDB_FROM
    return False


def strings(value: object) -> list[str]:
    """Every string in a tool's input, however deep in its lists and objects."""
    if isinstance(value, str):
        return [value]
    if isinstance(value, dict):
        return [s for v in value.values() for s in strings(v)]
    if isinstance(value, list):
        return [s for v in value for s in strings(v)]
    return []


def without_includes(payload: dict) -> object:
    """A call's input, less the `INCLUDE` lines written to a spike's C++."""
    args = payload.get("tool_input", {})
    fields = WRITTEN.get(payload.get("tool_name", ""), ())
    if not fields or not isinstance(args, dict):
        return args
    path = Path(str(args.get("file_path", ""))).resolve()
    if not path.is_relative_to(ROOT / "spikes") or path.suffix not in CPP:
        return args
    return {k: INCLUDE.sub("", v) if k in fields and isinstance(v, str) else v
            for k, v in args.items()}


def check() -> int:
    names = local_names()
    if names:
        print(f"  PASS ({len(names)} names in the local list)")
        return 0
    print(f"  FAIL: no names in the local list of forbidden sources at {local_list()}; "
          "set $BRODO_FORBIDDEN_SOURCES or write the default (AGENTS.md S1)")
    return 1


def sections(text: str) -> list[tuple[str, str]]:
    """`leak_input.py`'s output cut at its `#### NAME` lines, as (name, text) pairs."""
    parts = re.split(r"\n\n#### ([^\n]*)\n", text)
    return list(zip(parts[1::2], parts[2::2]))


def run(*args: str) -> str:
    """A command's output; a command that fails stops the scan rather than read as none."""
    out = subprocess.run(args, cwd=ROOT, capture_output=True, check=True)
    return out.stdout.decode("utf-8", errors="replace")


def scan() -> int:
    names = local_names()
    if not names:
        return check()
    pattern = re.compile("|".join(re.escape(n) for n in names), re.IGNORECASE)
    tree = sections(run(sys.executable, str(LEAK_INPUT), "--tree"))
    history = sections(run(sys.executable, str(LEAK_INPUT), "--history"))
    log = run("git", "log", "--all", "--format=%x00%H%n%an%n%ae%n%cn%n%ce%n%B")
    messages = [m.split("\n", 1) for m in log.split("\0") if m]
    if not tree or not history or not messages:
        print(f"  FAIL: the scan read nothing: {len(tree)} files, {len(history)} blobs, "
              f"{len(messages)} commits")
        return 1
    found = [f"file {n}" for n, t in tree if pattern.search(t)]
    found += [f"blob {n}" for n, t in history if pattern.search(t)]
    found += [f"commit {m[0]}" for m in messages if len(m) > 1 and pattern.search(m[1])]
    if found:
        for where in found[:20]:
            print(f"  {where}")
        print(f"  FAIL: {len(found)} places name a source of the local list (AGENTS.md S1)")
        return 1
    print(f"  PASS ({len(tree)} files, {len(history)} blobs, {len(messages)} commits; "
          f"{len(names)} names)")
    return 0


def main() -> int:
    if sys.argv[1:] == ["--check"]:
        return check()
    if sys.argv[1:] == ["--scan"]:
        return scan()
    antigravity = sys.argv[1:] == ["--antigravity"]
    payload = json.load(sys.stdin)
    if antigravity:
        tool_args = payload.get("toolCall", {}).get("args", {})
    else:
        tool_args = without_includes(payload)
    pattern = forbidden()
    for text in strings(tool_args):
        match = next((m for m in pattern.finditer(text) if not relicensed(m, text, pattern)), None)
        if match:
            reason = (
                f"Blocked by scripts/hooks/provenance_guard.py: {match.group(0)} is a source "
                "brodo may not read (AGENTS.md S1). Ask the human."
            )
            if antigravity:
                print(json.dumps({"decision": "deny", "reason": reason}))
                return 0
            print(reason, file=sys.stderr)
            return 2
    if antigravity:
        print(json.dumps({"decision": "allow"}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
