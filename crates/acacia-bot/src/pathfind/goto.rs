//! Async execution: plan, follow, re-plan on trouble (azalea `execute/`). The logic is [`Pilot`]'s; this adds
//! the server side: world changes done by the bot's actions, and waiting for the next tick.

use std::sync::Arc;

use acacia_physics::BlockPos;
use acacia_world::{BlockRegistry, ChunkView};

use super::execute;
use super::goal::Goal;
use super::hazard::{self, Body, Hazards};
use super::work::Step;
use super::kit::DEFAULT_SCAFFOLD;
use super::pilot::Pilot;
use super::terrain::Terrain;
use super::{Follower, SearchOpts};
use crate::movement::{Live, Movement, Sim};
use crate::state::GameState;
use crate::{ActionError, Bot};

#[derive(Debug, Clone)]
pub struct GotoOpts {
    /// Search settings; its `kit` is refilled from the inventory before every search.
    pub search: SearchOpts,
    /// Re-plans after getting stuck, knocked off the path, finding no path or failing a dig, place
    /// or door before giving up. Continuing from the end of a partial path and re-planning after
    /// a teleport or a block change are free.
    pub max_replans: u32,
    /// How close to the final node's centre (horizontally, blocks) counts as arrived.
    pub tolerance: f32,
    /// Item identifiers of the throwaway blocks bridging and pillaring may use, in preference order.
    pub scaffold: Vec<acacia_world::neutral::Item>,
    /// Run straight at nodes further on over flat ground instead of the path's 8-direction staircase.
    pub shortcuts: bool,
    /// Seeds the followers' aim jitter (`Human`); random when `None`.
    pub seed: Option<u64>,
    /// Give up after this many ticks without coming a block closer to the goal; `None` never.
    pub give_up_ticks: Option<u32>,
    /// A goal already met at the start is still driven to: to within `tolerance` of the feet cell's centre.
    pub settle: bool,
}

impl Default for GotoOpts {
    fn default() -> Self {
        Self { search: SearchOpts::default(), max_replans: 10, tolerance: 0.25, scaffold: DEFAULT_SCAFFOLD.to_vec(), shortcuts: true, seed: None, give_up_ticks: Some(600), settle: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavStatus {
    Searching,
    Moving,
    /// Digging, placing or opening a door for the next move.
    Working,
    Arrived,
}

/// Step-wise [`Bot::goto`]: call [`Navigator::tick`] until it returns `Arrived`, reading progress
/// in between. Dropping it mid-way leaves the controls set; call [`Bot::stop_pathing`].
pub struct Navigator {
    pilot: Pilot,
}

impl Navigator {
    pub fn new(goal: Goal, opts: GotoOpts) -> Self {
        Self { pilot: Pilot::new(goal, opts) }
    }

    /// Macro moves that diverged live (each re-planned without stopping).
    pub fn divergences(&self) -> u32 {
        self.pilot.divergences()
    }

    pub fn goal(&self) -> &Goal {
        self.pilot.goal()
    }

    /// Re-plans counted against [`GotoOpts::max_replans`].
    pub fn replans(&self) -> u32 {
        self.pilot.replans()
    }

    /// Path nodes still ahead (0 while searching).
    pub fn remaining(&self) -> usize {
        self.pilot.follower().map_or(0, Follower::remaining)
    }

    /// The current path leads towards the goal but not to it.
    pub fn is_partial(&self) -> bool {
        self.pilot.is_partial()
    }

    pub fn follower(&self) -> Option<&Follower> {
        self.pilot.follower()
    }

    /// The navigator's core, for its counters (searches, segment joins).
    pub fn pilot(&self) -> &Pilot {
        &self.pilot
    }

    /// Sets the controls for one tick and lets it pass (except on arrival). Controls are stopped
    /// on arrival and on error.
    pub async fn tick(&mut self, bot: &mut Bot) -> Result<NavStatus, ActionError> {
        let status = match self.poll(bot).await {
            Ok(s) => s,
            Err(e) => {
                bot.stop_pathing();
                return Err(e);
            }
        };
        if status == NavStatus::Arrived {
            bot.stop_pathing();
        } else {
            bot.next_tick(|_, _| false).await?;
        }
        Ok(status)
    }

    async fn poll(&mut self, bot: &mut Bot) -> Result<NavStatus, ActionError> {
        step(&mut self.pilot, bot).await.0
    }
}

/// A block a path's work broke, with its identifier.
pub(super) type Dug = (BlockPos, String);

/// What a path's work changed this tick, failed or not.
#[derive(Default)]
pub(super) struct Worked {
    pub dug: Vec<Dug>,
    /// Cells it placed a block into.
    pub placed: Vec<BlockPos>,
}

/// The pilot's field this tick from the entities around the bot ([`Pilot::perceive`]).
fn perceive(pilot: &mut Pilot, state: &GameState, movement: &Movement, view: &ChunkView, registry: &BlockRegistry) -> Option<Arc<Hazards>> {
    let st = movement.state()?;
    let threats = hazard::Threats::near(&state.entities, st.pos, hazard::FIELD_RADIUS);
    let blocks = Terrain::new(view, registry);
    let sees = |a, b| hazard::clear_line(&blocks, a, b);
    let eye = [st.pos[0], st.pos[1] + <Movement as Live>::Sim::envelope().eye_height, st.pos[2]];
    pilot.perceive(threats, &hazard::View { eye, yaw: st.yaw, health: state.player.health, sees: &sees })
}

/// [`perceive`] for a pilot not driven this tick (one that holds at its goal still notices a threat leave).
pub(super) fn sense(pilot: &mut Pilot, bot: &Bot) {
    let Some((world, movement)) = bot.backend.physics() else { return };
    if let (Some(view), Some(registry)) = (world.view(), world.registry()) {
        perceive(pilot, &bot.state, movement, view, registry.as_ref());
    }
}

/// After the steering: aims at a chaser closing in and attacks it when due ([`Pilot::strike`]).
fn strike_back(pilot: &mut Pilot, bot: &mut Bot) {
    #[cfg(feature = "java")]
    if bot.java().is_some() {
        return super::java_goto::strike_back(pilot, bot);
    }
    let Some((world, movement)) = bot.backend.physics() else { return };
    let (Some(view), Some(registry), Some(st)) = (world.view(), world.registry(), movement.state()) else { return };
    let mut controls = movement.controls;
    let id = {
        let blocks = Terrain::new(view, registry.as_ref());
        let sees = |a, b| hazard::clear_line(&blocks, a, b);
        let body = Body { eye: bot.eye_position(), feet: st.pos, vel: st.vel, me: bot.state.player.unique_entity_id, tick: bot.state.entities.now(), sees: &sees };
        pilot.strike(&body, &mut controls)
    };
    strike(bot, controls, id);
}

/// Applies the striker's aim and clicks its target, if it chose one.
pub(super) fn strike(bot: &mut Bot, controls: crate::movement::Controls, id: Option<u64>) {
    if let Some(c) = bot.backend.controls_mut() {
        *c = controls;
    }
    if let Some(id) = id {
        if let Err(e) = bot.click_entity_aimed(id, true) {
            tracing::debug!(%e, id, "strike refused");
        }
    }
}

/// Steers for this tick from the edition's world and movement; `None` while they are not known yet.
fn drive(pilot: &mut Pilot, bot: &mut Bot, mut opts: SearchOpts) -> Result<Option<NavStatus>, ActionError> {
    #[cfg(feature = "java")]
    if bot.java().is_some() {
        return super::java_goto::drive(pilot, bot, opts).map(Some);
    }
    if opts.boats {
        opts.boat_source = bot.boat_source();
    }
    let Some((world, movement)) = bot.backend.physics_mut() else { return Ok(None) };
    let (Some(view), Some(registry)) = (world.view(), world.registry()) else { return Ok(None) };
    opts.hazards = perceive(pilot, &bot.state, movement, view, registry.as_ref());
    let terrain = Terrain::new(view, registry.as_ref()).with_hazards(opts.hazards.clone());
    let (snapshot, reg) = ((view.world().clone(), world.cache().cloned()), registry.clone());
    pilot.drive(&terrain, movement, opts, &mut |job| job.spawn_blocking(snapshot.clone(), reg.clone())).map(Some)
}

/// Drives `pilot` for one tick (without letting it pass) and does any work due; also returns what the work changed.
pub(super) async fn step(pilot: &mut Pilot, bot: &mut Bot) -> (Result<NavStatus, ActionError>, Worked) {
    if !bot.backend.moves() {
        return (Err(ActionError::NotPossible("pathfinding needs a physics bot (BotConfig.physics)".into())), Worked::default());
    }
    let s = &pilot.opts().search;
    let kit = (s.allow_dig || s.allow_bridge || s.allow_water_drops).then(|| bot.path_kit(&pilot.opts().scaffold));
    let opts = pilot.search_opts(kit, bot.state.player.hunger);
    let status = match drive(pilot, bot, opts) {
        Ok(Some(s)) => s,
        Ok(None) => return (Ok(NavStatus::Searching), Worked::default()),
        Err(e) => return (Err(e), Worked::default()),
    };
    strike_back(pilot, bot);
    let Some(node) = pilot.pending_work().filter(|_| status == NavStatus::Working) else { return (Ok(status), Worked::default()) };
    let solid = |bot: &Bot, p: BlockPos| bot.block_at(p).is_some_and(|(_, s)| !s.is_air() && !s.is_liquid());
    let name = |bot: &Bot, p: BlockPos| bot.block_at(p).filter(|(_, s)| !s.is_air() && !s.is_liquid()).map(|(_, s)| s.name.to_string());
    let breaks: Vec<_> = node.work.steps().filter_map(|s| if let Step::Break(p) = s { Some(p) } else { None }).collect();
    let places: Vec<_> = node.work.steps().filter_map(|s| if let Step::Place { against, face } = s { Some(face.adjacent(against)) } else { None }).collect();
    let before: Vec<_> = breaks.into_iter().filter_map(|p| Some((p, name(bot, p)?))).collect();
    let empty: Vec<_> = places.into_iter().filter(|p| !solid(bot, *p)).collect();
    let goal = pilot.goal().clone();
    let done = execute::perform(bot, &node, &goal, &pilot.opts().scaffold, pilot.opts().search.profile).await;
    let dug = before.into_iter().filter(|(p, _)| !solid(bot, *p)).collect();
    let worked = Worked { dug, placed: empty.into_iter().filter(|p| solid(bot, *p)).collect() };
    let status = match done {
        Ok(()) if node.work.steps().any(|s| s == Step::SailOn) => Ok(status).inspect(|_| pilot.work_moved_off()),
        Ok(()) => Ok(status).inspect(|_| pilot.work_done()),
        Err(ActionError::Disconnected) => Err(ActionError::Disconnected),
        Err(e) => {
            tracing::debug!(%e, ?node, "path work failed; re-planning");
            pilot.work_failed(e.to_string()).map(|()| status)
        }
    };
    (status, worked)
}
