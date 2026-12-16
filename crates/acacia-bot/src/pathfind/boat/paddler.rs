//! A leg's pilot with its planning: planned on the first tick and re-planned while the route stops short of its aim.

use acacia_physics::BlockPos;

use super::exit::Rider;
use super::hull::Hull;
use super::pilot::{BoatOrder, BoatPilot};
use super::{BoatOpts, Leg, land_leg, plan_leg, sail_leg};
use crate::ActionError;
use crate::movement::Controls;
use crate::pathfind::Goal;
use crate::pathfind::profile::MovementProfile;
use crate::pathfind::terrain::{Blocks, Terrain};

/// Ticks between re-plans while the route stops short of the target.
const REPLAN_TICKS: u64 = 20;

/// Where the paddling ends.
pub(super) enum Aim {
    /// The stop by this feet block.
    Bank(BlockPos),
    /// The bank best for the goal once no unloaded water is nearer it.
    Goal(Goal),
}

impl Aim {
    fn leg<B: Blocks>(&self, t: &Terrain<B>, from: [f32; 2], water_y: i32, rider: Rider, profile: MovementProfile) -> Option<Leg> {
        match self {
            Aim::Bank(target) => plan_leg(t, from, water_y, *target, rider, profile),
            Aim::Goal(goal) => sail_leg(t, from, water_y, goal, rider, profile),
        }
    }
}

pub(super) struct Paddler {
    pilot: Option<BoatPilot>,
    planned_at: u64,
    aim: Aim,
    rider: Rider,
    opts: BoatOpts,
}

impl Paddler {
    pub(super) fn new(aim: Aim, rider: Rider, opts: BoatOpts) -> Self {
        Self { pilot: None, planned_at: 0, aim, rider, opts }
    }

    pub(super) fn tick<'r, B: Blocks, H: Hull<Terrain<'r, B>>>(&mut self, tick: u64, st: &H, t: &Terrain<'r, B>, c: &mut Controls) -> Result<BoatOrder, ActionError> {
        let pos = st.pos();
        let (from, y, rider, profile) = ([pos[0], pos[2]], st.water_y(), self.rider, self.opts.profile);
        if self.pilot.as_ref().is_none_or(|p| !p.complete() && tick - self.planned_at >= REPLAN_TICKS) {
            self.planned_at = tick;
            match (self.aim.leg(t, from, y, rider, profile), self.pilot.as_mut()) {
                (Some(leg), Some(p)) => {
                    if leg.route.complete {
                        tracing::debug!(from = ?pos, target = ?leg.target, length = leg.route.length(), "boat leg lands");
                    }
                    p.reroute(&leg);
                }
                (Some(leg), None) => {
                    let Leg { route, exit, target, .. } = &leg;
                    tracing::debug!(from = ?pos, ?target, points = route.points.len(), length = route.length(), complete = route.complete, ?exit, "boat leg");
                    self.pilot = Some(BoatPilot::new(&leg, rider, profile, self.opts.max_ticks, crate::cadence::seed()));
                }
                (None, None) => return Err(ActionError::NotPossible(format!("no water route from {pos:?}"))),
                (None, Some(_)) => {}
            }
        }
        let Some(p) = self.pilot.as_mut() else { return Err(ActionError::Disconnected) };
        Ok(match (p.tick(st, t, c), &self.aim) {
            // Nothing new loaded ahead: land where it can rather than fail afloat.
            (BoatOrder::Fail(why), Aim::Goal(goal)) if !p.complete() => match land_leg(t, from, y, goal, rider, profile) {
                Some(leg) => {
                    tracing::debug!(%why, from = ?pos, target = ?leg.target, "sailing stalled; boat leg lands");
                    p.reroute(&leg);
                    BoatOrder::Paddle
                }
                None => BoatOrder::Fail(why),
            },
            (order, _) => order,
        })
    }
}
