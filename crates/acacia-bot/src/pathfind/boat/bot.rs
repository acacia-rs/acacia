//! [`Bot::boat_to`]: a boat leg driven live: board, paddle with a [`BoatPilot`](super::BoatPilot) (re-planned while
//! the far water is still unknown), get off at the stop, break and pick up the boat, walk the rest.
//! [`Bot::sail_toward`] is the same with the landing re-picked for a goal as chunks load.

use acacia_physics::{Aabb, BlockPos, WorldView};

use super::BoatOpts;
use super::exit::Rider;
use super::paddler::{Aim, Paddler};
use super::pilot::BoatOrder;
use crate::human;
use crate::pathfind::profile::MovementProfile;
use crate::pathfind::terrain::Terrain;
use crate::pathfind::{Goal, GotoOpts};
use crate::{ActionError, Bot};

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

impl Bot {
    /// Crosses still water by boat to `target` (feet block on the far bank; physics bots with the entity tracker): boards an empty boat
    /// in reach or places one from the hotbar, paddles, gets off by the target, and breaks and collects the boat
    /// unless `opts.keep_boat`.
    pub async fn boat_to(&mut self, target: BlockPos, opts: BoatOpts) -> Result<(), ActionError> {
        self.ride_boat(target, Aim::Bank(target), &opts).await?;
        let Some((feet, _)) = self.backend.feet() else { return Ok(()) };
        let centre = [target[0] as f32 + 0.5, target[2] as f32 + 0.5];
        if (feet[0] - centre[0]).hypot(feet[2] - centre[1]) > WALK_REST || feet[1].floor() as i32 != target[1] {
            self.goto_with(Goal::Block(target), GotoOpts::default()).await?;
        }
        Ok(())
    }

    /// Boards toward `launch` (a water cell) and sails on toward `goal` while the water runs on into unloaded chunks
    /// nearer it than any bank, re-picking as it goes; lands at the bank then best and leaves the bot there, wherever
    /// that is.
    pub async fn sail_toward(&mut self, launch: BlockPos, goal: &Goal, opts: BoatOpts) -> Result<(), ActionError> {
        self.ride_boat(launch, Aim::Goal(goal.clone()), &opts).await
    }

    /// Boards, paddles to `aim`'s stop, gets off and collects the boat unless `opts.keep_boat`.
    async fn ride_boat(&mut self, launch: BlockPos, aim: Aim, opts: &BoatOpts) -> Result<(), ActionError> {
        if self.backend.feet().is_none() {
            return Err(ActionError::NotPossible("boating needs a physics bot (BotConfig.physics)".into()));
        }
        if !self.state.tracks_entities() {
            return Err(ActionError::NotPossible("boating needs the entity tracker (BotConfig.trackers.entities)".into()));
        }
        let boat = self.board_boat(launch).await?;
        for _ in 0..SEATED_TICKS {
            if self.driving_boat() {
                break;
            }
            self.next_tick(|_, _| false).await?;
        }
        for _ in 0..SETTLE_TICKS {
            self.next_tick(|_, _| false).await?;
        }
        let paddled = self.paddle(aim, opts).await;
        if let Some(c) = self.backend.controls_mut() {
            c.stop();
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

    /// Walks straight away from the boat just left for [`STEP_CLEAR_TICKS`] (Bedrock): the exit stands the player
    /// flush against it and BDS pushes the player along with the drifting empty boat, a tick early or late from run
    /// to run (`riding::adrift` follows it, but cannot know which).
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

    /// The driven Bedrock boat's box within [`AT_BANK`] of a block. Pressed onto a bank face, BDS's boat centre can
    /// sit an ulp off ours (its box faces are its own), and the exit, flush beside the boat, carries that ulp into a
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

    fn driving_boat(&self) -> bool {
        #[cfg(feature = "java")]
        if self.java_boat().is_some() {
            return true;
        }
        self.boat_state().is_some()
    }

    /// Paddles the boat the bot sits in until it rests at `aim`'s stop.
    async fn paddle(&mut self, aim: Aim, opts: &BoatOpts) -> Result<(), ActionError> {
        let seat = self.state.riding.seat_offset.as_ref().map_or([0.0; 3], |o| [o.x, o.y, o.z]);
        #[cfg(feature = "java")]
        let rider = if self.java().is_some() { Rider::Java } else { Rider::Bedrock { seat } };
        #[cfg(not(feature = "java"))]
        let rider = Rider::Bedrock { seat };
        let mut paddler = Paddler::new(aim, rider, opts.clone());
        for tick in 0.. {
            #[cfg(feature = "java")]
            let java = self.java_paddle(&mut paddler, tick);
            #[cfg(not(feature = "java"))]
            let java: Option<Result<BoatOrder, ActionError>> = None;
            let order = match java {
                Some(order) => order?,
                None => {
                    let st = self.boat_state().ok_or_else(|| ActionError::NotPossible("not driving a boat".into()))?;
                    let Some((world, movement)) = self.backend.physics_mut() else { return Err(ActionError::Disconnected) };
                    let (Some(view), Some(registry)) = (world.view(), world.registry()) else { return Err(ActionError::Disconnected) };
                    paddler.tick(tick, &st, &Terrain::new(view, registry.as_ref()), &mut movement.controls)?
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
