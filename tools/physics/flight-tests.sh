#!/usr/bin/env bash
# The flight pilot's synthetic tests (pathfind/flight/tests.rs) on testbox, release. FLIGHT_TRACE=land|all prints
# per-tick traces into the testbox test.log (the trace lines are left out of what is shown here).
# usage: tools/physics/flight-tests.sh [test filter, default flight::]
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
trace=()
[ -n "${FLIGHT_TRACE:-}" ] && trace=(--config "env.FLIGHT_TRACE=\"$FLIGHT_TRACE\"")
"$root/tools/remote-test.sh" "${trace[@]}" --release -p acacia-bot --lib "${1:-flight::}" -- --nocapture 2>&1 | grep -vE '^t[0-9]+ '
grep -E 'Flown|panicked|^test result' "$HOME/work/$(basename "$root")/test.log" | cut -c1-300
