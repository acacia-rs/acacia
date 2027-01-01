#!/bin/bash
# strict-bds.sh <server> <@account> <out dir> [job…]: acacia's Bedrock drills and fuzzer against a BDS 1.26.70+ with
# server-authoritative-movement-strict=true, one after another since an account joins once. Jobs: forge (the control,
# which must be corrected), shapes, or a drill example's name; all by default.
# Env: BDS_DIR (the server's directory on testbox: every job then starts on a new world, as one job's water floods
# the next one's pad), BINS (the built examples), ACACIA_TOKENS and ACACIA_TITLE (examples/support), SHAPE_ROUNDS (8), SEED (1),
# PHASES (comma separated, for drill examples that take a list).
SERVER=$1 NAME=$2 OUT=$3; shift 3
BINS=${BINS:-target/debug/examples}
mkdir -p "$OUT"
# One run at a time: a second would restart the server under the first.
exec 9> "/tmp/strict-bds-${SERVER##*:}.lock" && flock 9
CTL=$(dirname "$(realpath "$0")")/../bds-ctl.sh
# The server fails to bind its port without a word when a closed connection still lingers on it: wait, then see it listen.
fresh_world() {
	local port=${SERVER##*:}
	ssh testbox "cd '$BDS_DIR' || exit; bash '$CTL' stop
		for _ in \$(seq 90); do ss -tanH 'sport = :$port' | grep -q . || break; sleep 1; done
		rm -rf worlds/fuzz; bash '$CTL' start
		for _ in \$(seq 20); do ss -ltnH 'sport = :$port' | grep -q . && exit; sleep 1; done
		echo 'NOT LISTENING'" < /dev/null > "$OUT/server.log" 2>&1
	grep 'NOT LISTENING' "$OUT/server.log"
}
for job in "${@:-forge shapes drills flight glide_drill riptide_drill vehicle_drill entity_drill dimensions}"; do
	for name in $job; do
		export BEDROCK_RECORD=$OUT/$name.rec MAX_SECS=400
		[ -n "${BDS_DIR:-}" ] && fresh_world
		for _ in 1 2 3 4; do
			case $name in
				forge) FUZZ_CHEAT=1 "$BINS/fuzz" "$SERVER" "$NAME" 1 1 100 ;;
				shapes) FUZZ_SHAPES=1 "$BINS/fuzz" "$SERVER" "$NAME" "${SHAPE_ROUNDS:-8}" "${SEED:-1}" 300 ;;
				*) timeout 1200 "$BINS/$name" "$SERVER" "$NAME" ${PHASES:+"$PHASES"} ;;
			esac > "$OUT/$name.log" 2>&1
			code=$?
			grep -qE 'ServerIdConflict|does not answer' "$OUT/$name.log" || break
			# The server holds the account for a while after a session, and answers a while after it says it started.
			read -t 30 <> <(:)
		done
		# Two wordings: "corrections N" and "N corrections".
		echo "$name: exit $code, $(grep -cE 'corrections?:? *[1-9]|\b[1-9][0-9]* (vehicle |player )?corrections?' "$OUT/$name.log") lines with corrections of $(grep -ciE 'corrections?' "$OUT/$name.log")"
		read -t 15 <> <(:)
	done
done
exit 0
