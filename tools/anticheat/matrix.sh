#!/bin/bash
# matrix.sh <slug…>: every drill and fuzz seeds against each anticheat, in shards, JOBS (3) servers at a time.
# Run it on testbox, detached: a server short of memory freezes and its drills say nothing.
# Env: SHARDS (4) per anticheat, SEEDS (1 9 17) first seeds of FUZZ_ROUNDS (8) each, ONLY="drill…" instead of all,
# and box.sh's. Runs land in run/<slug>-s<n> and run/<slug>-f<seed>; read them with report.py.
T=$(dirname "$(realpath "$0")")
export FUZZ_ROUNDS=${FUZZ_ROUNDS:-8} DRILL_LIMIT=${DRILL_LIMIT:-400} AC_BINS
SHARDS=${SHARDS:-4}
# A name that is no drill prints the list; the controls and the fuzzer are not among the shards.
all=${ONLY:-$("$T/names.sh")}
read -ra names <<< "$all"
port=0
for slug in "$@"; do
	# Last in every run: an anticheat that is off must not read as clean.
	control=cheat
	[ "$slug" = boar ] && control=forge
	for ((i = 0; i < SHARDS; i++)); do
		mine=
		for ((j = i; j < ${#names[@]}; j += SHARDS)); do mine+=" ${names[j]}"; done
		port=$((port + 1))
		[ -n "$mine" ] && echo "AC_PORT=$port AC_TAG=-s$i $T/box.sh $slug$mine $control"
	done
	for seed in ${SEEDS-1 9 17}; do
		port=$((port + 1))
		echo "AC_PORT=$port FUZZ_SEED=$seed AC_TAG=-f$seed $T/box.sh $slug fuzz $control"
	done
done | tr '\n' '\0' | xargs -0 -P "${JOBS:-3}" -I{} bash -c '{} > /dev/null 2>&1'
