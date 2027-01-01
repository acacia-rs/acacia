#!/usr/bin/env python3
"""bridge.py in <socket> <port> | out <port> <socket> [log]: carries TCP over a unix socket, so a client outside the
sandbox reaches the server inside without the sandbox getting a network. `log` lists what judges a real client, which
reports nothing itself: the server's position packets (setbacks), its windows, and the client's own positions."""
import socket
import struct
import sys
import threading
import time

# acacia-java-proto's ids.rs, play state.
TO_CLIENT = {18: "close", 61: "open", 74: "SETBACK"}
TO_SERVER = {19: "close", 30: "move", 31: "move"}


def varint(data, at):
    value = shift = 0
    while at < len(data):
        byte = data[at]
        value |= (byte & 127) << shift
        at, shift = at + 1, shift + 7
        if byte < 128:
            return value, at
    return None, at


def tap(names, log):
    """Feeds on a stream and logs the named packets; they are short, so never compressed (a leading 0 says so)."""
    data = bytearray()

    def feed(chunk):
        data.extend(chunk)
        while True:
            size, at = varint(data, 0)
            if size is None or len(data) < at + size:
                return
            body = bytes(data[at:at + size])
            del data[:at + size]
            name = names.get(body[1]) if len(body) > 1 and body[0] == 0 else None
            if name:
                at = 2 if name == "move" else varint(body, 2)[1]
                where = ["%.5f" % v for v in struct.unpack_from(">3d", body, at)] if name in ("move", "SETBACK") else []
                print("%.3f" % time.time(), name, *where, file=log, flush=True)

    return feed


def pump(a, b, feed=None):
    try:
        while data := a.recv(65536):
            b.sendall(data)
            if feed:
                feed(data)
    except OSError:
        pass
    for s in (a, b):
        try:
            s.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass


side, a, b = sys.argv[1:4]
log = open(sys.argv[4], "w") if len(sys.argv) > 4 else None
if side == "in":
    server = socket.socket(socket.AF_UNIX)
    server.bind(a)
else:
    server = socket.create_server(("127.0.0.1", int(a)))
server.listen()
while True:
    near, _ = server.accept()
    if side == "in":
        far = socket.create_connection(("127.0.0.1", int(b)))
    else:
        far = socket.socket(socket.AF_UNIX)
        far.connect(b)
    for s in (near, far):
        if s.family != socket.AF_UNIX:
            s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    threading.Thread(target=pump, args=(near, far, log and tap(TO_SERVER, log)), daemon=True).start()
    threading.Thread(target=pump, args=(far, near, log and tap(TO_CLIENT, log)), daemon=True).start()
