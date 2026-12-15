#!/usr/bin/env bash
# R1 done bar on strict BDS pool instances: on one server (peaceful), a goto +DIST x that fills the chunk cache, then
# a fresh process (it respawns at spawn) doing the same goto, planning through the cached chunks out of view; with
# the cache and without, in parallel. Peaceful also keeps food up and night mobs away over long runs.
# One summary line per goto; logs and the cache under $OUT (default ~/work/r1-<ts>).
# Build first: tools/remote-run.sh cargo build --release -p acacia-bot --example goto
# usage: tools/physics/r1-live.sh [dist] [profile]
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
goto=$HOME/work/$(basename "$root")/target/release/examples/goto
dist=${1:-1000} prof=${2:-optimal}
out=${OUT:-$HOME/work/r1-$(date +%m%d-%H%M)}; mkdir -p "$out"
export BEDROCK_CMDS="difficulty peaceful;kill @e[type=!player]"
for mode in cache nocache; do
  env="BEDROCK_PROFILE=$prof"
  [ "$mode" = cache ] && env="$env BEDROCK_CHUNK_CACHE=$out/cache"
  run="env $env $goto 127.0.0.1:\$BDS_PORT R1$mode $dist 0"
  ( timeout 1800 bash "$root/tools/bds-pool.sh" run sh -c "$run >$out/$mode-1.log 2>&1; $run >$out/$mode-2.log 2>&1" ) &
done
wait
for f in "$out"/*.log; do
  echo "$(basename "$f" .log): $(grep -E '^(arrived|failed)' "$f" || tail -1 "$f") | $(grep -cE '^CORRECTION' "$f") corrections | $(grep -E '^ticks ' "$f")"
done
echo "cache: $(du -sh "$out/cache" 2>/dev/null | cut -f1), logs: $out"
