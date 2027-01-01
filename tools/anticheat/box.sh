#!/bin/bash
# Runs java_drill scenarios on Paper with one third-party anticheat, all inside a bubblewrap sandbox: no network but
# its own loopback (Geyser aside), no home directory, nothing writable but the run directory. Third-party jars see nothing else.
# tools/anticheat/box.sh <slug|none> <drill...>      one segment of server log per drill in $AC_DIR/run/<slug>/seg
# `walk` is java_gate's honest walk; `cheat`, `hover` and `timer` its hacks: the controls that the anticheat is on.
# A second player with every staff permission, Watcher, records the alerts staff get.
# AC_DIR holds <slug>/plugin.jar, and config/<slug>/ overrides copied into plugins/. AC_TAG names a second run dir.
# `boar` (Geyser with the Boar extension) and `geyser` run the drills as a Bedrock player.
# AC_NET=1 allows the network, for a first boot without drills: Intave downloads its libraries then
# (keep the run's .intave and .cache in $AC_DIR/home/intave for the later runs).
# FUZZ_* variables reach the drills. Read the result with tools/anticheat/report.py.
set -u
T=$(cd "$(dirname "$0")" && pwd)
AC=${AC_DIR:-$HOME/java-truth/anticheats}
PAPER=${GRIM_DIR:-$HOME/java-truth/grim-26.4.1}
BINS=${AC_BINS:-$T/../../target/debug/examples}
SLUG=$1
shift
PORT=25565 NET=
SHARED='--share-net --ro-bind /etc/resolv.conf /etc/resolv.conf --ro-bind /etc/nsswitch.conf /etc/nsswitch.conf'
[ -n "${AC_NET:-}" ] && PORT=25610 NET=$SHARED
R=$AC/run/$SLUG${AC_TAG:-}
rm -rf "$R/world" "$R/seg" "$R/in" "$R/logs"
mkdir -p "$R/plugins" "$R/seg" "$R/config" "$R/libraries" "$R/versions" "$R/cache"
rm -f "$R"/plugins/*.jar
if [ "$SLUG" = geyser ] || [ "$SLUG" = boar ]; then
	# The drills join as a Bedrock player; `geyser` is the same server without Boar.
	# Geyser fetches Mojang's login keys at boot, so these two get the host's network, on ports of their own.
	export DRILL_BEDROCK=1 DRILL_PORT=$((19611 + ${AC_PORT:-0}))
	PORT=$((25611 + ${AC_PORT:-0})) NET=$SHARED
	# Standalone, because the Spigot edition renames the libraries Boar calls.
	mkdir -p "$R/geyser/extensions"
	rm -f "$R"/geyser/extensions/*.jar
	cp "$AC/geyser/standalone.jar" "$R/geyser/geyser.jar"
	[ "$SLUG" = boar ] && cp "$AC/boar/extension.jar" "$R/geyser/extensions/boar.jar"
	printf '%s\n' 'bedrock:' '  address: 127.0.0.1' "  port: $DRILL_PORT" '  transport: both' "  webrtc-port: $((DRILL_PORT + 50))" \
		'java:' '  address: 127.0.0.1' "  port: $PORT" '  auth-type: offline' \
		'advanced:' '  bedrock:' '    validate-bedrock-login: false' 'config-version: 12' > "$R/geyser/config.yml"
	[ -d "$AC/config/$SLUG" ] && cp -r "$AC/config/$SLUG/." "$R/geyser/"
elif [ "$SLUG" != none ]; then
	cp "$AC/$SLUG/plugin.jar" "$R/plugins/$SLUG.jar"
	unzip -p "$AC/$SLUG/plugin.jar" plugin.yml | tr -d '\r' | grep -A4 '^depend:' | grep -q packetevents && cp "$AC/packetevents/plugin.jar" "$R/plugins/packetevents.jar"
	[ -d "$AC/home/$SLUG" ] && cp -r "$AC/home/$SLUG/." "$R/"
	[ "$SLUG" = kestrelac ] && cp "$AC/protocollib/plugin.jar" "$R/plugins/protocollib.jar"
	[ -d "$AC/config/$SLUG" ] && cp -r "$AC/config/$SLUG/." "$R/plugins/"
fi
echo eula=true > "$R/eula.txt"
printf '%s\n' online-mode=false white-list=false "server-port=$PORT" server-ip=127.0.0.1 level-type=minecraft:flat spawn-protection=0 view-distance=4 \
	simulation-distance=4 gamemode=survival difficulty=peaceful allow-flight=true > "$R/server.properties"
printf '%s\n' 'acacia.watch:' '  default: op' '  children:' \
	"$(printf '    %s: true\n' intave.alert.receive intave.admin jester.alerts jester.alerts.silent void.alerts grim.alerts counter.alerts \
		kestrel.alerts tickshield.alerts truthful.alerts huskyguard.alerts bsanticheat.admin)" > "$R/permissions.yml"
case $SLUG in
	intave) printf 'intave verbose\n' ;;
	kestrelac) printf 'kestrel alerts\n' ;;
	voidac) printf 'void verbose\n' ;;
	jester-anticheat) printf 'jester alerts\njester verbose\n' ;;
	*) ;;
esac > "$R/watch.cmds"
exec bwrap --unshare-all $NET --die-with-parent --new-session --clearenv --setenv PATH /usr/bin --setenv HOME /w --setenv JAVA_TOOL_OPTIONS -Duser.home=/w --setenv LANG C.UTF-8 \
	$(env | grep -E '^(FUZZ|DRILL)_[A-Z_]+=' | sed 's/=/ /; s/^/--setenv /') \
	--ro-bind /usr /usr --symlink usr/lib /lib --symlink usr/lib64 /lib64 --symlink usr/bin /bin \
	--ro-bind /etc/hosts /etc/hosts --ro-bind /etc/passwd /etc/passwd --ro-bind /etc/alternatives /etc/alternatives \
	--proc /proc --dev /dev --tmpfs /tmp \
	--ro-bind "$HOME/java-truth/jdk" /jdk --ro-bind "$PAPER/paper.jar" /paper.jar \
	--ro-bind "$(realpath "$BINS/java_drill")" /java_drill --ro-bind "$(realpath "$BINS/java_gate")" /java_gate \
	--ro-bind "$T/inner.sh" /inner.sh --ro-bind "$T/bridge.py" /bridge.py --bind "$R" /w \
	--ro-bind "$PAPER/join/libraries" /w/libraries --ro-bind "$PAPER/join/versions" /w/versions --ro-bind "$PAPER/join/cache" /w/cache \
	--setenv JAVA_PORT $PORT --chdir /w bash /inner.sh "$@"
