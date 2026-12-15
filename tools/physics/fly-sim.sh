#!/usr/bin/env bash
# Headless flights over terrain a live run saved (examples/fly_sim.rs), Optimal and Human over seeds 0-7, one
# summary line each. Record the terrain with BEDROCK_CHUNK_CACHE=<dir> on tools/physics/fly-live.sh.
# Build first: tools/remote-run.sh cargo build --release -p acacia-bot --example fly_sim
# usage: tools/physics/fly-sim.sh <cache>/<server>/<dimension> [start x y z] [target x y z]   (SEEDS, PROFILES override)
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
sim=$HOME/work/$(basename "$root")/target/release/examples/fly_sim
dir=$1; shift
coords=("$@"); [ ${#coords[@]} -eq 0 ] && coords=(10 84 12 1010 64 12)
for prof in ${PROFILES:-optimal human}; do
  for seed in ${SEEDS:-0 1 2 3 4 5 6 7}; do
    timeout 120 "$sim" "$dir" "${coords[@]}" "$prof" "$seed" 2>&1 | grep --line-buffered -E "seed|rror" | awk '{ print substr($0, 1, 260); fflush() }'
  done
done
