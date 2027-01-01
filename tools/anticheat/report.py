"""report.py <run dir...> [-v]: what each anticheat logged per drill, past what the server itself logs.

One row per drill: setbacks and check from java_drill (or java_gate's corrections), and the count of other log lines;
-v prints those lines, similar ones folded together.
"""
import collections
import glob
import os
import re
import sys

# The server's own lines during a drill.
VANILLA = re.compile(
    r"System chat|issued server command|UUID of player|logged in with entity id|lost connection|joined the game|left the game|"
    r"\[Driller: |^<|Not Secure|Made Driller|forceload|Marked chunk|No chunks|Saving|Can't keep up|^\s*$|^/|"
    r"Disconnecting|Chunk|Changed the block|gamerule|Gamerule|has made the advancement|Summoned|Driller (was|died|fell|burned|drowned)|"
    r"^staff: (multiplayer\.player|commands\.|\[?Driller|<|chat\.type|gameMode|advancements)|UpdateChecker|[Uu]pdate check|discovery\.minecraftservices|authlib|^(staff: |file: )?(Caused by|\s*at |\.\.\. \d+ more)|^at |Failed to connect$|joined with (Vanilla|version)|"
    r"^staff:\s*$|STUN message|Sending keepalive|Send failed, errno|Player connected with username|remote [Jj]ava server"
)
CLEAN = re.compile(r"\x1b\[[0-9;]*m|^\[[0-9:]+ (INFO|WARN|ERROR)\]: |§.")


def lines(path):
    for line in open(path, errors="replace"):
        text = CLEAN.sub("", CLEAN.sub("", line.rstrip("\n"))).strip()
        if text and not VANILLA.search(text):
            yield text


def client(path):
    if not os.path.exists(path):
        return "0", "real client"
    text = open(path, errors="replace").read()
    drill = re.search(r"^DRILL \S+ setbacks (\d+) check (.*)$", text, re.M)
    if drill:
        return drill[1], drill[2][:90]
    gate = re.search(r"(\d+) server corrections", text)
    return (gate[1], "ok") if gate else ("-", "no result: " + (text.strip().splitlines() or [""])[-1][:80])


verbose = "-v" in sys.argv
for run in (a for a in sys.argv[1:] if a != "-v"):
    print(f"== {os.path.basename(run.rstrip('/'))}")
    clean = []
    for log in sorted(glob.glob(f"{run}/seg/*.log")):
        name = os.path.basename(log)[3:-4]
        setbacks, check = client(log[:-4] + ".client")
        if "The server has not responded" in open(log, errors="replace").read():
            print(f"  {name:20} SERVER FROZE: says nothing, run it again")
            continue
        found = list(lines(log))
        if not found and setbacks == "0" and check == "ok":
            clean.append(name)
            continue
        print(f"  {name:20} setbacks {setbacks:>3}  lines {len(found):>3}  {check}")
        if verbose:
            folded = collections.Counter(re.sub(r"-?\d+(\.\d+)?([eE]-?\d+)?", "#", t)[:200] for t in found)
            shown = {}
            for t in found:
                shown.setdefault(re.sub(r"-?\d+(\.\d+)?([eE]-?\d+)?", "#", t)[:200], t)
            for key, count in folded.most_common(8):
                print(f"      {count:3}x {shown[key][:210]}")
    print(f"  clean: {' '.join(clean) or '-'}")
