#!/usr/bin/env bash
# Runs a filtered acacia-bot lib test on testbox and prints the test log's lines matching $GREP (default: plan
# summaries, nodes, per-seed outcomes, divergences, panics).
# usage: [REMOTE_ENV="A=1"] [GREP=regex] [RELEASE=1] tools/physics/test-log.sh <filter>...
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
"$root/tools/remote-test.sh" ${RELEASE:+--release} -p acacia-bot --lib -- --nocapture "$@" | tail -n 2
ssh testbox "grep -aE '${GREP:-^(plan |  NODE|[A-Za-z-]+ (Optimal|Human)|Optimal seed|Human seed|tick [0-9]+: diverged)|panicked|assert}' work/$(basename "$root")/test.log" | cut -c1-260 | head -n "${LINES_MAX:-120}"
