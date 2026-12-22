//! The two bisections a leap solve leans on: the earliest takeoff that reaches the target, and the coast that
//! lands a leap that went long.

use acacia_physics::BlockPos;

use super::control::centre;
use super::leap::{JumpAt, LeapCtl};
use super::solve::{Attempt, MAX_COAST, MAX_TAKEOFF, Solved, Solver};

/// Last tick the hopping of a run-up is started on: a hop's length in ticks, so every landing place is tried.
pub(super) const HOP_PHASES: u8 = 12;
/// Walked ticks that shift the stride by a whole sprinted step (0.065 blocks each).
pub(super) const MAX_WALKS: u8 = 4;
use crate::movement::{Sim, StepIn};

impl<W: ?Sized> Solver<'_, W> {
    /// The earliest takeoff tick whose jump is not short of the target, `None` if even the jump at the edge
    /// is. A later takeoff has more run-up nearer the gap, so it flies farther: bisection finds it.
    /// Also returns that takeoff's attempt when the bisection ran it.
    pub(super) fn first_reaching<S: StepIn<W>>(&mut self, start: &S, ctl: LeapCtl) -> Option<(u8, Option<Attempt<S>>)> {
        let reaches = |this: &mut Self, jump: JumpAt| {
            let mut c = ctl;
            c.jump = jump;
            let a = this.attempt(start, c);
            let reached = a.clean || !short(start, &a);
            (a, reached)
        };
        let (edge, reached) = reaches(self, JumpAt::Edge);
        // No edge ahead (a wall or a long run-up): try every takeoff.
        let Some(edge) = edge.takeoff else { return Some((0, None)) };
        if !reached {
            return None;
        }
        let (mut lo, mut hi, mut at_hi) = (0, edge.min(u16::from(MAX_TAKEOFF)) as u8, None);
        while lo < hi {
            let mid = (lo + hi) / 2;
            match reaches(self, JumpAt::Tick(mid)) {
                (a, false) if a.takeoff.is_some() => lo = mid + 1,
                (a, _) => (hi, at_hi) = (mid, Some(a)),
            }
        }
        Some((lo, at_hi))
    }

    /// The leap jumping at the edge with its stride adjusted ([`LeapCtl::walks`]): a sprinted step covers 0.28 blocks,
    /// and a gap at the limit of a jump is cleared only from the last 0.1 before the edge.
    pub(super) fn strided<S: StepIn<W>>(&mut self, start: &S, mut ctl: LeapCtl) -> Option<Solved> {
        ctl.jump = JumpAt::Edge;
        (1..=MAX_WALKS).find_map(|walks| {
            ctl.walks = walks;
            let a = self.attempt(start, ctl);
            a.clean.then(|| self.judge(start, a)).flatten()
        })
    }

    /// The fastest leap that sprint-jumps along its run-up ([`LeapCtl::hops`]), over the tick the hopping starts on:
    /// that sets where the last landing before the gap falls, and only one near the edge crosses.
    pub(super) fn hopped<S: StepIn<W>>(&mut self, start: &S, mut ctl: LeapCtl) -> Option<Solved> {
        let mut best: Option<Solved> = None;
        for k in 0..=HOP_PHASES {
            (ctl.jump, ctl.hops) = (JumpAt::Never, Some(k));
            let a = self.attempt(start, ctl);
            let hops = a.bodies.windows(2).filter(|w| w[0].on_ground && !w[1].on_ground).count();
            // One jump is a plain leap, which the takeoff search covers.
            if let Some(s) = (a.clean && hops > 1).then(|| self.judge(start, a)).flatten() {
                if best.as_ref().is_none_or(|b| s.ticks < b.ticks) {
                    best = Some(s);
                }
            }
        }
        best
    }

    /// `a` if it landed, else the coast that lands it when it went long (binary search: a later coast
    /// flies farther). `Err(true)`: it fell short.
    pub(super) fn land<S: StepIn<W>>(&mut self, start: &S, a: Attempt<S>) -> Result<Attempt<S>, bool> {
        if a.clean {
            return Ok(a);
        }
        let ctl = a.ctl;
        let short = |b: &Attempt<S>| short(start, b);
        if short(&a) {
            return Err(true);
        }
        let (mut lo, mut hi) = (0, i32::from(MAX_COAST));
        while lo <= hi {
            let mid = (lo + hi) / 2;
            let mut c = ctl;
            c.coast = Some(mid as u8);
            let b = self.attempt(start, c);
            if b.clean {
                return Ok(b);
            }
            if short(&b) { lo = mid + 1 } else { hi = mid - 1 }
        }
        Err(false)
    }
}

/// The attempt came down over half a block short of its target's centre, along the line from `start`.
fn short<S: Sim>(start: &S, a: &Attempt<S>) -> bool {
    let pos = start.body().pos;
    let from = [pos[0], pos[2]];
    let end = a.last();
    along(from, a.ctl.target, [end.pos[0], end.pos[2]]) < along(from, a.ctl.target, centre(a.ctl.target)) - 0.5
}

/// How far along the line from `from` to `target`'s centre `at` lies (blocks).
fn along(from: [f32; 2], target: BlockPos, at: [f32; 2]) -> f32 {
    let [tx, tz] = centre(target);
    let (sx, sz) = (tx - from[0], tz - from[1]);
    ((at[0] - from[0]) * sx + (at[1] - from[1]) * sz) / sx.hypot(sz).max(1e-3)
}
