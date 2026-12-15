#!/usr/bin/env bash
# M2 live bar on strict BDS pool instances (fresh world each, peaceful): `examples/fly.rs` to DX, DZ for Optimal seed 0
# and Human seeds 1-3 in parallel, traces and chunk caches recorded. Prints each flight's last lines; logs under $OUT.
# Build first: tools/remote-run.sh cargo build --release -p acacia-bot --example fly
# usage: tools/physics/fly-live.sh [dx] [dz] [rockets]   (FLY_ELYTRAS, FLY_STOCK pass through: see examples/fly.rs)
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
fly=$HOME/work/$(basename "$root")/target/release/examples/fly
dx=${1:-1000} dz=${2:-0} rockets=${3:-64}
out=${OUT:-$HOME/work/fly-$(date +%m%d-%H%M)}; mkdir -p "$out"
i=0
for p in ${PROFILES:-optimal:0 human:1 human:2 human:3}; do
  prof=${p%:*} seed=${p#*:} i=$((i + 1)) log=$out/$prof-$seed.log
  export BEDROCK_RECORD=$out/$prof-$seed.trace
  # Each flight's terrain, for tools/physics/fly-sim.sh on its failures.
  export BEDROCK_CHUNK_CACHE=$out/cache-$prof-$seed
  ( timeout 900 bash "$root/tools/bds-pool.sh" run sh -c "env BEDROCK_PROFILE=$prof BEDROCK_SEED=$seed $fly 127.0.0.1:\$BDS_PORT Fly$i $dx $dz $rockets" >"$log" 2>&1
    echo "$prof-$seed: $(tail -3 "$log" | tr '\n' ' ')" ) &
done
wait
echo "logs: $out"
