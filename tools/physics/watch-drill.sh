#!/usr/bin/env bash
# Fresh world under bds-watch.sh, then examples/observe (bot A traced to obsA.btrc); logs land in $BDS_DIR.
# usage: BDS_DIR=~/work/bds-ulp BDS_PORT=19420 tools/physics/watch-drill.sh [yaws] [ticks]   (env OBS_START, OBS_MODE)
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
export BDS_DIR=${BDS_DIR:?} OBSERVE_LOG=$BDS_DIR/observe.log WATCH_LOG=$BDS_DIR/watch.log
bin=${OBS_BIN:-$HOME/work/$(basename "$root")/target/release/examples/observe}
w=$root/tools/physics/bds-watch.sh
[ -f "$BDS_DIR/gdb.pid" ] && kill -0 "$(cat "$BDS_DIR/gdb.pid")" 2>/dev/null && "$w" stop
rm -rf "$BDS_DIR"/worlds/* "$OBSERVE_LOG" "$WATCH_LOG" "$BDS_DIR/obsA.btrc"
"$w" start || exit 1
"$w" cmd gamerule domobspawning false
"$w" cmd kill @e[type=!player]
OBS_START=${OBS_START:-17.5,0.5} BEDROCK_RECORD=$BDS_DIR/obsA.btrc timeout 300 "$bin" "127.0.0.1:${BDS_PORT:?}" ObsA ObsB "${1:-8}" "${2:-20}" 2>&1 | tail -n 12
"$w" stop
grep -c '^w ' "$WATCH_LOG"; grep -vE '^(w|tick) ' "$WATCH_LOG" | head -n 25
