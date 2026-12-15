//! Getting into a boat at the launch bank (an empty one in reach, else one placed from the hotbar) and, at the far
//! bank, breaking it and picking the item up.

use std::time::Duration;

use acacia_client::proto::types::Vec3f;
use acacia_physics::{BlockPos, Vec3, WorldView};

use super::BoatSource;
use super::grid::WaterGrid;
use crate::human::{BOAT_PUNCH, HOTBAR_SWITCH};
use crate::interact::Face;
use crate::pathfind::Terrain;
use crate::pathfind::{Goal, GotoOpts};
use crate::state::{ITEM_KIND, Inventory};
use crate::{ActionError, Bot};

const BOAT_KINDS: &[&str] = &["minecraft:boat", "minecraft:chest_boat"];
/// A found boat further than this from the eye is not reached for.
const FIND_REACH: f32 = 3.0;
/// Water cells this far out (blocks, horizontal) are tried for a placement.
const PLACE_REACH: i32 = 3;
/// Centre offset (blocks, x or z) at which a boat's box (1.4 wide) clears the bot's (0.6), with a margin.
const PLAYER_CLEAR: f32 = 1.1;
/// How long the server has to show a placed boat, or a broken one's drop.
const SHOW_TIMEOUT: Duration = Duration::from_secs(2);
/// Ticks a placed boat must hold its height for to count as at rest (the server can hold back a boat's first moves
/// for a few ticks), and the most waited for that.
#[cfg(feature = "java")]
const REST_TICKS: u32 = 10;
#[cfg(feature = "java")]
const REST_MAX_TICKS: u32 = 60;
/// Blocks (horizontal) from the launch cell's centre the bot places from on Java: the next bank cell.
#[cfg(feature = "java")]
const LAUNCH_STAND: f32 = 2.2;
/// A drifting boat is boarded before it leaves `ENTITY_REACH` (2.8, to its hitbox).
#[cfg(feature = "java")]
const REST_REACH: f32 = 2.75;
/// Hits before a boat that will not break is left.
const MAX_HITS: u32 = 12;
/// Walks to a drop (it drifts on water) and the wait after each for the boat to be back in the inventory.
const PICKUP_TRIES: u32 = 4;
const PICKUP_WAIT: Duration = Duration::from_secs(1);

impl Bot {
    /// Boards a boat for a leg towards `toward` and returns its runtime id: the nearest empty boat within reach,
    /// else one placed from the hotbar on the water beside the bot.
    pub(super) async fn board_boat(&mut self, toward: BlockPos) -> Result<u64, ActionError> {
        if let Some(id) = self.boat_in_reach() {
            match self.mount(id).await {
                Ok(_) => return Ok(id),
                Err(e) => tracing::debug!(error = %e, "found boat refused; placing one"),
            }
        }
        let Some(slot) = self.hotbar_boat() else {
            let seen: Vec<_> = self.state.entities.iter().map(|e| (e.kind.clone(), e.feet())).collect();
            tracing::debug!(?seen, eye = ?self.eye_position(), "no boat to board");
            return Err(ActionError::NotPossible("no boat in reach or in the hotbar".into()));
        };
        if usize::from(self.state.inventory.selected_hotbar_slot) != slot {
            self.select_hotbar(slot as u8)?;
            let delay = self.human.between(HOTBAR_SWITCH);
            self.pause(delay).await?;
        }
        let water = self.launch_water(toward).ok_or_else(|| ActionError::NotPossible("no open water beside the bot to launch a boat on".into()))?;
        #[cfg(feature = "java")]
        if self.java().is_some() {
            self.step_up_to(water).await;
        }
        let before: Vec<u64> = self.boats().map(|(id, _)| id).collect();
        self.place_boat(water).await?;
        let near = Vec3f { x: water[0] as f32 + 0.5, y: water[1] as f32 + 1.0, z: water[2] as f32 + 0.5 };
        let placed = move |bot: &Bot, _: &_| bot.boats().find(|(id, e)| !before.contains(id) && e.distance_sq(&near) < 9.0).map(|(id, _)| id);
        let id = match self.wait_until(SHOW_TIMEOUT, placed).await {
            Err(ActionError::Timeout) => {
                let seen: Vec<_> = self.boats().map(|(id, e)| (id, e.feet())).collect();
                tracing::debug!(?water, ?seen, held = ?self.state.inventory.held(), "no placed boat");
                return Err(ActionError::Rejected(format!("no boat appeared on the water at {water:?}")));
            }
            other => other?,
        };
        #[cfg(feature = "java")]
        if self.java().is_some() {
            self.wait_for_rest(id).await?;
        }
        self.mount(id).await?;
        Ok(id)
    }

    /// Walks up to the bank by launch cell `water` when it is far: a Java boat sinks as it settles, out of reach from
    /// where a boat placed from two blocks back was.
    #[cfg(feature = "java")]
    async fn step_up_to(&mut self, water: BlockPos) {
        let Some((feet, _)) = self.backend.feet() else { return };
        if (water[0] as f32 + 0.5 - feet[0]).hypot(water[2] as f32 + 0.5 - feet[2]) <= LAUNCH_STAND {
            return;
        }
        let spot = [water[0], water[1] + 1, water[2]];
        if let Err(e) = self.goto_with(Goal::Near(spot, LAUNCH_STAND), GotoOpts::default()).await {
            tracing::debug!(error = %e, ?spot, "stepping up to the launch water");
        }
    }

    /// Waits for boat `id` to stop moving, or to drift to the edge of reach: Grim predicts the first ticks of a boat
    /// boarded while it still drops onto the water from a stale state, and flags them.
    #[cfg(feature = "java")]
    async fn wait_for_rest(&mut self, id: u64) -> Result<(), ActionError> {
        let (mut last, mut still) = (None, 0);
        for _ in 0..REST_MAX_TICKS {
            let (Some(boat), Some(distance)) = (self.state.entities.get(id), self.entity_distance(id)) else { break };
            if distance > REST_REACH {
                break;
            }
            let y = boat.position.y;
            still =if last.is_some_and(|a: f32| (a - y).abs() < 1e-3) { still + 1 } else { 0 };
            if still >= REST_TICKS {
                break;
            }
            last = Some(y);
            self.next_tick(|_, _| false).await?;
        }
        Ok(())
    }

    /// After getting off: hits the boat until it breaks, then walks to what it dropped until a boat is back in the
    /// inventory.
    pub(super) async fn collect_boat(&mut self, id: u64) -> Result<(), ActionError> {
        let before: Vec<u64> = self.drops().collect();
        let held = self.boats_held();
        for _ in 0..MAX_HITS {
            if self.state.entities.get(id).is_none() {
                break;
            }
            self.attack(id).await?;
            let gap = self.human.between(BOAT_PUNCH);
            self.pause(gap).await?;
        }
        if self.state.entities.get(id).is_some() {
            return Err(ActionError::Rejected(format!("the boat did not break after {MAX_HITS} hits")));
        }
        let dropped = move |bot: &Bot, _: &_| bot.drops().find(|d| !before.contains(d));
        let drop = match self.wait_until(SHOW_TIMEOUT, dropped).await {
            Err(ActionError::Timeout) => {
                let items: Vec<_> = self.state.entities.iter().filter(|e| e.kind == ITEM_KIND).map(|e| (e.runtime_id, e.feet())).collect();
                tracing::debug!(?items, "no boat drop");
                return Err(ActionError::Rejected("the broken boat dropped nothing in sight".into()));
            }
            other => other?,
        };
        let back = move |bot: &Bot, _: &_| (bot.boats_held() > held).then_some(());
        for _ in 0..PICKUP_TRIES {
            let Some(f) = self.state.entities.get(drop).map(|e| e.feet()) else { break };
            tracing::debug!(drop, feet = ?f, bot = ?self.backend.movement().and_then(|m| m.position()), "walking to the boat's drop");
            if let Err(e) = self.goto_with(Goal::Near([f.x.floor() as i32, f.y.floor() as i32, f.z.floor() as i32], 1.0), GotoOpts::default()).await {
                tracing::debug!(error = %e, "walk to the boat's drop");
            }
            if self.wait_until(PICKUP_WAIT, back).await.is_ok() {
                return Ok(());
            }
        }
        // The slot update can trail the pickup.
        if self.wait_until(PICKUP_WAIT, back).await.is_ok() {
            return Ok(());
        }
        let left = self.state.entities.get(drop).map(|e| e.feet());
        tracing::debug!(drop, ?left, bot = ?self.backend.movement().and_then(|m| m.position()), "boat drop not picked up");
        Err(ActionError::Rejected(format!("the boat's drop was not picked up (left at {left:?})")))
    }

    /// What a boat leg could board now: a carried boat, and the empty boats in sight. Nothing without the entity
    /// tracker, which `boat_to` needs.
    pub(crate) fn boat_source(&self) -> BoatSource {
        if !self.state.tracks_entities() {
            return BoatSource::default();
        }
        let riders: Vec<i64> = self.state.riding.vehicle.iter().map(|v| v.unique_id).collect();
        let seen = self.boats().filter(|(_, e)| !riders.contains(&e.unique_id)).map(|(_, e)| [e.position.x, e.position.y, e.position.z]).collect();
        BoatSource { carried: self.hotbar_boat().is_some(), seen }
    }

    /// Boat items in the inventory.
    fn boats_held(&self) -> u32 {
        self.state.inventory.iter().filter(|(.., s)| self.is_boat(s)).map(|(.., s)| u32::from(s.count)).sum()
    }

    fn is_boat(&self, s: &crate::state::ItemStack) -> bool {
        self.state.items.name(s.network_id).is_some_and(|n| n.ends_with("boat"))
    }

    fn boats(&self) -> impl Iterator<Item = (u64, &crate::state::Entity)> {
        self.state.entities.iter().filter(|e| BOAT_KINDS.contains(&e.kind.as_str())).map(|e| (e.runtime_id, e))
    }

    fn drops(&self) -> impl Iterator<Item = u64> + '_ {
        self.state.entities.iter().filter(move |e| e.kind == ITEM_KIND && e.item.as_ref().is_some_and(|s| self.is_boat(s))).map(|e| e.runtime_id)
    }

    fn boat_in_reach(&self) -> Option<u64> {
        let eye = self.eye_position();
        let eye = Vec3f { x: eye[0], y: eye[1], z: eye[2] };
        let riders: Vec<i64> = self.state.riding.vehicle.iter().map(|v| v.unique_id).collect();
        self.boats().filter(|(_, e)| !riders.contains(&e.unique_id) && e.distance_sq(&eye) <= FIND_REACH * FIND_REACH).min_by(|a, b| a.1.distance_sq(&eye).total_cmp(&b.1.distance_sq(&eye))).map(|(id, _)| id)
    }

    fn hotbar_boat(&self) -> Option<usize> {
        let hotbar = self.state.inventory.main.iter().take(usize::from(Inventory::HOTBAR_SLOTS));
        let name = |s: &crate::state::ItemStack| self.state.items.name(s.network_id).unwrap_or_default().to_owned();
        let boats: Vec<(usize, String)> = hotbar.enumerate().filter(|(_, s)| !s.is_empty()).map(|(i, s)| (i, name(s))).filter(|(_, n)| n.ends_with("boat")).collect();
        // A plain boat before a chest boat: the chest boat's cargo is not handled.
        boats.iter().find(|(_, n)| !n.ends_with("chest_boat")).or(boats.first()).map(|(i, _)| *i)
    }

    /// The still-water cell a block below the feet, with room for a boat that clears the bot, nearest the bot
    /// (ties: nearest `toward`). BDS refused every placement 3.5 blocks out and took one at 2.6 (2026-10-28).
    fn launch_water(&self, toward: BlockPos) -> Option<BlockPos> {
        let (feet, _) = self.backend.feet()?;
        #[cfg(feature = "java")]
        if let crate::bot::Backend::Java(java) = &self.backend {
            return launch_cell(&Terrain::new(java.client.world.chunks(), acacia_world::BlockRegistry::java()), feet, toward);
        }
        let world = self.backend.world()?;
        let (view, registry) = (world.view()?, world.registry()?);
        launch_cell(&Terrain::new(view, registry.as_ref()), feet, toward)
    }

    /// Puts the held boat on `water`: BDS takes a click on the water's top; Java's server casts the player's look
    /// through fluids from a plain use, so the bot looks at it first.
    async fn place_boat(&mut self, water: BlockPos) -> Result<(), ActionError> {
        #[cfg(feature = "java")]
        if self.java().is_some() {
            self.look_at([water[0] as f32 + 0.5, water[1] as f32 + 0.9, water[2] as f32 + 0.5]).await?;
            self.use_item();
            return Ok(());
        }
        self.place_block(water, Face::Up).await
    }
}

/// See [`Bot::launch_water`].
fn launch_cell<W: WorldView>(terrain: &W, feet: Vec3, toward: BlockPos) -> Option<BlockPos> {
    let y = feet[1].floor() as i32 - 1;
    let grid = WaterGrid::new(terrain, y);
    let (fx, fz) = (feet[0].floor() as i32, feet[2].floor() as i32);
    let mut best: Option<((f32, f32), BlockPos)> = None;
    for x in fx - PLACE_REACH..=fx + PLACE_REACH {
        for z in fz - PLACE_REACH..=fz + PLACE_REACH {
            let (cx, cz) = (x as f32 + 0.5, z as f32 + 0.5);
            // BDS refuses a boat whose box overlaps an entity, the placing player included.
            let clears_bot = (cx - feet[0]).abs() >= PLAYER_CLEAR || (cz - feet[2]).abs() >= PLAYER_CLEAR;
            if !clears_bot || !grid.clear(cx, cz, 0.0) {
                continue;
            }
            let key = ((cx - feet[0]).hypot(cz - feet[2]), ((toward[0] - x) as f32).hypot((toward[2] - z) as f32));
            if best.is_none_or(|(b, _)| key < b) {
                best = Some((key, [x, y, z]));
            }
        }
    }
    best.map(|(_, p)| p)
}
