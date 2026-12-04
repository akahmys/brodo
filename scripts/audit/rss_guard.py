#!/usr/bin/env python3
"""Run a test binary and kill it once its resident memory, or its CPU time, passes a limit.

cargo runs it as the target's runner (CARGO_TARGET_<TRIPLE>_RUNNER), which `mutants.py`
and the gate's test step set, so it sits in front of every test binary cargo-mutants or
`cargo test` starts (TESTING.md T11, §4). It counts and kills the binary together with
every process descended from it. macOS does not enforce `ulimit -v`, `-d` or `-m`, and a
mutant that makes an iterator endless grows without bound until the machine panics
(ADR-0023). The CPU time is that of the binary and its living descendants, summed.

Environment:
  RSS_GUARD_MIB          the memory limit in MiB; required, so that no run goes unguarded
                         by mistake
  RSS_GUARD_CPU_SECONDS  the CPU time limit in seconds; none when unset
  RSS_GUARD_LOG          a file to which one line per run is appended: peak MiB, verdict,
                         binary, CPU seconds
"""

import os
import signal
import subprocess
import sys
import time

POLL_SECONDS = 0.1


def seconds(text: str) -> float:
    """`ps`'s CPU time, `[[DD-]HH:]MM:SS[.ss]` on macOS and Linux alike, in seconds."""
    days, _, clock = text.rpartition("-")
    total = 0.0
    for part in clock.split(":"):
        total = total * 60 + float(part)
    return total + (int(days) * 86400 if days else 0)


def tree(root: int) -> tuple[dict[int, int], float]:
    """Resident KiB of `root` and every process descended from it, by pid, and their CPU
    seconds summed. Followed by parent pid, not by process group: the binary stays in the
    group cargo-mutants made, which it signals on a timeout (`killpg`)."""
    out = subprocess.run(
        ["ps", "-A", "-o", "pid=,ppid=,rss=,time="], capture_output=True, text=True,
        check=False,
    ).stdout
    children: dict[int, list[int]] = {}
    rss: dict[int, int] = {}
    cpu: dict[int, float] = {}
    for line in out.splitlines():
        fields = line.split()
        if len(fields) == 4:
            pid, ppid, kib = map(int, fields[:3])
            children.setdefault(ppid, []).append(pid)
            rss[pid] = kib
            cpu[pid] = seconds(fields[3])
    found: dict[int, int] = {}
    stack = [root]
    while stack:
        pid = stack.pop()
        if pid in rss and pid not in found:
            found[pid] = rss[pid]
            stack.extend(children.get(pid, []))
    return found, sum(cpu[pid] for pid in found)


def kill(pids) -> None:
    for pid in pids:
        try:
            os.kill(pid, signal.SIGKILL)
        except ProcessLookupError:
            pass


def main() -> int:
    limit_kib = int(os.environ["RSS_GUARD_MIB"]) * 1024
    cpu_limit = float(os.environ.get("RSS_GUARD_CPU_SECONDS") or "inf")
    log = os.environ.get("RSS_GUARD_LOG")
    child = subprocess.Popen(sys.argv[1:])
    peak = 0
    used = 0.0
    verdict = "ok"
    seen: dict[int, int] = {}
    while child.poll() is None:
        seen, now = tree(child.pid)
        peak = max(peak, sum(seen.values()))
        used = max(used, now)
        over = (f"{peak // 1024} MiB (limit {limit_kib // 1024} MiB)" if peak > limit_kib
                else f"{used:.0f} CPU seconds (limit {cpu_limit:.0f})" if used > cpu_limit
                else None)
        if over:
            kill(seen)
            child.wait()
            verdict = "killed"
            print(f"rss_guard: killed {sys.argv[1]} and {len(seen) - 1} descendants at {over}",
                  file=sys.stderr)
            break
        time.sleep(POLL_SECONDS)
    # Descendants the binary left behind when it ended.
    kill(pid for pid in seen if pid != child.pid)
    if log:
        with open(log, "a", encoding="utf-8") as f:
            f.write(f"{peak // 1024}\t{verdict}\t{os.path.basename(sys.argv[1])}\t{used:.1f}\n")
    return 137 if verdict == "killed" else child.returncode


if __name__ == "__main__":
    sys.exit(main())
