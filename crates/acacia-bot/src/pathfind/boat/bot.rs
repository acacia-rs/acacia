//! [`Bot::boat_to`]: a boat leg driven live: board, paddle with a [`BoatPilot`] (re-planned while the far water is
//! still unknown), get off at the stop, break and pick up the boat, walk the rest.

use acacia_physics::{BlockPos, WorldView};

use super::exit::Rider;
use super::hull::Hull;
use super::pilot::{BoatOrder, BoatPilot};
use super::{BoatOpts, Leg, plan_leg};
use crate::human;
use crate::movement::Controls;
use crate::pathfind::profile::MovementProfile;
use crate::pathfind::terrain::Terrain;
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

impl Bot {
    /// Crosses still water by boat to `target` (feet block on the far bank; physics bots with the entity tracker): boards an empty boat
    /// in reach or places one from the hotbar, paddles, gets off by the target, and breaks and collects the boat
    /// unless `opts.keep_boat`.
    pub async fn boat_to(&mut self, target: BlockPos, opts: BoatOpts) -> Result<(), ActionError> {
        if self.backend.feet().is_none() {
            return Err(ActionError::NotPossible("boating needs a physics bot (BotConfig.physics)".into()));
        }
        if !self.state.tracks_entities() {
            return Err(ActionError::NotPossible("boating needs the entity tracker (BotConfig.trackers.entities)".into()));
        }
        let boat = self.board_boat(target).await?;
        for _ in 0..SEATED_TICKS {
            if self.driving_boat() {
                break;
            }
            self.next_tick(|_, _| false).await?;
        }
        for _ in 0..SETTLE_TICKS {
            self.next_tick(|_, _| false).await?;
        }
        let paddled = self.paddle(target, &opts).await;
        if let Some(c) = self.backend.controls_mut() {
            c.stop();
        }
        paddled?;
        if opts.profile == MovementProfile::Human {
            let (lo, hi) = human::BOAT_EXIT_PAUSE;
            for _ in 0..lo + (crate::cadence::seed() % u64::from(hi - lo + 1)) as u32 {
                self.next_tick(|_, _| false).await?;
            }
        }
        self.dismount().await?;
        if !opts.keep_boat {
            self.collect_boat(boat).await?;
        }
        let Some((feet, _)) = self.backend.feet() else { return Ok(()) };
        let centre = [target[0] as f32 + 0.5, target[2] as f32 + 0.5];
        if (feet[0] - centre[0]).hypot(feet[2] - centre[1]) > WALK_REST || feet[1].floor() as i32 != target[1] {
            self.goto_with(Goal::Block(target), GotoOpts::default()).await?;
        }
        Ok(())
    }

    fn driving_boat(&self) -> bool {
        #[cfg(feature = "java")]
        if self.java_boat().is_some() {
            return true;
        }
        self.boat_state().is_some()
    }

    /// Paddles the boat the bot sits in until it rests at a stop by `target`.
    async fn paddle(&mut self, target: BlockPos, opts: &BoatOpts) -> Result<(), ActionError> {
        let seat = self.state.riding.seat_offset.as_ref().map_or([0.0; 3], |o| [o.x, o.y, o.z]);
        #[cfg(feature = "java")]
        let rider = if self.java().is_some() { Rider::Java } else { Rider::Bedrock { seat } };
        #[cfg(not(feature = "java"))]
        let rider = Rider::Bedrock { seat };
        let mut paddler = Paddler { pilot: None, planned_at: 0, target, rider, opts: opts.clone() };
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

/// A leg's pilot, planned on the first tick and re-planned while the route stops short of the target.
pub(super) struct Paddler {
    pilot: Option<BoatPilot>,
    planned_at: u64,
    target: BlockPos,
    rider: Rider,
    opts: BoatOpts,
}

impl Paddler {
    pub(super) fn tick<V: WorldView, H: Hull<V>>(&mut self, tick: u64, st: &H, world: &V, c: &mut Controls) -> Result<BoatOrder, ActionError> {
        let (target, pos) = (self.target, st.pos());
        if self.pilot.as_ref().is_none_or(|p| !p.complete() && tick - self.planned_at >= REPLAN_TICKS) {
            self.planned_at = tick;
            let leg = plan_leg(world, [pos[0], pos[2]], st.water_y(), target, self.rider, self.opts.profile);
            match (leg, self.pilot.as_mut()) {
                (Some(leg), Some(p)) => p.reroute(&leg),
                (Some(leg), None) => {
                    let Leg { route, exit, .. } = &leg;
                    tracing::debug!(from = ?pos, points = route.points.len(), length = route.length(), complete = route.complete, ?exit, "boat leg");
                    let opts = &self.opts;
                    self.pilot = Some(BoatPilot::new(&leg, self.rider, opts.profile, opts.max_ticks, crate::cadence::seed()));
                }
                (None, None) => return Err(ActionError::NotPossible(format!("no water route from {pos:?} towards {target:?}"))),
                (None, Some(_)) => {}
            }
        }
        let Some(p) = self.pilot.as_mut() else { return Err(ActionError::Disconnected) };
        Ok(p.tick(st, world, c))
    }
}
