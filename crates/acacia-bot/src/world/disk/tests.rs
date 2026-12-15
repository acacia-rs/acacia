use std::path::PathBuf;

use acacia_world::{BlockRegistry, Chunk, Dimension};

use super::ChunkCache;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("acacia-chunk-cache-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// A known (all-air) chunk with a stone column at local (3, 5) from y -64 to `top`.
fn chunk(registry: &BlockRegistry, (x, z): (i32, i32), top: i32) -> Chunk {
    let mut c = Chunk::empty(x, z, Dimension::from_id(0, registry.air_id()));
    c.set_air_from(0);
    let stone = registry.find("minecraft:stone", "").expect("stone");
    (-64..=top).for_each(|y| c.set(x * 16 + 3, y, z * 16 + 5, 0, stone));
    c
}

#[test]
fn chunks_survive_a_restart() {
    let (dir, registry) = (scratch("restart"), BlockRegistry::vanilla_arc());
    let stone = registry.find("minecraft:stone", "").expect("stone");
    {
        let cache = ChunkCache::open(dir.clone(), registry.clone(), 0);
        for pos in [(0, 0), (-1, 40), (31, -33)] {
            assert!(cache.save(&chunk(&registry, pos, 70)));
        }
    }
    let cache = ChunkCache::open(dir.clone(), registry.clone(), 0);
    for (x, z) in [(0, 0), (-1, 40), (31, -33)] {
        let c = cache.get(x, z).expect("cached");
        let c = c.read();
        assert_eq!(c.block(x * 16 + 3, 70, z * 16 + 5), stone, "({x}, {z})");
        assert_eq!(c.block(x * 16 + 3, 71, z * 16 + 5), registry.air_id(), "({x}, {z})");
        assert_eq!(c.block(x * 16 + 4, 0, z * 16 + 5), registry.air_id(), "({x}, {z})");
    }
    assert!(cache.get(1, 0).is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_resaved_chunk_reads_back_new() {
    let (dir, registry) = (scratch("resave"), BlockRegistry::vanilla_arc());
    let cache = ChunkCache::open(dir.clone(), registry.clone(), 0);
    cache.save(&chunk(&registry, (2, 2), 10));
    assert_ne!(cache.get(2, 2).expect("cached").read().block(35, 10, 37), registry.air_id());
    cache.save(&chunk(&registry, (2, 2), 5));
    assert_eq!(cache.get(2, 2).expect("cached").read().block(35, 10, 37), registry.air_id());
    drop(cache);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ores_are_found_out_of_view_after_a_restart() {
    let (dir, registry) = (scratch("ores"), BlockRegistry::vanilla_arc());
    let iron = registry.find("minecraft:iron_ore", "").expect("iron ore");
    let stone = registry.find("minecraft:stone", "").expect("stone");
    let mut c = chunk(&registry, (-3, 7), 20);
    c.set(-3 * 16 + 9, -20, 7 * 16 + 2, 0, iron);
    ChunkCache::open(dir.clone(), registry.clone(), 0).save(&c);
    ChunkCache::open(dir.clone(), registry.clone(), 0).save(&chunk(&registry, (40, 0), 20));

    let cache = ChunkCache::open(dir.clone(), registry.clone(), 0);
    let ores = |centre, radius, skip: &dyn Fn((i32, i32)) -> bool| cache.find(centre, radius, &|id| id == iron, skip);
    assert_eq!(ores((0, 0), 8, &|_| false), vec![(iron, [-39, -20, 114])]);
    assert!(ores((0, 0), 6, &|_| false).is_empty(), "out of the radius");
    assert!(ores((0, 0), 8, &|p| p == (-3, 7)).is_empty(), "a live chunk is scanned live instead");
    assert!(cache.find((0, 0), 64, &|id| id == stone, &|_| false).is_empty(), "stone is not indexed");
    drop(cache);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn chunks_with_unsent_sections_are_not_saved() {
    let (dir, registry) = (scratch("partial"), BlockRegistry::vanilla_arc());
    let cache = ChunkCache::open(dir.clone(), registry.clone(), 0);
    let mut c = Chunk::empty(0, 0, Dimension::from_id(0, registry.air_id()));
    c.set_air_from(10);
    assert!(!cache.save(&c));
    assert!(cache.get(0, 0).is_none());
    drop(cache);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn regions_of_another_registry_are_ignored() {
    let (dir, registry) = (scratch("registry"), BlockRegistry::vanilla_arc());
    ChunkCache::open(dir.clone(), registry.clone(), 0).save(&chunk(&registry, (0, 0), 0));
    let mut cache = ChunkCache::open(dir.clone(), registry, 0);
    cache.fingerprint += 1;
    assert!(cache.get(0, 0).is_none());
    drop(cache);
    let _ = std::fs::remove_dir_all(dir);
}
