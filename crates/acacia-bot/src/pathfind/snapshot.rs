use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use acacia_physics::BlockPos;
use acacia_world::{SharedChunk, World};

use super::terrain::Blocks;
use crate::world::ChunkCache;

type Pinned = HashMap<(i32, i32), Option<Arc<SharedChunk>>>;

/// Blocks read straight from a shared [`World`], owning what it needs so a search can run on a
/// blocking thread while the bot keeps ticking. Chunks are pinned on first use, and each read
/// takes only that chunk's lock, briefly. Where the world has no chunk, the chunk cache's copy (if
/// any) is read: searches plan through chunks out of view as last seen.
pub struct WorldBlocks {
    world: Arc<World>,
    cache: Option<Arc<ChunkCache>>,
    chunks: RefCell<Pinned>,
}

impl WorldBlocks {
    pub fn new(world: Arc<World>) -> Self {
        Self { world, cache: None, chunks: RefCell::default() }
    }

    pub fn with_cache(self, cache: Option<Arc<ChunkCache>>) -> Self {
        Self { cache, ..self }
    }
}

impl Blocks for WorldBlocks {
    fn ids(&self, [x, y, z]: BlockPos) -> Option<(u32, u32)> {
        let key = (x >> 4, z >> 4);
        let mut chunks = self.chunks.borrow_mut();
        let cached = || self.cache.as_ref().and_then(|c| c.get(key.0, key.1));
        let chunk = chunks.entry(key).or_insert_with(|| self.world.get(key.0, key.1).or_else(cached)).as_ref()?;
        super::terrain::known_ids(&chunk.read(), [x, y, z])
    }
}
