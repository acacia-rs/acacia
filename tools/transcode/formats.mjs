// The containers recorded packets live in. Layouts: acacia-testserver src/script.rs, acacia-bot src/trace/mod.rs.
const PLAYER_AUTH_INPUT = 144;
const [PACKET, INPUT, START, MARK, EQUIPMENT, RIDE, GLIDE_BOOST, SOLIDS, RIPTIDE] = [0, 1, 2, 3, 4, 5, 6, 7, 8];
/** Floats after a ride event's tag: boat, horse, leave, seat. */
const RIDE_VALUES = [4, 6, 3, 0];

export function readVarint(b, at) {
  let value = 0, shift = 0;
  for (;;) {
    const byte = b[at++];
    value += (byte & 0x7f) * 2 ** shift;
    if (byte < 0x80) return [value, at];
    shift += 7;
  }
}

export function varint(value) {
  const out = [];
  while (value >= 0x80) { out.push((value % 128) | 0x80); value = Math.floor(value / 128); }
  return Buffer.from([...out, value]);
}

const sized = (b) => {
  const len = Buffer.alloc(4);
  len.writeUInt32LE(b.length);
  return Buffer.concat([len, b]);
};

/** An inflated fake-server script with every sent packet's body converted. */
export function mapScript(b, convert) {
  const out = [];
  for (let at = 0; at < b.length;) {
    const start = at, kind = b[at++];
    if (kind === 0) at += 4;
    else if (kind === 2) at += 12 + b.readUInt32LE(at + 8);
    else if (kind === 1) {
      const len = b.readUInt32LE(at + 4), packet = b.subarray(at + 8, at + 8 + len);
      const [header, body] = readVarint(packet, 0);
      out.push(b.subarray(start, at + 4), sized(Buffer.concat([packet.subarray(0, body), convert(header & 0x3ff, packet.subarray(body))])));
      at += 8 + len;
      continue;
    } else throw new Error(`script record ${kind} at ${start}`);
    out.push(b.subarray(start, at));
  }
  return Buffer.concat(out);
}

/** An unzipped movement trace with its packets and inputs converted; a truncated last event is dropped. */
export function mapTrace(b, convert) {
  const out = [b.subarray(0, 5)];
  for (let at = 5; at < b.length;) {
    const start = at, kind = b[at++];
    if (kind === PACKET || kind === INPUT) {
      const id = kind === PACKET ? b.readUInt32LE(at) : PLAYER_AUTH_INPUT;
      if (kind === PACKET) at += 4;
      if (at + 4 > b.length || at + 4 + b.readUInt32LE(at) > b.length) break;
      const len = b.readUInt32LE(at);
      out.push(b.subarray(start, at), sized(convert(id, b.subarray(at + 4, at + 4 + len))));
      at += 4 + len;
      continue;
    }
    if (kind === START || kind === EQUIPMENT) at += 20;
    else if (kind === MARK) at += 4 + b.readUInt32LE(at);
    else if (kind === RIDE) at += 1 + 4 * RIDE_VALUES[b[at]];
    else if (kind === SOLIDS) at += 4 + 24 * b.readUInt32LE(at);
    else if (kind === RIPTIDE) at += 1;
    else if (kind !== GLIDE_BOOST) throw new Error(`trace event ${kind} at ${start}`);
    out.push(b.subarray(start, at));
  }
  return Buffer.concat(out);
}
