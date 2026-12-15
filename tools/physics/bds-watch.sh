#!/usr/bin/env bash
# Runs the Linux BDS in $BDS_DIR under gdb with bds_watch.py (one player's position/delta writes to $WATCH_LOG).
# usage: BDS_DIR=~/work/bds-ulp OBSERVE_LOG=<abs> WATCH_LOG=<abs> tools/physics/bds-watch.sh start|stop|cmd <console command>
set -euo pipefail
script=$(cd "$(dirname "$0")" && pwd)/bds_watch.py
cd "${BDS_DIR:?}"
case "${1:-}" in
  start)
    rm -f console bds.log; mkfifo console
    # Keeps the fifo open so BDS never reads EOF between commands.
    nohup sleep infinity >console 2>/dev/null </dev/null &
    echo $! >console.holder
    LD_LIBRARY_PATH=. nohup gdb -q -batch -x "$script" --args ./bedrock_server >gdb.log 2>&1 </dev/null &
    echo $! >gdb.pid
    for _ in $(seq 120); do grep -q 'Server started' bds.log 2>/dev/null && { echo started; exit 0; }; sleep 0.5; done
    echo "no 'Server started' in bds.log" >&2; exit 1 ;;
  stop)
    echo stop >console || true
    tail --pid="$(cat gdb.pid)" -f /dev/null & wait $! || true
    kill "$(cat console.holder)" 2>/dev/null || true ;;
  cmd) shift; echo "$*" >console ;;
  *) echo "usage: bds-watch.sh start|stop|cmd <command>" >&2; exit 2 ;;
esac
