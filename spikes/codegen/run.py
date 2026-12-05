#!/usr/bin/env python3
"""Spike for B-033 (ROADMAP.md §3): does one codegen unit keep brodo's benchmark items
still where a change elsewhere moves code?

`build` checks out each commit of COMMITS into a git worktree under
`target/spike-codegen/`, outside the working tree, and builds its benchmark twice, with the
bench profile's codegen units at their default and at one
(`CARGO_PROFILE_BENCH_CODEGEN_UNITS`), the rest as `cargo bench -p brodo --bench brodo
--all-features` builds it. `run N` runs each of the ten binaries as one of the harness's
children (`<binary> child <file>`: every item, 20 rounds after a 256 MiB eviction, the
fastest kept), in the order A..J then J..A, N times, each child after the harness's rest
(one-minute load at most 3.0, five-minute at most 4.0), and prints every child's times,
then each item's fastest over its children per build and the change across each pair.
`bisect` finds the commit between 460efe2 and 1ccf1e0 that made `cache_map_x256` slow, and
`at SHA...` times it at each commit given. `buildtime` times the benchmark's build.
"""

import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
WORK = ROOT / "target" / "spike-codegen"
# The pairs P14 saw an item move across, on a path the change did not touch.
PAIRS = [
    ("460efe2", "1ccf1e0", "cache_map_x256"),
    ("1ccf1e0", "17d806b", "label"),
    ("e4f7641", "4f487f1", "archive_read_8bit_x8"),
]
COMMITS = ["460efe2", "1ccf1e0", "17d806b", "e4f7641", "4f487f1"]
UNITS = ["default", "1"]
BUSY_LOAD, SETTLED_LOAD = 3.0, 4.0


def binary(commit: str, units: str) -> Path:
    return WORK / "bins" / f"{commit}-{units}"


def build() -> None:
    (WORK / "bins").mkdir(parents=True, exist_ok=True)
    for commit in COMMITS:
        tree = WORK / f"wt-{commit}"
        if not tree.exists():
            subprocess.run(["git", "worktree", "add", "-q", "--detach", str(tree), commit],
                           cwd=ROOT, check=True)
        for units in UNITS:
            env = dict(os.environ, CARGO_TARGET_DIR=str(WORK / f"target-{units}"))
            if units != "default":
                env["CARGO_PROFILE_BENCH_CODEGEN_UNITS"] = units
            out = subprocess.run(
                ["cargo", "bench", "-p", "brodo", "--bench", "brodo", "--all-features",
                 "--no-run", "--message-format=json"],
                cwd=tree, env=env, check=True, capture_output=True, text=True).stdout
            exe = [m["executable"] for m in map(json.loads, out.splitlines())
                   if m.get("reason") == "compiler-artifact" and m.get("executable")
                   and m["target"]["name"] == "brodo" and "bench" in m["target"]["kind"]]
            assert len(exe) == 1, f"{commit} {units}: {exe}"
            shutil.copy2(exe[0], binary(commit, units))
            print(f"built {commit} {units}", flush=True)


def loads() -> tuple[float, float]:
    words = subprocess.run(["sysctl", "-n", "vm.loadavg"], capture_output=True, text=True,
                           check=True).stdout.replace("{", "").split()
    return float(words[0]), float(words[1])


def rest() -> tuple[float, float]:
    for _ in range(60):
        one, five = loads()
        if one <= BUSY_LOAD and five <= SETTLED_LOAD:
            return one, five
        time.sleep(10)
    raise SystemExit("the machine did not come to rest in ten minutes")


def child(commit: str, units: str, k: int) -> dict[str, int]:
    path = WORK / "runs" / f"{k:03}-{commit}-{units}.tsv"
    path.parent.mkdir(parents=True, exist_ok=True)
    # The benchmark writes its files under the worktree, as under the repository.
    (WORK / f"wt-{commit}" / "out" / "bench" / "brodo").mkdir(parents=True, exist_ok=True)
    one, five = rest()
    start = time.time()
    subprocess.run([str(binary(commit, units)), "child", str(path)], check=True,
                   cwd=WORK / f"wt-{commit}")
    times = {n: int(t) for n, t in (l.split("\t") for l in path.read_text().splitlines())}
    # A child that timed nothing would compare nothing.
    assert all(item in times for a, b, item in PAIRS if commit in (a, b)), path
    print(f"child {k:3} {commit} {units:7} load {one:.2f} {five:.2f} "
          f"{time.time() - start:5.1f} s  "
          + "  ".join(f"{i} {times[i] / 1e6:.3f} ms" for i in sorted({p[2] for p in PAIRS})
                     if i in times),
          flush=True)
    return times


def run(repeats: int) -> None:
    builds = [(c, u) for u in UNITS for c in COMMITS]
    order = (builds + builds[::-1]) * repeats
    fastest: dict[tuple[str, str], dict[str, int]] = {}
    for k, (commit, units) in enumerate(order):
        for name, ns in child(commit, units, k).items():
            best = fastest.setdefault((commit, units), {})
            best[name] = min(best.get(name, ns), ns)
    print("\nfastest over each build's children, ms, and the change across each pair")
    for a, b, item in PAIRS:
        for units in UNITS:
            ta, tb = fastest[(a, units)][item] / 1e6, fastest[(b, units)][item] / 1e6
            print(f"{item:22} units {units:7} {a} {ta:.3f}  {b} {tb:.3f}  "
                  f"change {100 * (tb - ta) / ta:+.1f} %")
    print("\nevery item, fastest per build, ms")
    names = sorted(set.intersection(*(set(v) for v in fastest.values())))
    print("item".ljust(28) + "".join(f"{c}-{u}".rjust(18) for u in UNITS for c in COMMITS))
    for n in names:
        print(n.ljust(28) + "".join(f"{fastest[(c, u)][n] / 1e6:18.3f}"
                                    for u in UNITS for c in COMMITS))


def build_time() -> None:
    """How long brodo's benchmark takes to build at 4f487f1, brodo alone rebuilt, with
    each setting of the units, twice each."""
    tree = WORK / "wt-4f487f1"
    for _ in range(2):
        for units in UNITS:
            env = dict(os.environ, CARGO_TARGET_DIR=str(WORK / f"target-{units}"))
            if units != "default":
                env["CARGO_PROFILE_BENCH_CODEGEN_UNITS"] = units
            subprocess.run(["cargo", "clean", "-q", "-p", "brodo", "--release"], cwd=tree,
                           env=env, check=True)
            start = time.time()
            subprocess.run(["cargo", "bench", "-q", "-p", "brodo", "--bench", "brodo",
                            "--all-features", "--no-run"], cwd=tree, env=env, check=True,
                           capture_output=True)
            print(f"build 4f487f1 units {units:7} {time.time() - start:.1f} s", flush=True)


def measure(sha: str) -> int:
    """`cache_map_x256` at `sha`, built with the default units in a worktree of its own
    kind: the faster of two children, in ns."""
    tree = WORK / "wt-bisect"
    if not tree.exists():
        subprocess.run(["git", "worktree", "add", "-q", "--detach", str(tree), sha],
                       cwd=ROOT, check=True)
    subprocess.run(["git", "checkout", "-q", "--detach", sha], cwd=tree, check=True)
    env = dict(os.environ, CARGO_TARGET_DIR=str(WORK / "target-default"))
    out = subprocess.run(
        ["cargo", "bench", "-p", "brodo", "--bench", "brodo", "--all-features",
         "--no-run", "--message-format=json"],
        cwd=tree, env=env, check=True, capture_output=True, text=True).stdout
    exe = [m["executable"] for m in map(json.loads, out.splitlines())
           if m.get("reason") == "compiler-artifact" and m.get("executable")
           and m["target"]["name"] == "brodo" and "bench" in m["target"]["kind"]]
    (tree / "out" / "bench" / "brodo").mkdir(parents=True, exist_ok=True)
    best = None
    for k in range(2):
        path = WORK / "runs" / f"at-{sha}-{k}.tsv"
        one, five = rest()
        subprocess.run([exe[0], "child", str(path)], check=True, cwd=tree)
        times = dict(l.split("\t") for l in path.read_text().splitlines())
        ns = int(times["cache_map_x256"])
        best = ns if best is None else min(best, ns)
        print(f"at {sha} child {k} load {one:.2f} {five:.2f} "
              f"cache_map_x256 {ns / 1e6:.3f} ms", flush=True)
    return best


def bisect() -> None:
    """The first commit on main between 460efe2 and 1ccf1e0 whose `cache_map_x256` takes
    the slower time, slow above the midpoint of the pair's times. It assumes one step; a
    commit far slower than either end shows that there was more than one."""
    commits = subprocess.run(["git", "rev-list", "--first-parent", "--reverse",
                              "460efe2..1ccf1e0"], cwd=ROOT, check=True, capture_output=True,
                             text=True).stdout.split()
    fast, slow = -1, len(commits) - 1  # 460efe2 fast and 1ccf1e0 slow, as measured
    while slow - fast > 1:
        mid = (fast + slow) // 2
        if measure(commits[mid][:7]) / 1e6 > (4.171 + 7.369) / 2:
            slow = mid
        else:
            fast = mid
    print(f"first slow: {commits[slow][:7]}, after {commits[fast][:7] if fast >= 0 else '460efe2'}")


if __name__ == "__main__":
    if sys.argv[1:] == ["build"]:
        build()
    elif len(sys.argv) > 2 and sys.argv[1] == "at":
        for sha in sys.argv[2:]:
            measure(sha)
    elif sys.argv[1:] == ["buildtime"]:
        build_time()
    elif sys.argv[1:] == ["bisect"]:
        bisect()
    elif len(sys.argv) == 3 and sys.argv[1] == "run":
        run(int(sys.argv[2]))
    else:
        raise SystemExit("usage: run.py build | run.py run N")
