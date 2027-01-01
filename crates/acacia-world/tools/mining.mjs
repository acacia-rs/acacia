// Block-breaking data from minecraft-data bedrock blocks.json (hardness, material, harvestTools).
// Keep MATERIAL, TOOL_KIND and the tier order in sync with src/registry/mining.rs.

export const MATERIAL = {
  DEFAULT: 0, PICKAXE: 1, SHOVEL: 2, AXE: 3, HOE: 4, LEAVES: 5, PLANT: 6, GOURD: 7, VINE: 8,
  COBWEB: 9, WOOL: 10, SWORD_INSTANT: 11,
};
const TOOL_KIND = { SWORD: 0, SHOVEL: 1, PICKAXE: 2, AXE: 3, HOE: 4, SHEARS: 5 };
const TIER_LEVEL = { wooden: 0, golden: 0, copper: 1, stone: 1, iron: 2, diamond: 3, netherite: 4 };
const GOURDS = new Set(['pumpkin', 'carved_pumpkin', 'lit_pumpkin', 'melon_block']);

function material(m, name) {
  if (m === undefined || m === 'default') return MATERIAL.DEFAULT;
  if (m.startsWith('incorrect_for_') || m === 'mineable/pickaxe') return MATERIAL.PICKAXE;
  if (m === 'mineable/shovel') return MATERIAL.SHOVEL;
  if (m === 'mineable/axe') return MATERIAL.AXE;
  if (m === 'mineable/hoe' || m === 'sword_efficient;mineable/hoe') return MATERIAL.HOE;
  if (m.startsWith('leaves;')) return MATERIAL.LEAVES;
  if (m === 'sword_efficient;mineable/axe') return GOURDS.has(name) ? MATERIAL.GOURD : MATERIAL.PLANT;
  if (m.startsWith('vine_or_glow_lichen;')) return MATERIAL.VINE;
  if (m === 'coweb') return MATERIAL.COBWEB;
  if (m === 'wool') return MATERIAL.WOOL;
  if (m.startsWith('sword_instantly_mines')) return MATERIAL.SWORD_INSTANT;
  throw new Error(`unknown minecraft-data material ${m}`);
}

/** [kinds bitmask (0 = anything harvests), minimum harvest level]; `tools` is keyed by item id. */
function harvest(tools, itemNames) {
  const ids = Object.keys(tools ?? {}).map(Number);
  if (!ids.length) return [0, 0];
  let kinds = 0;
  let level = 255;
  for (const id of ids) {
    const name = itemNames.get(id) ?? '';
    const [tier, kind] = name === 'shears' ? ['wooden', 'shears'] : name.split('_');
    const bit = TOOL_KIND[kind?.toUpperCase()];
    if (bit === undefined || TIER_LEVEL[tier] === undefined) throw new Error(`unknown harvest tool ${id} ${name}`);
    kinds |= 1 << bit;
    level = Math.min(level, TIER_LEVEL[tier]);
  }
  return [kinds, level];
}

/** name (without namespace) -> [hardness, material, harvest kinds, min level]; NaN hardness = unknown. */
export function miningTable(mcBlocks, mcItems) {
  const itemNames = new Map(mcItems.map((i) => [i.id, i.name]));
  const byName = new Map();
  for (const b of mcBlocks) byName.set(b.name, [b.hardness ?? NaN, material(b.material, b.name), ...harvest(b.harvestTools, itemNames)]);
  return byName;
}

export const UNKNOWN_MINING = [NaN, MATERIAL.DEFAULT, 0, 0];
