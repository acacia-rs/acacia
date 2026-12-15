# gdb script: runs a Linux BDS and logs one player's movement writes (delta z, AABB faces) with the writing pc,
# as f32 bits. The player is the one whose position matches the last `mp` line of OBSERVE_LOG (examples/observe.rs,
# bot B's broadcast log), or with WATCH_ANY=1 the first player to move (a lone bot). WATCH_MODE=callers instead counts the return addresses of sinf/cosf calls.
# Usage: tools/physics/bds-watch.sh.
import os
import struct
import traceback

import gdb

# Linux BDS 1.26.52.3 (md5 9cddcad5). The player's move-relative, at its store of the new delta z (r15 =
# StateVectorComponent: position at 0, delta at 0x18); 0x7315cb6 is the same rule for mobs.
MOVE_RELATIVE_STORE = 0x75AAEEC
# Sets the position from the AABB (rsi = AABB, r8 = position): x, z = (min + max) * 0.5.
POSITION_FROM_BOX = 0x756ECB1
# After a virtual returns {flag, X}: flag 1 makes the server add X - position to its delta (0x740ba4a).
ADJUST_CHECK = 0x740B776
LOG = open(os.environ.get("WATCH_LOG", "watch.log"), "w", buffering=1)
OBSERVE_LOG = os.environ.get("OBSERVE_LOG", "observe.log")
state = {"base": None, "box": None, "image": 0, "hits": 0, "misses": 0}


def f32(addr):
    raw = bytes(gdb.selected_inferior().read_memory(addr, 4))
    return struct.unpack("<f", raw)[0], raw[::-1].hex()


def last_broadcast():
    try:
        with open(OBSERVE_LOG, "rb") as f:
            f.seek(max(0, os.path.getsize(OBSERVE_LOG) - 4096))
            lines = f.read().decode(errors="replace").splitlines()
    except OSError:
        return None
    for line in reversed(lines[:-1]):
        if line.startswith("mp ") and "[" in line and "]" in line:
            return [float(v) for v in line.split("[", 1)[1].split("]", 1)[0].split(",")]
    return None


class Safe(gdb.Breakpoint):
    """A breakpoint that never stops the inferior: an exception in `hit` is logged, not raised."""

    def stop(self):
        try:
            self.hit()
        except Exception:
            LOG.write("error " + traceback.format_exc().replace("\n", " | ") + "\n")
        return False


class Write(Safe):
    def __init__(self, addr, label):
        super().__init__(f"*(int*){addr:#x}", gdb.BP_WATCHPOINT, gdb.WP_WRITE, internal=True)
        self.addr, self.label = addr, label

    def hit(self):
        value, bits = f32(self.addr)
        pc = int(gdb.selected_frame().pc()) - state["image"]
        LOG.write(f"w {self.label} {pc:#x} {bits} {value!r}\n")
        if f"{pc:#x}" in STACK_PCS:
            LOG.write(f"stack {pc:#x} {' '.join(f'{r:#x}' for r in code_on_stack())}\n")


# WATCH_STACK=<pc,...>: writes from these pcs also log the code addresses found on the stack (no frame pointers,
# so a scan: the first few are the callers, interleaved with stale ones).
STACK_PCS = set(filter(None, os.environ.get("WATCH_STACK", "").split(",")))


def code_on_stack(words=96, keep=12):
    rsp = int(gdb.selected_frame().read_register("rsp"))
    raw = bytes(gdb.selected_inferior().read_memory(rsp, words * 8))
    found = []
    for (v,) in struct.iter_unpack("<Q", raw):
        off = v - state["image"]
        if 0x1000000 <= off < 0x10000000:
            found.append(off)
            if len(found) == keep:
                break
    return found


class BoxLock(Safe):
    def __init__(self):
        super().__init__(f"*{state['image'] + POSITION_FROM_BOX:#x}", internal=True)

    def hit(self):
        frame = gdb.selected_frame()
        if state["box"] or int(frame.read_register("r8")) != state["base"]:
            return
        box = state["box"] = int(frame.read_register("rsi"))
        for off, label in ((0, "min.x"), (8, "min.z"), (0x14, "max.z")):
            Write(box + off, label)
        LOG.write(f"box {box:#x}\n")


class Adjust(Safe):
    """The virtual's answer before `delta += X - pos` (taken when its flag is 1): flag, X, position."""

    def __init__(self):
        super().__init__(f"*{state['image'] + ADJUST_CHECK:#x}", internal=True)

    def hit(self):
        frame = gdb.selected_frame()
        if int(frame.read_register("r15")) != state["base"]:
            return
        rsp = int(frame.read_register("rsp"))
        flag = int(frame.read_register("rax")) & 0xFF
        x = [f32(rsp + off)[1] for off in (0x54, 0x58, 0x5C)]
        pos = [f32(state["base"] + off)[1] for off in (0, 4, 8)]
        LOG.write(f"adjust {flag} x {' '.join(x)} pos {' '.join(pos)}\n")


class Tick(Safe):
    def __init__(self):
        super().__init__(f"*{state['image'] + MOVE_RELATIVE_STORE:#x}", internal=True)

    def hit(self):
        base = int(gdb.selected_frame().read_register("r15"))
        if state["base"] is None:
            state["misses"] += 1
            if not os.environ.get("WATCH_ANY"):
                seen = last_broadcast()
                if seen is None or abs(f32(base)[0] - seen[0]) > 1.0 or abs(f32(base + 8)[0] - seen[2]) > 1.0:
                    return
            state["base"] = base
            Write(base + 0x20, "delta.z")
            BoxLock()
            Adjust()
            LOG.write(f"locked {base:#x} after {state['misses']}\n")
        if base == state["base"]:
            state["hits"] += 1
            inp = int(gdb.selected_frame().read_register("rbx"))
            impulse = " ".join(f32(inp + off)[1] for off in (0, 4, 8, 0xC))
            LOG.write(f"tick {state['hits']} {f32(base)[1]} {f32(base + 8)[1]} impulse+speed {impulse}\n")


class Callers(Safe):
    counts = {}

    def hit(self):
        ret = int(gdb.parse_and_eval("*(unsigned long*)$rsp")) - state["image"]
        key = (str(self.location), ret)
        Callers.counts[key] = Callers.counts.get(key, 0) + 1
        if sum(Callers.counts.values()) % 500 == 0:
            LOG.write("callers " + " ".join(f"{l}:{r:#x}:{n}" for (l, r), n in sorted(Callers.counts.items())) + "\n")


gdb.execute("set pagination off")
gdb.execute("set confirm off")
gdb.execute("set breakpoint pending on")
gdb.execute("handle all nostop noprint pass")
gdb.execute("handle SIGINT stop print nopass")
gdb.execute("starti < console > bds.log 2>&1")
for line in gdb.execute("info proc mappings", to_string=True).splitlines():
    if line.rstrip().endswith("bedrock_server"):
        state["image"] = int(line.split()[0], 16)
        break
LOG.write(f"image {state['image']:#x}\n")
if os.environ.get("WATCH_MODE") == "callers":
    Callers("sinf", internal=True)
    Callers("cosf", internal=True)
else:
    Tick()
gdb.execute("continue")
