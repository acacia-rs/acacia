//! Searches read the chunk cache where the live world has no chunk ([`WorldBlocks::with_cache`]).

use std::sync::Arc;

use acacia_world::{BlockIds, BlockRegistry, Chunk, Dimension, World};

use crate::pathfind::Terrain;
use crate::pathfind::snapshot::WorldBlocks;
use crate::world::ChunkCache;

/// A known chunk with a stone floor at y `floor` (feet at `floor + 1`).
fn floored(registry: &BlockRegistry, (cx, cz): (i32, i32), floor: i32) -> Chunk {
    let mut c = Chunk::empty(cx, cz, Dimension::from_id(0, registry.air_id()));
    c.set_air_from(0);
    let stone = registry.find("minecraft:stone", "").expect("stone");
    for (x, z) in (0..16).flat_map(|x| (0..16).map(move |z| (x, z))) {
        c.set(cx * 16 + x, floor, cz * 16 + z, 0, stone);
    }
    c
}

#[test]
fn searches_stand_in_cached_chunks_and_live_ones_win() {
    let registry = BlockRegistry::vanilla_arc();
    let dir = std::env::temp_dir().join(format!("acacia-cache-terrain-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = Arc::new(ChunkCache::open(dir.clone(), registry.clone(), 0));
    cache.save(&floored(&registry, (5, 0), 10));
    cache.save(&floored(&registry, (0, 0), 20));
    let world = World::new(registry.clone(), 0, BlockIds::Runtime);
    let live = floored(&registry, (0, 0), 30).level_chunk(&[], &|id| id);
    let (_held, _) = world.insert_level_chunk(0, 0, live.sub_chunk_count, &live.payload).expect("live chunk");

    let without = Terrain::new(WorldBlocks::new(world.clone()), &registry);
    assert!(without.spot([85, 11, 5]).is_none(), "out of view and uncached");
    let with = Terrain::new(WorldBlocks::new(world).with_cache(Some(cache)), &registry);
    assert_eq!(with.spot([85, 11, 5]).map(|s| s.feet), Some(11.0), "cached");
    assert_eq!(with.spot([5, 31, 5]).map(|s| s.feet), Some(31.0), "live");
    assert!(with.spot([5, 21, 5]).is_none(), "the cached copy of a live chunk is not read");
    let _ = std::fs::remove_dir_all(dir);
}
