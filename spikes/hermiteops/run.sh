#!/bin/bash
# Prints everything REPORT.md quotes. Run from the repository's root, at rest:
# spikes/hermiteops/run.sh <out dir>. The accuracy modes, whose answers do not depend on
# load, run at the same time; the times and the peaks after them,
# each alone.
set -euo pipefail
S=spikes/hermiteops; O=$1; mkdir -p "$O"
cargo build --release -q --manifest-path $S/Cargo.toml
B=$S/target/release/hermiteops-spike
"$B" cases > "$O/cases.tsv" & c=$!
"$B" random 100 > "$O/random.tsv" & r=$!
"$B" robust > "$O/robust.tsv" & b=$!
"$B" small > "$O/small.tsv" & s=$!
wait $c; wait $r; wait $b; wait $s
for d in none normal pick group; do
  { DEFECT=$d "$B" random 40 > "$O/defect-$d.tsv" 2>&1 || true; } &
done
wait
sleep 5
"$B" time > "$O/time.tsv" 2> "$O/triangles.txt"
"$B" peak > "$O/peak.tsv" 2> /dev/null
python3 $S/summary.py "$O"
