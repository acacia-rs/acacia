//! Bedrock player movement simulation, ported from oomph-ac/bedsim (see README.md).
//!
//! Network-free: the world is reached through [`WorldView`]; one [`tick`] is one 50 ms client tick.

// Per-axis index loops mirror bedsim's Go source line for line.
#![allow(clippy::needless_range_loop)]

mod aabb;
mod block_effects;
mod boat;
mod body;
mod clip;
mod collide;
pub mod constants;
#[cfg(feature = "acacia-world")]
pub mod registry_world;
mod correction;
mod entities;
mod flight;
mod gear;
mod glide_wear;
mod input;
mod liquid;
mod liquid_travel;
mod math;
mod motion;
mod movement;
mod pose;
mod push_out;
mod server_moves;
mod sim;
mod sinf;
mod spin;
mod state;
mod tick_cache;
pub mod test_world;
mod vehicle;
mod world;

pub use aabb::{Aabb, INTERSECT_EPSILON};
pub use boat::{BoatState, boat_tick, wave_phases, wave_step};
pub use body::collide_box;
pub use clip::clip_collide;
pub use entities::WithEntities;
pub use flight::Flight;
pub use input::Input;
pub use math::{BlockPos, Vec3, mc_cos, mc_sin};
pub use motion::{jump_impulse, steady_glide_look};
pub use server_moves::Slide;
pub use sim::{Outcome, TickOutput, apply_current, tick, touching_water};
pub use glide_wear::GlideWear;
pub use gear::{Effects, Equipment};
pub use spin::Spin;
pub use state::PlayerState;
pub use vehicle::{HorseJump, RiderInput, horse, horse_tick};
pub use world::{BlockPhysics, Bounce, BubbleColumn, InsideMovement, Liquid, LiquidKind, Traversal, WorldView};
