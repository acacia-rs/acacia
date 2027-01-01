// Block ids from one vanilla palette to another: sequential ones (Geyser) with a server's custom blocks among them,
// and hashed ones (BDS).
import fs from 'node:fs';
import { fnv1_64, readNbt } from '../../crates/acacia-world/tools/nbt.mjs';
import { readVarint, varint } from './formats.mjs';

const plain = (v) => (v !== null && typeof v === 'object' && 'value' in v ? plain(v.value) : v);
const palette = (file) => readNbt(fs.readFileSync(file)).blocks.map((b) => ({
  name: b.name, network: b.network_id >>> 0, props: Object.fromEntries(Object.entries(b.states).map(([k, v]) => [k, String(plain(v))])),
}));

/** Custom blocks with their state counts: the product of each property's enum length (acacia-bot src/world). */
function customStates(blockProperties, vanilla) {
  return (blockProperties ?? []).filter((b) => !vanilla.has(b.name)).flatMap((b) => {
    const list = plain(b.state.value.properties)?.value ?? [];
    const count = list.reduce((n, p) => n * plain(p.enum).value.length, 1);
    return Array.from({ length: count }, (_, i) => ({ name: b.name, props: { custom: String(i) } }));
  });
}

/** Array: old runtime id → new runtime id. A state that gained properties maps to the first state with its old ones. */
export function runtimeIdMap(oldFile, newFile, blockProperties) {
  const [was, now] = [oldFile, newFile].map((file) => {
    const states = palette(file);
    const all = states.concat(customStates(blockProperties, new Set(states.map((s) => s.name))));
    return all.map((s) => ({ ...s, hash: fnv1_64(s.name) })).sort((a, b) => (a.hash < b.hash ? -1 : a.hash > b.hash ? 1 : 0));
  });
  const byName = new Map();
  now.forEach((s, id) => (byName.get(s.name) ?? byName.set(s.name, []).get(s.name)).push([id, s.props]));
  return was.map((s) => {
    const hit = byName.get(s.name)?.find(([, props]) => Object.entries(s.props).every(([k, v]) => props[k] === v));
    if (!hit) throw new Error(`${s.name} ${JSON.stringify(s.props)}: not in the new palette`);
    return hit[0];
  });
}

/** Hashed network ids of the states whose hash changed: old → new. */
export function hashMap(oldFile, newFile) {
  const [was, now, ids] = [palette(oldFile), palette(newFile), runtimeIdMap(oldFile, newFile, [])];
  return new Map(was.map((s, id) => [s.network, now[ids[id]].network]).filter(([a, b]) => a !== b));
}

/** A full LevelChunk payload with its block palettes mapped; biomes and block entities are kept. */
export function remapChunk(payload, sections, ids) {
  const out = [];
  let at = 0;
  for (let s = 0; s < sections; s++) {
    const version = payload[at];
    if (version !== 8 && version !== 9) throw new Error(`sub-chunk version ${version}`);
    const layers = payload[at + 1], head = version === 9 ? 3 : 2;
    out.push(payload.subarray(at, at + head));
    at += head;
    for (let l = 0; l < layers; l++) {
      const start = at, bits = payload[at++] >> 1;
      let count = 1;
      if (bits) {
        at += 4 * Math.ceil(4096 / Math.floor(32 / bits));
        [count, at] = readVarint(payload, at);
        count /= 2;
      }
      out.push(payload.subarray(start, at));
      for (let i = 0; i < count; i++) {
        let id;
        [id, at] = readVarint(payload, at);
        out.push(varint(ids[id / 2] * 2));
      }
    }
  }
  out.push(payload.subarray(at));
  return Buffer.concat(out);
}
