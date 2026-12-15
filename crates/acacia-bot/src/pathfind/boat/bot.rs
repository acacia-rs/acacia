//! [`Bot::boat_to`]: a boat leg driven live: board, paddle with a [`BoatPilot`] (re-planned while the far water is
//! still unknown), get off at the stop, break and pick up the boat, walk the rest. [`Bot::sail_toward`] is the same
//! with the landing re-picked for a goal as chunks load.

use acacia_physics::{Aabb, BlockPos, Vec3, WorldView};

use super::pilot::{BoatOrder, BoatPilot};
use super::{BoatOpts, Leg, land_leg, plan_leg, sail_leg};
use crate::human;
use crate::pathfind::profile::MovementProfile;
use crate::pathfind::terrain::{Blocks, Terrain};
use crate::pathfind::{Goal, GotoOpts};
use crate::{ActionError, Bot};

/// Ticks between re-plans while the route stops short of the target.
const REPLAN_TICKS: u64 = 20;
/// Ticks the boat's simulation may take to start after boarding.
const SEATED_TICKS: u32 = 20;
/// Ticks seated before the first paddle. BDS's paddle clock starts near boarding at an unknown tick and counts no
/// stroke fresh for its first ten ticks; a first pull after that is fresh on both sides, keeping the strokes in phase.
const SETTLE_TICKS: u32 = 12;
/// Off the boat further than this from the target, the bot walks the rest.
const WALK_REST: f32 = 1.0;
/// Horizontal gap under which a boat counts as against a bank.
const AT_BANK: f32 = 0.01;
/// Ticks walked away from the boat after getting off; its drift is ~0.001 a tick, a walk ~0.1.
const STEP_CLEAR_TICKS: u32 = 3;

/// Where the paddling ends.
enum Aim<'g> {
    /// The stop by this feet block.
    Bank(BlockPos),
    /// The bank best for the goal once no unloaded water is nearer it.
    Goal(&'g Goal),
}

impl Aim<'_> {
    fn leg<B: Blocks>(&self, t: &Terrain<B>, boat: Vec3, seat: Vec3, profile: MovementProfile) -> Option<Leg> {
        match self {
            Aim::Bank(target) => plan_leg(t, boat, *target, seat, profile),
            Aim::Goal(goal) => sail_leg(t, boat, goal, seat, profile),
        }
    }
}

impl Bot {
    /// Crosses still water by boat to `target` (feet block on the far bank; physics bots with the entity tracker): boards an empty boat
    /// in reach or places one from the hotbar, paddles, gets off by the target, and breaks and collects the boat
    /// unless `opts.keep_boat`.
    pub async fn boat_to(&mut self, target: BlockPos, opts: BoatOpts) -> Result<(), ActionError> {
        self.ride_boat(target, Aim::Bank(target), &opts).await?;
        let Some(feet) = self.backend.movement().and_then(|m| m.position()) else { return Ok(()) };
        let centre = [target[0] as f32 + 0.5, target[2] as f32 + 0.5];
        if (feet[0] - centre[0]).hypot(feet[2] - centre[1]) > WALK_REST || feet[1].floor() as i32 != target[1] {
            self.goto_with(Goal::Block(target), GotoOpts::default()).await?;
        }
        Ok(())
    }

    /// Boards toward `launch` (a water cell) and sails on toward `goal` while the water runs on into unloaded chunks
    /// nearer it than any bank, re-picking every [`REPLAN_TICKS`]; lands at the bank then best and leaves the bot
    /// there, wherever that is.
    pub async fn sail_toward(&mut self, launch: BlockPos, goal: &Goal, opts: BoatOpts) -> Result<(), ActionError> {
        self.ride_boat(launch, Aim::Goal(goal), &opts).await
    }

    /// Boards, paddles to `aim`'s stop, gets off and collects the boat unless `opts.keep_boat`.
    async fn ride_boat(&mut self, launch: BlockPos, aim: Aim<'_>, opts: &BoatOpts) -> Result<(), ActionError> {
        if self.backend.require("boats")?.movement.as_ref().is_none_or(|m| !m.is_started()) {
            return Err(ActionError::NotPossible("boating needs a physics bot (BotConfig.physics)".into()));
        }
        if !self.state.tracks_entities() {
            return Err(ActionError::NotPossible("boating needs the entity tracker (BotConfig.trackers.entities)".into()));
        }
        let boat = self.board_boat(launch).await?;
        for _ in 0..SEATED_TICKS {
            if self.boat_state().is_some() {
                break;
            }
            self.next_tick(|_, _| false).await?;
        }
        for _ in 0..SETTLE_TICKS {
            self.next_tick(|_, _| false).await?;
        }
        let paddled = self.paddle(&aim, opts).await;
        if let Some(m) = self.backend.movement_mut() {
            m.controls.stop();
        }
        paddled?;
        if opts.profile == MovementProfile::Human {
            let (lo, hi) = human::BOAT_EXIT_PAUSE;
            for _ in 0..lo + (crate::cadence::seed() % u64::from(hi - lo + 1)) as u32 {
                if self.boat_at_bank() {
                    break;
                }
                self.next_tick(|_, _| false).await?;
            }
        }
        self.dismount().await?;
        self.step_clear_of(boat).await?;
        if !opts.keep_boat {
            self.collect_boat(boat).await?;
        }
        Ok(())
    }

    /// Walks straight away from the boat just left for [`STEP_CLEAR_TICKS`]: the exit stands the player flush
    /// against it and BDS pushes the player along with the drifting empty boat, a tick early or late from run to run
    /// (`riding::adrift` follows it, but cannot know which).
    async fn step_clear_of(&mut self, boat: u64) -> Result<(), ActionError> {
        let at = self.state.entities.get(boat).map(|e| [e.position.x, e.position.z]);
        let (Some([bx, bz]), Some(m)) = (at, self.backend.movement_mut()) else { return Ok(()) };
        let Some([x, _, z]) = m.position() else { return Ok(()) };
        (m.controls.yaw, m.controls.forward) = ((bx - x).atan2(z - bz).to_degrees(), 1.0);
        for _ in 0..STEP_CLEAR_TICKS {
            self.next_tick(|_, _| false).await?;
        }
        if let Some(m) = self.backend.movement_mut() {
            m.controls.stop();
        }
        Ok(())
    }

    /// The driven boat's box within [`AT_BANK`] of a block. Pressed onto a bank face, BDS's boat centre can sit an
    /// ulp off ours (its box faces are its own), and the exit, flush beside the boat, carries that ulp into a
    /// player correction; so the Human pause ends there.
    fn boat_at_bank(&self) -> bool {
        let (Some(st), Some(world)) = (self.boat_state(), self.backend.world()) else { return false };
        let (Some(view), Some(registry)) = (world.view(), world.registry()) else { return false };
        let bb = st.bounding_box();
        let near = Aabb::new(bb.min[0] - AT_BANK, bb.min[1], bb.min[2] - AT_BANK, bb.max[0] + AT_BANK, bb.max[1], bb.max[2] + AT_BANK);
        let mut hits = Vec::new();
        Terrain::new(view, registry.as_ref()).collisions(&near, &mut hits);
        !hits.is_empty()
    }

    /// Paddles the boat the bot sits in until it rests at `aim`'s stop.
    async fn paddle(&mut self, aim: &Aim<'_>, opts: &BoatOpts) -> Result<(), ActionError> {
        let seat = self.state.riding.seat_offset.as_ref().map_or([0.0; 3], |o| [o.x, o.y, o.z]);
        let mut pilot: Option<BoatPilot> = None;
        let mut planned_at = 0;
        for tick in 0.. {
            let st = self.boat_state().ok_or_else(|| ActionError::NotPossible("not driving a boat".into()))?;
            let order = {
                let Some((world, movement)) = self.backend.physics_mut() else { return Err(ActionError::Disconnected) };
                let (Some(view), Some(registry)) = (world.view(), world.registry()) else { return Err(ActionError::Disconnected) };
                let terrain = Terrain::new(view, registry.as_ref());
                let replan = pilot.as_ref().is_none_or(|p| !p.complete() && tick - planned_at >= REPLAN_TICKS);
                if replan {
                    planned_at = tick;
                    match (aim.leg(&terrain, st.pos, seat, opts.profile), pilot.as_mut()) {
                        (Some(leg), Some(p)) => {
                            if leg.route.complete {
                                tracing::debug!(from = ?st.pos, target = ?leg.target, length = leg.route.length(), "boat leg lands");
                            }
                            p.reroute(&leg);
                        }
                        (Some(leg), None) => {
                            let Leg { route, exit, target, .. } = &leg;
                            tracing::debug!(from = ?st.pos, ?target, points = route.points.len(), length = route.length(), complete = route.complete, ?exit, "boat leg");
                            pilot = Some(BoatPilot::new(&leg, seat, opts.profile, opts.max_ticks, crate::cadence::seed()));
                        }
                        (None, None) => return Err(ActionError::NotPossible(format!("no water route from {:?}", st.pos))),
                        (None, Some(_)) => {}
                    }
                }
                let Some(p) = pilot.as_mut() else { return Err(ActionError::Disconnected) };
                match (p.tick(&st, &terrain, &mut movement.controls), aim) {
                    // Nothing new loaded ahead: land where it can rather than fail afloat.
                    (BoatOrder::Fail(why), Aim::Goal(goal)) if !p.complete() => match land_leg(&terrain, st.pos, goal, seat, opts.profile) {
                        Some(leg) => {
                            tracing::debug!(%why, from = ?st.pos, target = ?leg.target, "sailing stalled; boat leg lands");
                            p.reroute(&leg);
                            BoatOrder::Paddle
                        }
                        None => BoatOrder::Fail(why),
                    },
                    (order, _) => order,
                }
            };
            match order {
                BoatOrder::Paddle => {}
                BoatOrder::Arrived => return Ok(()),
                BoatOrder::Fail(why) => return Err(ActionError::NotPossible(why)),
            }
            self.next_tick(|_, _| false).await?;
        }
        Ok(())
    }
}
