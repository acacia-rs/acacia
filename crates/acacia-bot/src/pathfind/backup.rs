//! A leap off a run-up the bot first backs up for: from a standstill at an edge, where it stopped to place a block.

use acacia_physics::BlockPos;

use super::leap::{JumpAt, LeapCtl};
use super::profile::Aim;
use super::solve::{AIM_SEED, Solved, Solver};
use crate::movement::StepIn;

/// Ticks walked backwards, fewest first: about one, two and three blocks.
pub(super) const BACKS: [u8; 3] = [8, 13, 18];

impl<W: ?Sized> Solver<'_, W> {
    /// The leap from standing at `start` to `target` off the shortest backed-up run that lands it, jumping at the edge.
    pub fn backed<S: StepIn<W>>(&mut self, start: &S, target: BlockPos, feet: f32, wet: bool) -> Option<Solved> {
        BACKS.iter().find_map(|&back| {
            let mut ctl = LeapCtl::new(target, feet, JumpAt::Edge, None, Aim::new(self.profile, AIM_SEED));
            (ctl.wet, ctl.back) = (wet, back);
            let a = self.attempt(start, ctl);
            let a = self.land(start, a).ok()?;
            self.judge(start, a)
        })
    }
}
