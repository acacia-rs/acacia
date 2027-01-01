//! Blocks a path will have placed by the time it reaches a node, shown to what is planned from there: a leap off
//! the end of a bridge runs over blocks the world does not hold yet.

use acacia_physics::BlockPos;

use super::palette::Palette;
use super::terrain::{Blocks, Terrain};

/// The cells a path placed blocks in, and a block of the world one was placed against.
pub(crate) type Built = (Vec<BlockPos>, BlockPos);

impl<B: Blocks, P: Palette + ?Sized> Terrain<'_, B, P> {
    /// Runs `f` with `built`'s cells reading as the block they were placed against does (a full block, as a
    /// scaffold block is). Not reentrant.
    pub(crate) fn with_placed<R>(&self, built: Option<&Built>, f: impl FnOnce() -> R) -> R {
        let Some((cells, like)) = built else { return f() };
        let c = self.cell(*like);
        self.set_placed(cells.iter().map(|&p| (p, (c.block, c.liquid))).collect());
        let r = f();
        self.set_placed(Vec::new());
        r
    }

    pub(super) fn placed_ids(&self, p: BlockPos) -> Option<(u32, u32)> {
        self.placed.borrow().iter().find(|(q, _)| *q == p).map(|&(_, ids)| ids)
    }

    /// Swaps the placed cells, dropping what was memoized of the old and the new ones (and the spots over them).
    fn set_placed(&self, placed: Vec<(BlockPos, (u32, u32))>) {
        let old = self.placed.replace(placed);
        let mut spots = self.spots.borrow_mut();
        for ([x, y, z], _) in old.iter().chain(self.placed.borrow().iter()).copied() {
            self.cells.forget([x, y, z]);
            (-2..=2).for_each(|dy| _ = spots.remove(&[x, y + dy, z]));
        }
    }
}
