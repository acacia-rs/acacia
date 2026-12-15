//! The persistent chunk cache (R1, docs/pathfind-plan.md "R1"): chunks leaving view are saved as their network
//! payload, per server and dimension, and read back for searches through chunks out of view. Live chunks win: a
//! search reads the cache only where the shared [`World`] has no chunk. Saves also index ores ([`indexes`]) so
//! [`ChunkCache::find`] lists them without decoding.

mod region;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use acacia_physics::BlockPos;
use acacia_world::{BlockIds, BlockRegistry, Chunk, SharedChunk, World};
use region::{ChunkPos, Region, chunk_at, local, pack, region_of, regions_round, unpack};

use super::scan::scan;

/// Whether the cache indexes a block on save (so [`ChunkCache::find`] finds it out of view): ores and ancient debris.
pub fn indexes(name: &str) -> bool {
    name.ends_with("_ore") || name == "minecraft:ancient_debris"
}

/// Decoded chunks kept for reads (oldest dropped first); a search pins the ones it reads.
const HELD: usize = 1024;
/// Saves between writes of the regions they touched.
const FLUSH_EVERY: usize = 64;

pub struct ChunkCache {
    dir: PathBuf,
    /// Regions written for another block registry are not read.
    fingerprint: u64,
    /// By runtime id: whether saves index the block ([`indexes`]).
    indexed: Vec<bool>,
    /// Where cached chunks are decoded: runtime ids, as saved.
    world: Arc<World>,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    regions: HashMap<ChunkPos, Region>,
    dirty: HashSet<ChunkPos>,
    saves: usize,
    held: HashMap<ChunkPos, Arc<SharedChunk>>,
    order: VecDeque<ChunkPos>,
}

impl ChunkCache {
    /// The cache in `dir` (one server and dimension) for chunks of `registry`'s block ids.
    pub fn open(dir: PathBuf, registry: Arc<BlockRegistry>, dimension: i32) -> Self {
        let fingerprint = registry.len() as u64;
        let indexed = (0..registry.len() as u32).map(|id| registry.get(id).is_some_and(|s| indexes(s.name))).collect();
        Self { dir, fingerprint, indexed, world: World::new(registry, dimension, BlockIds::Runtime), inner: Mutex::default() }
    }

    /// Indexed blocks ([`indexes`]) of the cached chunks within `radius` chunks of chunk `centre` that `want`s, but
    /// not in chunks `skip`s (the live ones). Reads the index only: no chunk is decoded.
    pub fn find(&self, centre: ChunkPos, radius: i32, want: &dyn Fn(u32) -> bool, skip: &dyn Fn(ChunkPos) -> bool) -> Vec<(u32, BlockPos)> {
        let near = |(x, z): ChunkPos| (x - centre.0).abs() <= radius && (z - centre.1).abs() <= radius;
        let mut inner = self.lock();
        let mut found = Vec::new();
        for r in regions_round(centre, radius) {
            for (&at, (_, hits)) in &self.region(&mut inner, r).chunks {
                let pos = chunk_at(r, at);
                if near(pos) && !skip(pos) {
                    found.extend(hits.iter().filter(|(id, _)| want(*id)));
                }
            }
        }
        found
    }

    /// Stores `chunk` as it is now, if the server has sent all its sections; writes the touched regions every
    /// [`FLUSH_EVERY`] saves. Returns whether it was stored.
    pub fn save(&self, chunk: &Chunk) -> bool {
        if !(0..chunk.section_count()).all(|i| chunk.section_known(i)) {
            return false;
        }
        let data = chunk.level_chunk(&[], &|id| id);
        let (pos, record) = ((chunk.x, chunk.z), pack(data.sub_chunk_count, &data.payload));
        let hits = scan(chunk, &|id| self.indexed.get(id as usize).copied().unwrap_or(false));
        let mut inner = self.lock();
        self.region(&mut inner, region_of(pos)).chunks.insert(local(pos), (record, hits));
        inner.dirty.insert(region_of(pos));
        inner.held.remove(&pos);
        inner.saves += 1;
        if inner.saves >= FLUSH_EVERY {
            self.flush_locked(&mut inner);
        }
        true
    }

    /// The cached chunk at (`x`, `z`), decoded.
    pub fn get(&self, x: i32, z: i32) -> Option<Arc<SharedChunk>> {
        let mut inner = self.lock();
        if let Some(c) = inner.held.get(&(x, z)) {
            return Some(c.clone());
        }
        let (record, _) = self.region(&mut inner, region_of((x, z))).chunks.get(&local((x, z)))?;
        let (count, payload) = unpack(record).inspect_err(|e| tracing::warn!(x, z, %e, "cached chunk unreadable")).ok()?;
        let (chunk, _) = self.world.insert_level_chunk(x, z, count, &payload).inspect_err(|e| tracing::warn!(x, z, %e, "cached chunk undecodable")).ok()?;
        inner.held.insert((x, z), chunk.clone());
        inner.order.push_back((x, z));
        while inner.held.len() > HELD {
            let Some(old) = inner.order.pop_front() else { break };
            inner.held.remove(&old);
        }
        Some(chunk)
    }

    /// Writes every region with unwritten saves; one that fails stays unwritten (and is logged).
    pub fn flush(&self) {
        self.flush_locked(&mut self.lock());
    }

    fn flush_locked(&self, inner: &mut Inner) {
        inner.saves = 0;
        for r in std::mem::take(&mut inner.dirty) {
            if let Err(e) = inner.regions[&r].write(&self.path(r), self.fingerprint) {
                tracing::warn!(%e, region = ?r, "chunk cache region not written");
                inner.dirty.insert(r);
            }
        }
    }

    fn region<'a>(&self, inner: &'a mut Inner, r: ChunkPos) -> &'a mut Region {
        inner.regions.entry(r).or_insert_with(|| Region::load(&self.path(r), self.fingerprint))
    }

    fn path(&self, (x, z): ChunkPos) -> PathBuf {
        self.dir.join(format!("r.{x}.{z}.bin"))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for ChunkCache {
    fn drop(&mut self) {
        self.flush();
    }
}
