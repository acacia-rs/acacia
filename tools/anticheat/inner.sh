#!/bin/bash
# box.sh's half inside the sandbox: boots /w, runs each drill, cuts the server log into seg/<n>-<drill>.log with the
# client's output in seg/<n>-<drill>.client.
mkfifo in
find plugins -name '*.log' -delete
/jdk/bin/java -Xmx1500M -jar /paper.jar --nogui < in > out.log 2>&1 &
server=$!
exec 8> in
timeout 200 tail -n +1 -f out.log | grep -m1 -E 'Done \(' > /dev/null || { echo "SERVER NEVER STARTED"; tail -n 20 out.log; exit 2; }
say() { echo "$1" >&8; }
say 'forceload add 0 -16 1280 16'
say 'forceload add 1296 -16 2500 16'
say 'op Driller'
say 'op Watcher'
say 'gamerule doImmediateRespawn false'
read -t 2 <> <(:)
plugin_logs() { [ -f geyser.log ] && cat geyser.log; find plugins -name '*.log' -not -path '*/spark/*' -exec cat {} + 2> /dev/null; }
if [ $# -gt 0 ]; then
	env -u DRILL_BEDROCK /java_drill 127.0.0.1 "${JAVA_PORT:-25565}" watch Watcher > watch.out 2>&1 &
	read -t 5 <> <(:)
fi
geyser=
if [ -n "${DRILL_BEDROCK:-}" ]; then
	: > geyser.log
	(cd geyser && exec /jdk/bin/java -Xmx700M -jar geyser.jar --nogui < /dev/null > ../geyser.log 2>&1) &
	geyser=$!
	timeout 60 tail -n +1 -f geyser.log | grep -m1 -E 'Done \(' > /dev/null || { echo "GEYSER NEVER STARTED"; tail -n 20 geyser.log; }
	read -t 3 <> <(:)
fi
n=0
for drill in "$@"; do
	n=$((n + 1))
	from=$(wc -l < out.log) heard=$(wc -l < watch.out) logged=$(plugin_logs | wc -l)
	seg=seg/$(printf %02d $n)-$drill
	course=(w=2 Control_L+w=3 wait=1 w+space=2 a=1 d=1 s=1 wait=1)
	case $drill in
		open)
			python3 -I /bridge.py in bridge.sock 25565 &
			timeout 240 bash -c 'until [ -e close ]; do read -t 1 <> <(:); done' ;;
		walk) timeout 60 /java_gate 127.0.0.1 25565 3 0 "${course[@]}" > "$seg.client" 2>&1 ;;
		cheat | hover | timer) ACACIA_GATE_CHEAT=$drill timeout 60 /java_gate 127.0.0.1 25565 3 0 "${course[@]}" > "$seg.client" 2>&1 ;;
		*) timeout "${DRILL_LIMIT:-240}" /java_drill 127.0.0.1 "${DRILL_PORT:-25565}" "$drill" Driller > "$seg.client" 2>&1 ;;
	esac
	read -t 2 <> <(:)
	tail -n +"$((from + 1))" out.log > "$seg.log"
	tail -n +"$((heard + 1))" watch.out | sed 's/^/staff: /' >> "$seg.log"
	plugin_logs | tail -n +"$((logged + 1))" | sed 's/^/file: /' >> "$seg.log"
done
[ -n "$geyser" ] && kill "$geyser"
say stop
exec 8>&-
timeout 60 tail --pid=$server -f /dev/null
