// What one bump changed in the packets: here 2193 (1.26.52) → 2259 (1.26.7x). Rewrite `UPGRADES` for the next one.

const refs = (t, out) => {
  if (typeof t === 'string') out.add(t);
  else if (t && typeof t === 'object') Object.values(t).forEach((v) => refs(v, out));
  return out;
};

/** Packets whose definition, or a type it uses, differs between the two schemas. */
export function affectedPackets(was, now) {
  const changed = (name, seen) => {
    if (seen.has(name) || !(name in was)) return false;
    seen.add(name);
    return JSON.stringify(was[name]) !== JSON.stringify(now[name]) || [...refs(was[name], new Set())].some((r) => changed(r, seen));
  };
  return new Set(Object.keys(was).filter((n) => n.startsWith('packet_') && changed(n, new Set())).map((n) => n.slice('packet_'.length)));
}

/** Fields the new version adds get the value a server sends when it doesn't use them. */
const UPGRADES = {
  start_game: (p) => { p.editor_level_migration_version = 'legacy'; },
  level_chunk: (p) => { p.client_biome_update = false; },
  network_settings: (p) => { p.sctp_recovery_profile = 'default'; },
  resource_pack_stack: (p) => { p.editor_pack_types = p.has_editor_packs ? 1 : 0; },
  animate: (p) => { p.hand = 'main_hand'; },
  text: (p) => { addDeep(p, 'queue', false); },
  player_list: (p) => {
    for (const r of p.records.records ?? p.records) r.play_fab_id = r.skin_data?.play_fab_id ?? '';
  },
  player_auth_input: (p) => {
    if (p.transaction) addHand(p.transaction);
  },
  inventory_transaction: (p) => { addHand(p.transaction); },
};

function addHand(transaction) {
  const data = transaction.transaction_data ?? transaction.data;
  if (data && typeof data === 'object') data.hand = 'main_hand';
}

function addDeep(p, key, value) {
  p[key] = value;
  for (const v of Object.values(p)) if (v && typeof v === 'object' && !Buffer.isBuffer(v) && !Array.isArray(v)) v[key] = value;
}

/** Fills in `params` of an affected packet; those with only renumbered enums or new optional fields need nothing. */
export function upgrade(name, params) {
  UPGRADES[name]?.(params);
}
