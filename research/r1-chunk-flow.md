# R1 recon: how chunks reach the planner (2026-11-05)

Paths under `crates/` unless marked.

- Intake: `acacia-bot/src/world/mod.rs` `WorldTracker::apply`.
  - LevelChunk is handled by `level_chunk` and has three modes: request, blob cache, and payload.
  - Every sub-chunk, from any mode, ends in `insert_section`, which calls `view.insert_sub_chunk(x, y, z, &section)` with the plain section bytes before decode. That is the cache's capture point.
  - The client blob cache is on by default (`bot.rs`, `MemoryBlobStore` per connection).
- Unloads have no packet of their own. They come from `NetworkChunkPublisherUpdate` → `view.retain_within`, from the nearby/idle `follow`, and from `enter_dimension`, which replaces the `ChunkView`.
- acacia-world:
  - `World` (one per dimension) maps chunk positions to `Weak<SharedChunk>`, so a chunk is freed when no view holds it.
  - `ChunkView` (one per bot) holds strong refs.
  - `SharedChunk` skips decoding an identical payload (`payload_hash`).
  - `World::subscribe` emits `ChunkChange`.
- Sharing: `SharedWorlds` (`acacia-bot/src/world/mod.rs`) maps (server, dim) to `Weak<World>`, and the swarm supervisor injects it into every `BotConfig`.
- Planner:
  - `pathfind/terrain.rs` `Blocks::ids` returns `None` when a chunk isn't loaded, and `Terrain::classify` turns that into a solid `UNLOADED` cell that no spot or support may use.
  - Searches read the shared `World` through `pathfind/snapshot.rs` `WorldBlocks`, which is the place for a cache fallback.
  - A path that reads an unloaded cell is never marked unreachable (`astar.rs`). Partial paths back off (`pilot/guard.rs`).
- C1: plan-ahead and splice are in `pathfind/pilot/ahead.rs` and `follow/mod.rs` `splice`. `pilot/mod.rs` `still_valid` polls the next `LOOKAHEAD` standing nodes' spots each tick and replans on a change.
- Disk: `acacia-anvil` `Region` is Java `.mca` (compressed per-chunk slots, zlib/lz4). acacia-bot already depends on flate2.
