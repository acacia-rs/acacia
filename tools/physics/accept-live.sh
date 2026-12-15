#!/usr/bin/env bash
# Live movement acceptance on strict BDS pool instances (fresh world each, pack off), in parallel: the course and a
# 500-block goto for Optimal and Human seeds 1-3. One summary line per run; logs under $OUT (default ~/work/accept-<ts>).
# Build first: tools/remote-run.sh cargo build --release -p acacia-bot --example course --example goto
# usage: tools/physics/accept-live.sh [course|goto|all]
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
bin=$HOME/work/$(basename "$root")/target/release/examples
pool="bash $root/tools/bds-pool.sh run"
out=${OUT:-$HOME/work/accept-$(date +%m%d-%H%M)}; mkdir -p "$out"
what=${1:-all}
runs=()
for p in optimal:0 human:1 human:2 human:3; do
  prof=${p%:*} seed=${p#*:}
  [ "$what" != goto ] && runs+=("course-$prof-$seed|$bin/course 127.0.0.1:\$BDS_PORT Course$seed bedrock --profile $prof --seed $seed")
  [ "$what" != course ] && runs+=("goto-$prof-$seed|env BEDROCK_PROFILE=$prof BEDROCK_SEED=$seed $bin/goto 127.0.0.1:\$BDS_PORT Goto$seed 500 0")
done
for r in "${runs[@]}"; do
  name=${r%%|*} cmd=${r#*|}
  ( timeout 900 $pool sh -c "$cmd" >"$out/$name.log" 2>&1
    case $name in
      course*) s=$(grep -E 'total corrections' "$out/$name.log") ;;
      goto*) s="$(grep -E '^(arrived|failed)' "$out/$name.log") $(grep -cE '^CORRECTION' "$out/$name.log") corrections, $(grep -E '^ticks ' "$out/$name.log")" ;;
    esac
    echo "$name: ${s:-no summary (see $out/$name.log)}" ) &
done
wait
echo "logs: $out"
