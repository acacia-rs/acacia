//! Elytra autopilot (milestone M2, overworld cruise): take off, climb to a cruise height over the known terrain,
//! fly with a pitch solved by rollouts each tick, descend and land. Resupply, Mending, the Nether: docs/pathfind-plan.md "M2: elytra resupply, Mending, Nether".

mod bot;
mod cave_pilot;
mod cavern;
mod glider;
#[cfg(feature = "java")]
mod java;
mod pilot;
mod orbit;
mod restock;
pub mod sim;
mod solve;
mod spot;
mod surface;
#[cfg(test)]
mod tests;
mod tube;

pub use glider::{Glide, Glider};
pub use pilot::{FlightPilot, Order};
pub use surface::{ChunkSurface, Surface, TopCache};
#[cfg(test)]
pub(crate) use surface::HURTS;

use super::profile::MovementProfile;
use crate::XpStation;

#[derive(Debug, Clone, PartialEq)]
pub struct FlyOpts {
    pub profile: MovementProfile,
    /// Blocks kept between the feet and the highest terrain under the corridor while cruising.
    pub cruise_margin: i32,
    /// Landing spots up to this far (blocks, horizontal) from the target are taken; a little farther for one inland
    /// when all in it are on an edge (`spot::find_spot`).
    pub land_radius: i32,
    /// Rockets kept back for the landing and for climbing over terrain found late.
    pub rocket_reserve: u32,
    /// Ticks the flight may take before it gives up.
    pub max_ticks: u64,
    /// Where Mending elytras are repaired before a flight their glide time would not cover.
    pub xp_station: Option<XpStation>,
    /// Block heights (low, high) a corridor through caverns keeps within, under a roof: the flight follows a route
    /// through open air instead of cruising over the surface. [`Bot::fly_to`](crate::Bot::fly_to) sets
    /// [`NETHER_CAVERN`] in the Nether when this is `None`.
    pub cavern: Option<(i32, i32)>,
}

/// Well over the lava sea (31: live, a glide 3 blocks over it dipped in and burned) and under the bedrock roof (123).
pub const NETHER_CAVERN: (i32, i32) = (40, 120);

impl Default for FlyOpts {
    fn default() -> Self {
        Self { profile: MovementProfile::Optimal, cruise_margin: 24, land_radius: 3, rocket_reserve: 2, max_ticks: 20 * 60 * 5, xp_station: None, cavern: None }
    }
}
