#!/bin/bash
# real.sh <slug> <commands file> <xkeys step…>: the real 26.4.1 client on the same anticheat, the tiebreaker when one
# objects to acacia. The commands run on the server's console once it has joined; the steps are tools/xkeys.py's.
# RECORDER is the checkout of the bridge mod with move-trace.sh's built client. Needs Xvfb; read it with report.py;
# packets.log in the run's folder has the client's positions and the server's setbacks.
T=$(dirname "$(realpath "$0")")
J=${RECORDER:-/srv/agents/work/jb-phys-trace-26.4}
SLUG=$1 COMMANDS=$(realpath "$2"); shift 2
R=${AC_DIR:-$HOME/java-truth/anticheats}/run/$SLUG-real
PORT=${REAL_PORT:-25680} DISP=:${REAL_DISPLAY:-90}
RUN=$J/.workers/real
mkdir -p "$RUN"
[ -f "$RUN/options.txt" ] || cp "$J/mod/run/options.txt" "$RUN/"
rm -rf "$RUN/logs" "$R/bridge.sock" "$R/close" "$R/out.log"
AC_TAG=-real "$T/box.sh" "$SLUG" open > "$RUN/box.log" 2>&1 &
box=$!
trap 'touch "$R/close"; kill "$xvfb" "$bridge" 2> /dev/null; kill -- -"$client" 2> /dev/null; wait "$box"' EXIT
timeout 90 tail -n +1 --retry -f "$R/out.log" 2> /dev/null | grep -m1 'Watcher joined' > /dev/null || { echo "NO SERVER"; cat "$RUN/box.log"; exit 1; }
read -t 6 <> <(:)
python3 -I "$T/bridge.py" out "$PORT" "$R/bridge.sock" "$R/packets.log" &
bridge=$!
Xvfb "$DISP" -screen 0 1280x720x24 +extension GLX +render -nolisten tcp -noreset 2> /dev/null &
xvfb=$!
timeout 10 bash -c "until [ -S /tmp/.X11-unix/X${DISP#:} ]; do :; done" || { echo "NO DISPLAY"; exit 1; }
export DISPLAY=$DISP LIBGL_ALWAYS_SOFTWARE=1 SDL_VIDEO_FORCE_EGL=1
(cd "$RUN" && exec setsid "$HOME/java-truth/jdk/bin/java" -Xmx900M "-Dfabric.dli.config=$J/mod/.gradle/loom-cache/launch.cfg" \
	-Dfabric.dli.env=client -Dfabric.dli.main=net.fabricmc.loader.impl.launch.knot.KnotClient "@$J/mod/build/loom-cache/argFiles/runClient" \
	-XX:StackShadowPages=32 --sun-misc-unsafe-memory-access=allow --enable-native-access=ALL-UNNAMED \
	net.fabricmc.devlaunchinjector.Main --quickPlayMultiplayer "127.0.0.1:$PORT" > client.log 2>&1) &
client=$!
timeout 90 tail -n +1 -f "$R/out.log" | grep -m1 'Player[0-9]* joined the game' > /dev/null || { echo "NEVER JOINED"; exit 1; }
read -t 8 <> <(:)
while read -r line; do
	[ -n "$line" ] && echo "$line" > "$R/in" && read -t 0.3 <> <(:)
done < "$COMMANDS"
read -t 5 <> <(:)
uv run -q --with python-xlib "$J/tools/xkeys.py" "$DISP" "$@"
read -t 2 <> <(:)
