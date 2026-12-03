#!/bin/bash
set -euo pipefail
# Makes colino-original, colino's source at a936908, the commit before B-030's answer, and
# colino-sah, the same with sah.patch applied; then compares bytes and times. The meshes are
# Thingi10K's, downloaded as REPORT.md says into out/spike/sah/meshes/. Run from the
# repository's root: spikes/sah/run.sh ROUNDS
ROOT=$(pwd); S=spikes/sah; O=out/spike/sah; B=$S/target/release/sah-spike
mkdir -p "$O"
for v in original sah; do
  C=$S/target/$v
  rm -rf "$C" && mkdir -p "$C/src"
  git archive a936908 crates/colino/src crates/colino/README.md | tar -x -C "$C" --strip-components 2
  [ "$v" = sah ] && patch -s -d "$C/src" -p1 < $S/sah.patch
  cat > "$C/Cargo.toml" <<TOML
[package]
name = "colino-$v"
version = "0.0.0"
edition = "2024"
publish = false

[lib]
name = "colino_$v"

[dependencies]
brodo = { path = "$ROOT/crates/brodo" }
rayon = "1.12.0"
thiserror = "2.0.21"

[features]
stl = []
obj = []
threemf = []
serde = []

[lints.rust]
unexpected_cfgs = "allow"
TOML
done
cargo build --release -q --manifest-path $S/Cargo.toml
[ "${1:-}" = build ] && exit 0
export RAYON_NUM_THREADS=$(sysctl -n hw.perflevel0.logicalcpu)
"$B" stats > "$O/stats.tsv"
"$B" check > "$O/check.tsv"
"$B" bytes > "$O/bytes.tsv"
RAYON_NUM_THREADS=10 "$B" same > "$O/same.tsv"
echo "load $(sysctl -n vm.loadavg)"
"$B" time "$1" > "$O/time.tsv"
echo "load $(sysctl -n vm.loadavg)"
