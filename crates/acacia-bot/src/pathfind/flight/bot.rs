//! [`Bot::fly_to`]: a [`FlightPilot`] driven live, with the elytra and rocket actions it orders.

use acacia_physics::BlockPos;

use super::pilot::{FlightPilot, Order};
use super::surface::{ChunkSurface, TopCache};
use super::{FlyOpts, NETHER_CAVERN};
use crate::pathfind::terrain::Terrain;
use crate::pathfind::{Goal, GotoOpts, MovementProfile};
use crate::state::Inventory;
use crate::{ActionError, Bot, XpStation};

pub(super) const FIREWORK: &str = "minecraft:firework_rocket";
/// The Nether's dimension id.
const NETHER: i32 = 1;
/// Landed further than this from the spot, the bot walks the rest.
const WALK_REST: f32 = 1.0;
/// Down further than this from the target (blocks, horizontal), a flight takes off again rather than walk, at most
/// `MAX_RETAKEOFFS` times.
const TOUCHDOWN_SHORT: f32 = 16.0;
const MAX_RETAKEOFFS: u32 = 3;
/// Glide seconds left on the worn elytra at which a fresher one is put on mid-flight ([`Bot::swap_elytra`]).
const SWAP_AT: i32 = 5;
/// With no fresher elytra: glide seconds left at which the flight lands short.
const LAND_AT: i32 = 12;
/// How far ahead (blocks) a short landing is put; nearer the target the flight just goes on.
const LAND_AHEAD: f32 = 96.0;
/// Blocks a second a rocket cruise covers, low (live 2026-11-05: 1,000 blocks in 29 glide seconds).
const CRUISE_SPEED: f32 = 30.0;

/// How a flight leg ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leg {
    Arrived,
    /// Landed short: the elytra is wearing out with no spare.
    ElytraSpent,
    /// Landed short to restock rockets.
    Restock,
    /// Touched down short of the target unplanned (a cavern floor, a ledge by the spot): flown again from there.
    Touchdown,
}

impl Bot {
    /// Flies to `target` by elytra (worn, or put on from the inventory) and lands within `opts.land_radius` of it,
    /// on the top surface of the column (physics bots only). Rockets are used from the hotbar. Bedrock only: when
    /// they run down to `opts.rocket_reserve`, the bot lands and restocks from the inventory or a carried shulker box
    /// or ender chest; elytras are swapped and mended; the Nether is flown as a cavern.
    pub async fn fly_to(&mut self, target: BlockPos, mut opts: FlyOpts) -> Result<(), ActionError> {
        if self.backend.feet().is_none() {
            return Err(ActionError::NotPossible("flying needs a physics bot (BotConfig.physics)".into()));
        }
        if opts.cavern.is_none() && self.backend.bedrock().is_some() && self.state.player.dimension == NETHER {
            opts.cavern = Some(NETHER_CAVERN);
        }
        if let Some(station) = &opts.xp_station {
            self.mend_for(target, station).await?;
        }
        self.equip_elytra().await?;
        let mut retakeoffs = 0;
        loop {
            match self.fly_leg(target, opts.clone()).await? {
                Leg::Arrived => return Ok(()),
                Leg::Touchdown => {
                    retakeoffs += 1;
                    if retakeoffs > MAX_RETAKEOFFS {
                        return Err(ActionError::NotPossible(format!("touched down short {MAX_RETAKEOFFS} times")));
                    }
                }
                Leg::ElytraSpent => return self.goto_with(Goal::XZ(target[0], target[2]), GotoOpts::default()).await,
                Leg::Restock => {
                    let rockets = self.restock_rockets(opts.profile == MovementProfile::Human).await?;
                    tracing::info!(rockets, "rockets restocked");
                    if rockets <= opts.rocket_reserve {
                        return Err(ActionError::NotPossible(format!("restocked only {rockets} rockets")));
                    }
                }
            }
        }
    }

    async fn fly_leg(&mut self, target: BlockPos, opts: FlyOpts) -> Result<Leg, ActionError> {
        if self.hotbar_rockets() > 0 {
            self.hold_fireworks().await?;
        }
        let reserve = opts.rocket_reserve;
        tracing::debug!(rockets = self.hotbar_rockets(), gliding = self.is_gliding(), worn = ?self.elytra_left(), "flight leg");
        let mut pilot = FlightPilot::new(target, opts, crate::cadence::seed());
        let mut cache = TopCache::default();
        let mut short = None;
        let dimension = self.state.player.dimension;
        loop {
            // A death (lava, a wall hit too fast) drops the elytra and may respawn in another dimension.
            if !self.wears_elytra() || self.state.player.dimension != dimension {
                self.stop_pathing();
                return Err(ActionError::NotPossible("the flight ended without an elytra worn (a death?)".into()));
            }
            if short.is_none() {
                short = self.land_short(&mut pilot, target, reserve).await?;
            }
            let rockets = self.hotbar_rockets();
            // A late hotbar update (after mending, a restock) can put the rockets out of hand: a pause to take them
            // costs nothing on the ground and the takeoff rocket in the air.
            let rocket = self.state.items.id(FIREWORK);
            if rockets > 0 && self.backend.movement().is_some_and(|m| m.on_ground()) && Some(self.state.inventory.held().network_id) != rocket {
                tracing::debug!(held = self.state.inventory.held().network_id, "rockets out of hand on the ground");
                self.hold_fireworks().await?;
            }
            #[cfg(feature = "java")]
            let java = self.java_flight_order(&mut pilot, rockets);
            #[cfg(not(feature = "java"))]
            let java = None;
            let order = if let Some(order) = java {
                order
            } else {
                let Some((world, movement)) = self.backend.physics_mut() else { return Err(ActionError::Disconnected) };
                match (world.view(), world.registry(), movement.fork()) {
                    (Some(view), Some(registry), Some(fork)) => {
                        let terrain = Terrain::new(view, registry.as_ref());
                        let mut surface = ChunkSurface { view, registry: registry.as_ref(), cache: &mut cache };
                        pilot.tick(&fork, &terrain, &mut surface, rockets, &mut movement.controls)
                    }
                    _ => Order::Fly,
                }
            };
            match order {
                Order::Fly => {}
                // The pilot sees a glide that did not open and retries or gives up.
                Order::Open => match self.start_gliding().await {
                    Err(ActionError::Disconnected) => return Err(ActionError::Disconnected),
                    other => tracing::debug!(result = ?other, "elytra open"),
                },
                Order::Rocket => self.boost_with_firework().await?,
                Order::Landed => break,
                Order::Fail(why) => {
                    self.stop_pathing();
                    return Err(ActionError::NotPossible(why));
                }
            }
            self.next_tick(|_, _| false).await?;
        }
        self.stop_pathing();
        if let Some(leg) = short {
            return Ok(leg);
        }
        let Some((feet, _)) = self.backend.feet() else { return Ok(Leg::Arrived) };
        let off = (target[0] as f32 + 0.5 - feet[0]).hypot(target[2] as f32 + 0.5 - feet[2]);
        if off > TOUCHDOWN_SHORT {
            tracing::info!(?feet, off, "touched down short");
            return Ok(Leg::Touchdown);
        }
        let Some(spot) = pilot.spot() else { return Ok(Leg::Arrived) };
        if (spot[0] - feet[0]).hypot(spot[2] - feet[2]) > WALK_REST {
            let cell = spot.map(|v| v.floor() as i32);
            self.goto_with(Goal::Block(cell), GotoOpts::default()).await?;
        }
        Ok(Leg::Arrived)
    }

    /// Puts on a fresher elytra when the worn one nears its end. Lands short of `target` (retargets the pilot
    /// [`LAND_AHEAD`] on) when the elytra wears out with no spare, or the hotbar's rockets are down to `reserve`
    /// with more to restock from.
    async fn land_short(&mut self, pilot: &mut FlightPilot, target: BlockPos, reserve: u32) -> Result<Option<Leg>, ActionError> {
        let Some(feet) = self.backend.movement().and_then(|m| m.position()) else { return Ok(None) };
        let left = self.elytra_left();
        if left.is_some_and(|l| l <= SWAP_AT) && self.swap_elytra(SWAP_AT).await? {
            tracing::info!(?left, now = ?self.elytra_left(), "elytra swapped");
        }
        let (dx, dz) = (target[0] as f32 + 0.5 - feet[0], target[2] as f32 + 0.5 - feet[2]);
        let d = dx.hypot(dz);
        if d <= LAND_AHEAD {
            return Ok(None);
        }
        let spent = self.elytra_left().is_some_and(|l| l <= LAND_AT) && self.spare_elytra(SWAP_AT).is_none();
        let leg = if spent {
            Leg::ElytraSpent
        } else if self.hotbar_rockets() <= reserve && self.can_restock() {
            Leg::Restock
        } else {
            return Ok(None);
        };
        let k = LAND_AHEAD / d;
        let short = [(feet[0] + dx * k).floor() as i32, target[1], (feet[2] + dz * k).floor() as i32];
        tracing::info!(?leg, ?left, rockets = self.hotbar_rockets(), ?short, "landing short");
        pilot.retarget(short);
        Ok(Some(leg))
    }

    /// Mends the carried elytras at `station` first when their glide time would not cover the flight to `target`.
    async fn mend_for(&mut self, target: BlockPos, station: &XpStation) -> Result<(), ActionError> {
        let Some(feet) = self.backend.movement().and_then(|m| m.position()) else { return Ok(()) };
        let trip = (target[0] as f32 + 0.5 - feet[0]).hypot(target[2] as f32 + 0.5 - feet[2]);
        let need = (trip / CRUISE_SPEED).ceil() as i32 + LAND_AT;
        let budget = self.glide_budget();
        if budget >= need || self.elytras_to_mend() == 0 {
            return Ok(());
        }
        tracing::info!(budget, need, "mending elytras before the flight");
        self.mend_elytras(station).await.map(drop)
    }

    pub(super) fn hotbar_rockets(&self) -> u32 {
        let Some(id) = self.state.items.id(FIREWORK) else { return 0 };
        let hotbar = self.state.inventory.main.iter().take(usize::from(Inventory::HOTBAR_SLOTS));
        hotbar.filter(|s| s.network_id == id && !s.is_empty()).map(|s| u32::from(s.count)).sum()
    }
}
