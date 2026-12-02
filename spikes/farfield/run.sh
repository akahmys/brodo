#!/bin/bash
set -euo pipefail
# Makes colino-original, colino's source at 6605e68, the commit before B-028's answer, and
# colino-contracted, the same with contracted.patch applied; then checks, compares bytes and
# times. Run from the repository's root: spikes/farfield/run.sh ROUNDS
ROOT=$(pwd); S=spikes/farfield; O=out/spike/farfield; B=$S/target/release/farfield-spike
mkdir -p "$O"
for v in original contracted; do
  C=$S/target/$v
  rm -rf "$C" && mkdir -p "$C/src"
  git archive 6605e68 crates/colino/src crates/colino/README.md | tar -x -C "$C" --strip-components 2
  [ "$v" = contracted ] && patch -s -d "$C/src" -p1 < $S/contracted.patch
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

[lints.rust]
unexpected_cfgs = "allow"
TOML
done
cargo build --release -q --manifest-path $S/Cargo.toml
export RAYON_NUM_THREADS=$(sysctl -n hw.perflevel0.logicalcpu)
"$B" check > "$O/check.tsv"
"$B" bytes > "$O/bytes.tsv"
"$B" tie > "$O/tie.tsv"
"$B" range > "$O/range.tsv"
RAYON_NUM_THREADS=10 "$B" same > "$O/same.tsv"
echo "load $(sysctl -n vm.loadavg)"
"$B" time "$1" > "$O/time.tsv"
echo "load $(sysctl -n vm.loadavg)"
