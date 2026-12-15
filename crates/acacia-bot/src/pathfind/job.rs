//! Searches off the tick: the pilot hands a [`SearchJob`] to a spawner and polls its [`Answer`] once per tick.

use std::sync::Arc;

use acacia_world::{BlockRegistry, World};
use tokio::sync::oneshot;

use super::astar::{Path, SearchOpts, search_cached};
use super::cache::RolloutCache;
use super::goal::Goal;
use super::rollout::PlanSim;
use super::snapshot::WorldBlocks;
use super::terrain::{Blocks, Terrain};
use crate::world::ChunkCache;

/// A search's result, once it is done.
pub type Answer = oneshot::Receiver<Path>;

/// Starts a search somewhere off the tick.
pub type Spawn<'a, S> = &'a mut dyn FnMut(SearchJob<S>) -> Answer;

pub struct SearchJob<S> {
    /// The simulation searched from (live, or synthesized at a path's end).
    pub from: S,
    pub goal: Goal,
    pub opts: SearchOpts,
    /// Macro-move results shared by every search of one goto, running ones included.
    pub cache: Arc<RolloutCache>,
}

impl<S> SearchJob<S> {
    pub fn run<B: Blocks>(&self, t: &Terrain<B>) -> Path
    where
        S: PlanSim<B>,
    {
        search_cached(t, &self.from, &self.goal, &self.opts, &self.cache)
    }

    /// Runs on tokio's blocking pool against `world` as it is while it runs, and `cache` where it has no chunk.
    pub fn spawn_blocking(self, (world, cache): (Arc<World>, Option<Arc<ChunkCache>>), registry: Arc<BlockRegistry>) -> Answer
    where
        S: PlanSim<WorldBlocks>,
    {
        let (tx, rx) = oneshot::channel();
        tokio::task::spawn_blocking(move || {
            // The receiver is gone when the goto was dropped or re-planned meanwhile.
            let terrain = Terrain::new(WorldBlocks::new(world).with_cache(cache), &registry).with_hazards(self.opts.hazards.clone());
            let _ = tx.send(self.run(&terrain));
        });
        rx
    }
}

/// An answer already known (inline searches, tests).
pub fn answered(path: Path) -> Answer {
    let (tx, rx) = oneshot::channel();
    let _ = tx.send(path);
    rx
}
