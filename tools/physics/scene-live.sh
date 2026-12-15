#!/usr/bin/env bash
# A goto through a scene built from the spawn (relative /fill commands, `;`-separated), on pool instances in
# parallel: Optimal seed 0 and Human seeds 1-3 (PROFILES overrides, e.g. "optimal:0 human:1"). One summary line
# each: arrival, corrections, ticks/searches/diverged, and the move kinds the paths used. Logs under $OUT
# (SCENE_LOG overrides the RUST_LOG filter).
# Build first: tools/remote-run.sh cargo build --release -p acacia-bot --example goto
# A fill that carves under the spawn drops the bot a block and draws one correction there before the goto (the
# log's first CORRECTION at the "at" position): not the moves'.
# usage: tools/physics/scene-live.sh <name> "<cmds>" <dx> <dz> [dy]
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
goto=$HOME/work/$(basename "$root")/target/release/examples/goto
name=$1 cmds=$2 off="$3 $4 ${5:-}"
out=${OUT:-$HOME/work/scene-$name}; mkdir -p "$out"
i=0
for p in ${PROFILES:-optimal:0 human:1 human:2 human:3}; do
  prof=${p%:*} seed=${p#*:} i=$((i + 1)) log=$out/$prof-$seed.log
  # Player names: 16 characters at most, letters and digits only.
  bot=$(printf 'Sc%s' "$name" | tr -cd 'A-Za-z0-9' | cut -c1-12)$i
  export BEDROCK_RECORD=$out/$prof-$seed.trace
  # Through the environment: block states carry double quotes.
  ( BEDROCK_CMDS=$cmds timeout 600 bash "$root/tools/bds-pool.sh" run sh -c "env RUST_LOG=${SCENE_LOG:-acacia_bot::pathfind::pilot=debug} BEDROCK_PROFILE=$prof BEDROCK_SEED=$seed $goto 127.0.0.1:\$BDS_PORT $bot $off" >"$log" 2>&1
    kinds=$(grep -oE '\(\[[-0-9, ]+\], [A-Za-z]+\)' "$log" | grep -oE '[A-Za-z]+\)$' | sort | uniq -c | tr -s ' ' | tr '\n' ' ')
    echo "$prof-$seed: $(grep -E '^(arrived|failed)' "$log" || tail -1 "$log") | $(grep -cE '^CORRECTION' "$log") corrections | $(grep -E '^ticks ' "$log") | next kinds: $kinds" ) &
done
wait
echo "logs: $out"
