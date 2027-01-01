// Rewrites recorded test data (packet captures, fake-server scripts, movement traces) from one protocol version's
// wire format to the next. Usage and the steps for a bump: README.md.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { createRequire } from 'node:module';
import { affectedPackets, upgrade } from './upgrade.mjs';
import { hashMap, remapChunk, runtimeIdMap } from './palette.mjs';
import { mapScript, mapTrace, readVarint, varint } from './formats.mjs';

const require = createRequire(path.join(process.env.BP_DIR ?? process.cwd(), 'noop.js'));
const { ProtoDefCompiler } = require('protodef').Compiler;
const { Serializer, FullPacketParser } = require('protodef');

const [oldFile, newFile, oldPalette, newPalette, ...files] = process.argv.slice(2);
if (!files.length) throw new Error('usage: transcode.mjs <old protocol.json> <new protocol.json> <old palette.nbt> <new palette.nbt> <files...>');

const load = (file) => {
  const { types } = JSON.parse(fs.readFileSync(file, 'utf8'));
  const compiler = new ProtoDefCompiler();
  compiler.addTypesToCompile(types);
  compiler.addTypes(require('bedrock-protocol/src/datatypes/compiler-minecraft'));
  const proto = compiler.compileProtoDefSync();
  return { types, ser: new Serializer(proto, 'mcpe_packet'), de: new FullPacketParser(proto, 'mcpe_packet') };
};
const [was, now] = [load(oldFile), load(newFile)];
const names = was.types.mcpe_packet[1].find((f) => f.name === 'name').type[1].mappings;
const affected = affectedPackets(was.types, now.types);
const hashes = hashMap(oldPalette, newPalette);
const counts = new Map();

/** The packet `id`'s body in the new format. `ids` maps the chunk's runtime ids, for servers that don't hash them. */
function convert(id, body, ids) {
  const name = names[id];
  const updates = name === 'update_block' || name === 'update_subchunk_blocks';
  if (!affected.has(name) && !updates) return body;
  const packet = Buffer.concat([varint(id), body]);
  const { params } = was.de.parsePacketBuffer(packet).data;
  if (!was.ser.createPacketBuffer({ name, params }).equals(packet)) throw new Error(`${name}: the old schema doesn't re-encode it exactly`);
  upgrade(name, params);
  if (updates) rehash(params);
  if (ids && name === 'level_chunk') params.payload = remapChunk(params.payload, params.sub_chunk_count, ids);
  const out = now.ser.createPacketBuffer({ name, params });
  counts.set(name, (counts.get(name) ?? 0) + 1);
  return out.subarray(readVarint(out, 0)[1]);
}

/** Hashed ids of states that gained a property, in block updates. */
function rehash(params) {
  if ('block_runtime_id' in params) params.block_runtime_id = hashes.get(params.block_runtime_id) ?? params.block_runtime_id;
  for (const b of [...params.blocks ?? [], ...params.extra ?? []]) b.runtime_id = hashes.get(b.runtime_id) ?? b.runtime_id;
}

/** A capture directory's packets share its StartGame's id space. */
const idMaps = new Map();
function idsFor(dir) {
  if (!idMaps.has(dir)) {
    const raw = fs.readFileSync(path.join(dir, 'start_game.bin'));
    const [header, at] = readVarint(raw, 0);
    const start = was.de.parsePacketBuffer(Buffer.concat([varint(header & 0x3ff), raw.subarray(at)])).data.params;
    idMaps.set(dir, start.block_network_ids_are_hashes ? null : runtimeIdMap(oldPalette, newPalette, start.block_properties));
  }
  return idMaps.get(dir);
}

const outputs = files.map((file) => {
  const data = fs.readFileSync(file);
  if (file.endsWith('.script')) return [file, zlib.deflateRawSync(mapScript(zlib.inflateRawSync(data), convert), { level: 9 })];
  if (file.endsWith('.btrc.gz')) return [file, zlib.gzipSync(mapTrace(zlib.gunzipSync(data), convert), { level: 9 })];
  const [header, at] = readVarint(data, 0);
  return [file, () => Buffer.concat([data.subarray(0, at), convert(header & 0x3ff, data.subarray(at), idsFor(path.dirname(file)))])];
}).map(([file, out]) => [file, typeof out === 'function' ? out() : out]);
// Written only once every file converted: a second run over new-format files fails instead of corrupting them.
for (const [file, out] of outputs) fs.writeFileSync(file, out);
console.log(`${outputs.length} files; rewritten: ${[...counts].map(([n, c]) => `${n} ${c}`).join(', ')}`);
