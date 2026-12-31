#!/bin/bash
# Prints everything REPORT.md quotes. Run from the repository's root, at rest:
# spikes/refine/run.sh <out dir>. What does not depend on load runs at the same time; the
# times after it, alone, in two processes on as many threads as there are performance cores.
set -euo pipefail
S=spikes/refine; O=$1; mkdir -p "$O"
cargo build --release -q --manifest-path $S/Cargo.toml
B=$S/target/release/refine-spike
pids=()
for m in faces sums errors region file shape count worth worthshape; do "$B" $m > "$O/$m.tsv" & pids+=($!); done
for p in "${pids[@]}"; do wait "$p"; done
pids=()
for m in sound broken combined moved; do "$B" $m > "$O/$m.tsv" & pids+=($!); done
for p in "${pids[@]}"; do wait "$p"; done
"$B" part > "$O/part.tsv"
"$B" surface > "$O/surface.tsv"  # on every core
"$B" read > "$O/read.tsv"
# At rest: no other process above half a core, three times running.
quiet=0
for _ in $(seq 240); do
  if ps -Ao %cpu= | awk '$1 > 50 { n = 1 } END { exit n }'; then quiet=$((quiet + 1)); else quiet=0; fi
  [ $quiet -ge 3 ] && break
  sleep 5
done
[ $quiet -ge 3 ] || { echo "the machine is not at rest" >&2; exit 1; }
RAYON_NUM_THREADS=$(sysctl -n hw.perflevel0.logicalcpu); export RAYON_NUM_THREADS
"$B" time > "$O/time1.tsv"
"$B" time > "$O/time2.tsv"
"$B" judge "$O/time1.tsv" "$O/time2.tsv" > "$O/time.tsv"
"$B" worthtime > "$O/worthtime1.tsv"
"$B" worthtime > "$O/worthtime2.tsv"
"$B" worthjudge "$O/worthtime1.tsv" "$O/worthtime2.tsv" > "$O/worthtime.tsv"
for k in 1 2; do for w in torus slivers fine; do "$B" parttime $w; done > "$O/parttime$k.tsv"; done
"$B" partjudge "$O/parttime1.tsv" "$O/parttime2.tsv" > "$O/parttime.tsv"
for k in 1 2; do for w in flow torus rod; do "$B" readtime $w; done > "$O/readtime$k.tsv"; done
"$B" readjudge "$O/readtime1.tsv" "$O/readtime2.tsv" > "$O/readtime.tsv"
for m in faces sums errors region file shape count time surface worth worthshape worthtime sound broken combined moved part parttime read readtime; do echo "== $m"; cat "$O/$m.tsv"; done
