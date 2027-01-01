/**
 * GeyserMC/mappings `bedrock_mappings` re-indexed from Geyser's Java version to ours. Geyser numbers them by its own
 * version's state ids (`theirReport` is that version's data report), so ours are joined by name and the properties
 * our version has.
 */
export function joinMappings(report, theirReport, mappings) {
  const key = (name, s) => `${name}|${JSON.stringify(Object.entries(s.properties ?? {}).filter(([k]) => report[name]?.properties?.[k]).sort())}`;
  const theirs = new Map();
  let count = 0;
  for (const [name, b] of Object.entries(theirReport)) {
    for (const s of b.states) { theirs.set(key(name, s), s.id); count++; }
  }
  if (count !== mappings.length) throw new Error(`${count} states in Geyser's Java report, ${mappings.length} mapped`);
  const ours = [];
  for (const [name, b] of Object.entries(report)) {
    for (const s of b.states) {
      const id = theirs.get(key(name, s));
      if (id === undefined) throw new Error(`${key(name, s)}: not in Geyser's Java version`);
      ours[s.id] = mappings[id];
    }
  }
  return ours;
}
