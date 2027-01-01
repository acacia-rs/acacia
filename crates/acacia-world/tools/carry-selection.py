"""Rewrites data/selection.bin for a new blocks.bin from the previous pair: a state keeps the boxes of the old state
with the same name and shared properties; blocks the old pair lacks take TEMPLATES, else their collision boxes.

usage: python3 tools/carry-selection.py <old blocks.bin> <old selection.bin>   (docs/selection-shapes.md)
"""
import os
import re
import struct
import sys

DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "data")
# New block -> an old block of the same shape and properties.
TEMPLATES = [
    (r"_wall$", "cobblestone_wall"), (r"_double_slab$", "smooth_stone_double_slab"), (r"_slab$", "smooth_stone_slab"),
    (r"_stairs$", "stone_stairs"), (r"^icicle$", "pointed_dripstone"),
]


def read_blocks(path):
    """[(name, {prop: value}, collision boxes)] by runtime id (layout: gen-blocks.mjs)."""
    b, p = open(path, "rb").read(), 4
    assert b[:4] == b"BWB3", f"{path}: bad magic"

    def take(fmt):
        nonlocal p
        v = struct.unpack_from("<" + fmt, b, p)
        p += struct.calcsize("<" + fmt)
        return v

    take(f"{take('B')[0]}f")
    strings = [take(f"{take('H')[0]}s")[0].decode() for _ in range(take("I")[0])]
    shapes = [[take("6f") for _ in range(take("B")[0])] for _ in range(take("I")[0])]
    for _ in range(take("H")[0]):
        take("fBBB")
    out = []
    for _ in range(take("I")[0]):
        name, props, shape, *_ = take("HHHHBBIHB")
        kv = dict(x.split("=", 1) for x in strings[props].split(",") if x)
        out.append((strings[name].removeprefix("minecraft:"), kv, shapes[shape]))
    return out


def read_selection(path):
    """[(boxes, random offset)] by runtime id (layout: gen-selection.py)."""
    b, p = open(path, "rb").read(), 8
    assert b[:4] == b"BSL2", f"{path}: bad magic"
    shapes = []
    for _ in range(struct.unpack_from("<I", b, 4)[0]):
        k = b[p]
        shapes.append([struct.unpack_from("<6f", b, p + 1 + 24 * i) for i in range(k)])
        p += 1 + 24 * k
    (n,), p = struct.unpack_from("<I", b, p), p + 4
    return [(shapes[i], o) for i, o in struct.iter_unpack("<HB", b[p:p + 3 * n])]


def write_selection(path, selection):
    table, ids = {}, []
    for boxes, offset in selection:
        ids.append((table.setdefault(tuple(map(tuple, boxes)), len(table)), offset))
    out = bytearray(b"BSL2") + struct.pack("<I", len(table))
    for boxes in table:
        out += struct.pack("<B", len(boxes)) + b"".join(struct.pack("<6f", *box) for box in boxes)
    out += struct.pack("<I", len(ids)) + b"".join(struct.pack("<HB", *i) for i in ids)
    open(path, "wb").write(out)
    print(f"{len(ids)} states, {len(table)} shapes")


def main():
    old, selection = read_blocks(sys.argv[1]), read_selection(sys.argv[2])
    assert len(old) == len(selection), "the old files don't match"
    keys = {name: set(kv) for name, kv, _ in old}
    index = {(name, frozenset(kv.items())): sel for (name, kv, _), sel in zip(old, selection)}
    carried, collision = [], set()
    for name, kv, boxes in read_blocks(os.path.join(DATA, "blocks.bin")):
        source = name if name in keys else next((t for pattern, t in TEMPLATES if re.search(pattern, name)), None)
        if source is None:
            collision.add(name)
            carried.append((boxes, 0))
            continue
        shared = frozenset((k, v) for k, v in kv.items() if k in keys[source])
        assert (source, shared) in index, f"{name} {kv}: no such state of {source}"
        carried.append(index[source, shared])
    write_selection(os.path.join(DATA, "selection.bin"), carried)
    print("collision boxes used for:", *sorted(collision))


if __name__ == "__main__":
    main()
