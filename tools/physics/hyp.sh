#!/bin/sh
# usage: [REPLAY=<binary>] [HYP_TOL=0] tools/physics/hyp.sh "<traces>" "HYP_X=1" ["HYP_X=1 HYP_Y=1" ...]
# A/B test of a candidate rule wrapped in an env toggle: prints each trace's correction mismatches without the
# toggle ("base") and with each setting. "" for the traces means the regression set (crates/acacia-bot/tests/traces).
# REPLAY defaults to testbox's release build of this worktree (build it first: tools/remote-run.sh cargo build
# --release -p acacia-bot --example replay). Keep the toggle's off branch byte-identical to the current rule.
R=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
replay=${REPLAY:-$HOME/work/$(basename "$R")/target/release/examples/replay}
traces=${1:-$(ls "$R"/crates/acacia-bot/tests/traces/*.btrc.gz)}; shift
for t in $traces; do
  line="$(basename "$t"):"
  for e in "" "$@"; do
    n=$(env $e "$replay" "$t" ${HYP_TOL:+--correction-tolerance $HYP_TOL} 2>/dev/null | grep 'ticks replayed' | sed 's/.*teleport), //; s/ of .*//')
    line="$line ${e:-base}=$n"
  done
  echo "$line"
done
