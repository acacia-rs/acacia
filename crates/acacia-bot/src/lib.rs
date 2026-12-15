//! High-level Bedrock bot on top of `acacia-client`: tracked game state now; physics,
//! interactions and pathfinding follow (see docs/DESIGN.md).
//!
//! Each [`Bot`] owns its state and updates it as packets arrive in [`Bot::next`], so there is no
//! locking and no background work beyond the client's own connection task.

pub mod books;
pub mod act_timing;
pub mod build;
mod bot;
mod cadence;
pub mod cancel;
mod config;
mod elytra;
pub mod events;
mod fishing;
pub mod forms;
pub mod governor;
mod human;
pub mod inbox;
mod lag;
mod mending;
pub mod interact;
pub mod items;
pub mod movement;
pub mod pathfind;
mod prediction_sync;
mod reflex;
mod respawn;
pub mod signs;
pub mod snapshot;
mod sleep;
mod riding;
mod riptide;
mod spawn;
mod subchunks;
pub mod state;
pub mod survival;
pub mod swarm;
mod wait;
pub mod workstation;
pub mod world;

pub use wait::ActionError;
pub mod text;
pub mod trace;

pub use acacia_client::{self as client, proto, ConnectError, DisconnectReason, Reason, Violation};
#[cfg(feature = "java")]
pub use acacia_java_client as java_client;
pub use bot::{Bedrock, Bot};
#[cfg(feature = "java")]
pub use bot::Java;
pub use cancel::CancelHandle;
pub use config::BotConfig;
pub use lag::Lag;
pub use mending::XpStation;
pub use events::{BotEvent, Events};
pub use inbox::{Immediate, Inbox};
pub use state::GameState;
