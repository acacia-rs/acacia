#!/bin/bash
# The Java branch's pre-push gate: acacia-bot checks without the java feature (the gated build breaks silently),
# then the Java crates' and acacia-bot's tests on testbox with it. Prints `exit: <n>`, 0 only if both pass.
cd "$(dirname "$0")/.." || exit 1
cargo check -j 2 -p acacia-bot --all-targets --message-format short 2>&1 | grep -E '^(error|warning)' | head -20
check=${PIPESTATUS[0]}
echo "no-java check exit: $check"
bash tools/remote-test.sh -j 4 -p acacia-java-proto -p acacia-java-client -p acacia-java-physics -p acacia-bot -p acacia-host \
	--features acacia-bot/java 2>&1 | grep -E 'FAILED|panicked|^test result: F|^error|^exit:' | head -20
tests=${PIPESTATUS[0]}
[ "$check" = 0 ] && [ "$tests" = 0 ]
echo "exit: $?"
