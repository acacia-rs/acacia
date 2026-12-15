#!/usr/bin/env bash
# Live A/B of physics toggles against the server's own positions: per setting, a fresh watch-drill run, then the
# trace replayed under the same setting and compared with the broadcasts (obs_diff.py). Runs kept in $BDS_DIR/runs.
# usage: BDS_DIR=~/work/bds-ulp BDS_PORT=19420 tools/physics/obs-ab.sh <yaws> <ticks> "" "HYP_X=1" ...  (OBS_MODE, OBS_START)
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
replay=${REPLAY:-$HOME/work/$(basename "$root")/target/release/examples/replay}
yaws=$1 ticks=$2; shift 2
for setting in "$@"; do
  tag=${setting:-base}; tag=${tag// /_}
  out=$BDS_DIR/runs/${OBS_MODE:-hop}-$tag; rm -rf "$out"; mkdir -p "$out"
  env $setting "$here/watch-drill.sh" "$yaws" "$ticks" >"$out/drill.log" 2>&1
  cp "$BDS_DIR"/{observe.log,watch.log,obsA.btrc} "$out/"
  env $setting RUST_LOG=acacia_bot::movement=trace "$replay" "$out/obsA.btrc" >"$out/replay.trace" 2>&1
  echo "$tag: corrections $(grep -oE 'corrections [0-9]+' "$out/drill.log" | awk '{s+=$2} END {print s+0}'), $(python3 "$here/obs_diff.py" "$out/observe.log" "$out/replay.trace")"
done
