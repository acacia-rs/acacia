"""Ticks where the server's broadcast position (observe log) differs from what bot A sent (replay trace log).

usage: python3 tools/physics/obs_diff.py <observe.log> <replay trace log> [show]
The trace log is `RUST_LOG=acacia_bot::movement=trace replay <trace>` output.
"""
import re
import struct
import sys


def bits(v):
    return struct.unpack("<I", struct.pack("<f", v))[0]


def ulps(a, b):
    return bits(b) - bits(a) if a >= 0 else bits(a) - bits(b)


sent = {}
for line in open(sys.argv[2]):
    m = re.search(r"auth input tick=(\d+) .* pos=\[([^\]]+)\]", line)
    if m:
        sent[int(m.group(1))] = [float(v) for v in m.group(2).split(",")]
seen = {}
for line in open(sys.argv[1]):
    m = re.match(r"mp \d+ (\d+) \[([^\]]+)\]", line)
    if m:
        seen[int(m.group(1))] = [float(v) for v in m.group(2).split(",")]
both = sorted(set(sent) & set(seen))
# Teleports show as large jumps; drift is what stays under 1e-3.
bad = [(t, ulps(sent[t][0], seen[t][0]), ulps(sent[t][2], seen[t][2])) for t in both
       if (sent[t][0] != seen[t][0] or sent[t][2] != seen[t][2])
       and abs(sent[t][0] - seen[t][0]) < 1e-3 and abs(sent[t][2] - seen[t][2]) < 1e-3]
print(f"{len(both)} ticks compared, {len(bad)} differ (x {sum(1 for b in bad if b[1])}, z {sum(1 for b in bad if b[2])})")
if len(sys.argv) > 3:
    for t, dx, dz in bad[: int(sys.argv[3])]:
        print(t, "dx", dx, "dz", dz, "sent", sent[t], "seen", seen[t])
