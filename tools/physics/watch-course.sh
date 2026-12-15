#!/usr/bin/env bash
# The course on a fresh world under bds-watch.sh (WATCH_ANY: the lone bot is the watched player), traced to
# course.btrc; the server's per-tick writes and position chases (`adjust`) land in $BDS_DIR/watch.log.
# usage: BDS_DIR=~/work/bds-ulp BDS_PORT=19420 tools/physics/watch-course.sh [course args, e.g. up1,gap4 --profile human --seed 2]
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
export BDS_DIR=${BDS_DIR:?} WATCH_LOG=$BDS_DIR/watch.log OBSERVE_LOG=/dev/null WATCH_ANY=1
bin=$HOME/work/$(basename "$root")/target/release/examples/course
w=$root/tools/physics/bds-watch.sh
[ -f "$BDS_DIR/gdb.pid" ] && kill -0 "$(cat "$BDS_DIR/gdb.pid")" 2>/dev/null && "$w" stop
rm -rf "$BDS_DIR"/worlds/* "$WATCH_LOG" "$BDS_DIR/course.btrc"
"$w" start || exit 1
"$w" cmd gamerule domobspawning false
"$w" cmd kill @e[type=!player]
BEDROCK_RECORD=$BDS_DIR/course.btrc timeout 900 "$bin" "127.0.0.1:${BDS_PORT:?}" WatchC bedrock "$@" 2>&1 | grep -E 'corrections|total'
"$w" stop
echo "adjusts $(grep -c '^adjust 1' "$WATCH_LOG"), ticks $(grep -c '^tick ' "$WATCH_LOG")"
