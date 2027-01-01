#!/bin/bash
# Every java_drill name but the fuzzer and the controls, read from the drills' NAMES tables.
D=$(dirname "$(realpath "$0")")/../../crates/acacia-bot/examples/java_drill
grep -hoPz '(?s)const NAMES: &\[&str\] = &\[.*?\];' "$D"/*.rs | tr '\0' '\n' | grep -oP '"\K[a-z0-9_]+(?=")' | grep -vxE 'fuzz|forge' | xargs
