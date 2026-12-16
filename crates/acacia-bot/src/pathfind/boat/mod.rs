//! Boat legs over still water (milestone M3): a surface route ([`route`]), a stop BDS's exit search puts the rider
//! on land from ([`stop`]), and a [`BoatPilot`] that paddles it with keys solved by rollouts each tick.
//! Design and decisions: research/pathfind-boats-design.md, docs/pathfind-plan.md "M3".

mod bot;
mod exit;
mod grid;
mod hull;
#[cfg(feature = "java")]
mod java;
#[cfg(all(test, feature = "java"))]
mod java_tests;
mod launch;
mod legs;
mod line;
mod paddler;
mod pilot;
mod route;
mod solve;
mod stop;
mod survey;
#[cfg(test)]
mod tests;

pub use exit::Rider;
pub use legs::BoatSource;
pub(crate) use legs::{BoatLegs, HEURISTIC_FLOOR, boat_ticks_per_block};
pub use pilot::{BoatOrder, BoatPilot};
pub use route::Route;

use acacia_physics::{BlockPos, Vec3, WorldView};

use super::goal::Goal;
use super::profile::MovementProfile;
use super::terrain::{Blocks, Terrain};
use crate::human;
use grid::WaterGrid;

#[derive(Debug, Clone, PartialEq)]
pub struct BoatOpts {
    pub profile: MovementProfile,
    /// Leave the boat at the far bank instead of breaking it and picking it up.
    pub keep_boat: bool,
    /// Ticks the paddling may take before it gives up.
    pub max_ticks: u64,
}

impl Default for BoatOpts {
    fn default() -> Self {
        Self { profile: MovementProfile::Optimal, keep_boat: false, max_ticks: 20 * 60 * 5 }
    }
}

/// A planned leg: the route, the bank padding it keeps and where the rider gets off.
#[derive(Debug, Clone, PartialEq)]
pub struct Leg {
    pub route: Route,
    pub pad: f32,
    /// Feet after the dismount at the stop; `None` on a partial route, which ends where the known water does.
    pub exit: Option<Vec3>,
    /// The rider's yaw to get off at the stop with (Java steps out that way).
    pub face: f32,
    /// The feet block the rider is to get off by.
    pub target: BlockPos,
}

/// Stops tried, best first, before the leg is given up.
const STOP_TRIES: usize = 8;

/// A leg for a boat at `from` (x, z) floating on water level `water_y` to get its `rider` off near `target` (feet
/// block). Human keeps a wider berth from banks where the water allows. With no stop known near the target yet (its
/// chunks not loaded), a partial leg towards it.
pub fn plan_leg<W: WorldView>(world: &W, from: [f32; 2], water_y: i32, target: BlockPos, rider: Rider, profile: MovementProfile) -> Option<Leg> {
    let grid = WaterGrid::new(world, water_y);
    let pads: &[f32] = match profile {
        MovementProfile::Optimal => &[0.0],
        MovementProfile::Human => &[human::BOAT_BANK_PAD, 0.0],
    };
    let stops = stop::stops(&grid, world, target, rider);
    for &pad in pads {
        for s in stops.iter().take(STOP_TRIES) {
            if let Some(route) = route::plan(&grid, from, s.at, pad).filter(|r| r.complete) {
                return Some(Leg { route, pad, exit: Some(s.feet), face: s.face, target });
            }
        }
    }
    let toward = [target[0] as f32 + 0.5, target[2] as f32 + 0.5];
    let partial = |pad| route::plan(&grid, from, toward, pad).filter(|r| !r.complete);
    pads.iter().find_map(|&pad| partial(pad).map(|route| Leg { route, pad, exit: None, face: 0.0, target }))
}

/// Blocks past the frontier a sailing-on leg aims at: its partial route ends as near that as the known water goes.
const BEYOND: i32 = 32;

/// A leg toward `goal` for a boat at `boat`: on into unloaded water while that lies nearer the goal than any bank of
/// the body (a partial leg), else to the best bank. `None` while the boat is too near the loaded edge for a partial
/// route: a bank then would be landed on for good though better ones may be about to load (live: a side bank,
/// then a swim back across).
pub(crate) fn sail_leg<B: Blocks>(t: &Terrain<B>, from: [f32; 2], water_y: i32, goal: &Goal, rider: Rider, profile: MovementProfile) -> Option<Leg> {
    let s = survey::survey_around(t, from, water_y, goal, rider.envelope())?;
    tracing::debug!(?from, cells = s.cells.len(), bank = ?s.bank.map(|b| (b.pos, b.score)), frontier = ?s.frontier.map(|f| (f.water, f.score)), "sail survey");
    if let Some(f) = s.sails_on() {
        let far = [f.water.0 + f.out.0 * BEYOND, s.y + 1, f.water.1 + f.out.1 * BEYOND];
        return plan_leg(t, from, water_y, far, rider, profile).filter(|l| !l.route.complete);
    }
    plan_leg(t, from, water_y, s.bank?.pos, rider, profile)
}

/// A leg to the best bank known now, unknown water or not: for a sailing-on boat stalled at the loaded edge.
pub(crate) fn land_leg<B: Blocks>(t: &Terrain<B>, from: [f32; 2], water_y: i32, goal: &Goal, rider: Rider, profile: MovementProfile) -> Option<Leg> {
    let bank = survey::survey_around(t, from, water_y, goal, rider.envelope())?.bank?;
    plan_leg(t, from, water_y, bank.pos, rider, profile)
}
