//! Checking the next macro move while the one before it runs: predicted as planned from where the running move is
//! predicted to end, else solved again from there over the following ticks' spare rollout budget. A chain of narrow
//! leaps then starts each one on a controller that lands from where the bot really arrives, not from the planned
//! momentum (quantized, and a classic or re-solved move before arrives elsewhere).

use acacia_physics::{BlockPos, Vec3};

use super::follow_macro::{ARRIVAL_SLOP, MAX_TICKS, arrival_off, predict};
use super::mac::Macro;
use super::retry::retry_yaws;
use super::rollout::{Kept, Spend};
use super::solve::Solver;
use crate::movement::{Controls, Sim, SimWorld, StepIn};

pub(super) struct Ahead {
    /// The path index of the move checked.
    index: usize,
    /// Where it starts: the predicted end of the move before.
    from: Kept,
    planned: Macro,
    /// (takeoff yaw, air aim) pairs of a re-solve still to try, in order ([`retry_yaws`]).
    yaws: Vec<(f32, bool)>,
    checked: bool,
    found: Option<Macro>,
}

impl Ahead {
    pub fn new<S: Sim>(index: usize, planned: Macro, from: &S) -> Self {
        // The first pair is the plan's own, which the check runs.
        let yaws = match planned {
            Macro::Leap(l) => retry_yaws(&l).concat().split_off(1),
            Macro::Run(_) | Macro::Shortcut(_) => Vec::new(),
        };
        Self { index, from: Kept::new(from.clone()), planned, yaws, checked: false, found: None }
    }

    /// It checks the move of `index` from `from`.
    pub fn starts<S: Sim>(&self, index: usize, from: &S) -> bool {
        self.index == index && self.from.get::<S>().is_some_and(|f| f.body() == from.body())
    }

    /// The controller found to land the move of `index`, if this checked it.
    pub fn found_for(self, index: usize) -> Option<Macro> {
        self.found.filter(|_| self.index == index)
    }

    /// Goes on checking within `spend`: the plan first, then a leap's other takeoff yaws, one at a time, arriving near
    /// velocity `want`.
    pub fn step<S: StepIn<W>, W: SimWorld + ?Sized>(&mut self, want: Option<Vec3>, w: &W, held: Controls, spend: &mut Spend) {
        if self.found.is_some() {
            return;
        }
        let Some(from) = self.from.get::<S>() else { return };
        if !self.checked {
            if !spend.affords(u64::from(MAX_TICKS)) {
                return;
            }
            self.checked = true;
            if predict(self.planned, from, held, w, spend).is_some_and(|p| arrival_off(&p.1, want) <= ARRIVAL_SLOP) {
                self.found = Some(self.planned);
                return;
            }
        }
        let Macro::Leap(l) = self.planned else { return };
        let avoid = |p: BlockPos| w.hazard(p);
        let mut s = Solver::new(w, &avoid, &|_| false, l.aim.profile, false, held);
        s.budget = spend.left();
        while let Some(&yaw) = self.yaws.first() {
            let a = s.retry(&l, from, &[yaw], want);
            // Cut short by the budget: this yaw again on the next tick.
            if a.is_none() && s.starved {
                break;
            }
            self.yaws.remove(0);
            if let Some(a) = a {
                self.found = Some(Macro::Leap(a.ctl));
                break;
            }
        }
        spend.charge(&s);
    }
}
