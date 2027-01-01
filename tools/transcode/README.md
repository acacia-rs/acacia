# transcode

Rewrites recorded test data for a new protocol version, so a bump keeps the sessions measured against an older BDS:
`acacia-testserver/fixtures/*.script`, `acacia-bot/tests/traces/*.btrc.gz`, `acacia-world/tests/fixtures/*/*.bin`.

```sh
git show origin/master:tools/codegen/data/protocol.json > old.json
BP_DIR=<dir with bedrock-protocol in node_modules> node tools/transcode/transcode.mjs \
  old.json tools/codegen/data/protocol.json block_palette.<old>.nbt block_palette.<new>.nbt <files...>
```

- Packets whose definition didn't change are copied. The others are parsed with the old schema, which must re-encode
  them byte for byte, filled in by `upgrade.mjs` and written with the new schema. Nothing is written unless every file converts.
- For each bump, rewrite `UPGRADES` in `upgrade.mjs` from the schema diff.
- Runtime ids in `LevelChunk`s are remapped for servers that don't hash them (Geyser). Hashed ids (BDS) of
  states that gained a property are mapped in block updates, not in sub-chunks or a script's cached blobs.
- The values stay those of the recorded server: this checks our decoding and physics, not the new server's behaviour.
