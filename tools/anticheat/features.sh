#!/bin/bash
# features.sh <slug>: the fuzzer with one terrain feature at a time, JOBS (3) servers at once, to name what an
# anticheat objects to. Env: FEATURES, FUZZ_SEED, FUZZ_ROUNDS (3) and box.sh's. Runs land in run/<slug>-only-<feature>.
T=$(dirname "$(realpath "$0")")
export FUZZ_ROUNDS=${FUZZ_ROUNDS:-3} DRILL_LIMIT=${DRILL_LIMIT:-300} AC_BINS
port=60
for feature in ${FEATURES:-none floors obstacles web pools flow climb honeywall inside lava bubbles ceiling shapes}; do
	port=$((port + 1))
	echo "AC_PORT=$port FUZZ_ONLY=$feature,sprint,jump,sneak AC_TAG=-only-$feature $T/box.sh $1 fuzz"
done | tr '\n' '\0' | xargs -0 -P "${JOBS:-3}" -I{} bash -c '{} > /dev/null 2>&1'
for run in "${AC_DIR:-$HOME/java-truth/anticheats}/run/$1"-only-*; do
	echo "${run##*-only-}: $(grep -ohP 'FUZZ.*round \d+ setbacks \K\d+' "$run"/seg/*-fuzz.client | xargs)"
done
