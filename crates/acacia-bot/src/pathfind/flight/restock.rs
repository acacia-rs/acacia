//! Restocking rockets on the ground between flight legs: from a carried shulker box (placed, emptied of rockets,
//! broken and picked back up) or ender chest (placed and left: it drops obsidian when broken), then into the hotbar.

use std::time::Duration;

use acacia_physics::BlockPos;

use crate::interact::Face;
use crate::items::SlotRef;
use crate::pathfind::{Goal, GotoOpts};
use crate::state::{ITEM_KIND, Inventory};
use crate::{ActionError, Bot};

use super::bot::FIREWORK;

const ENDER_CHEST: &str = "minecraft:ender_chest";
/// How long the server has to show a broken box's drop.
const DROP_TIMEOUT: Duration = Duration::from_secs(2);
/// How far a placed box must clear the feet: half the player's width and a margin (BDS refused one 0.04 clear).
const BOX_CLEAR: f32 = 0.5;
/// Ticks for a landing's skid to stop before a box is placed beside the feet.
const SETTLE_TICKS: u32 = 10;

fn is_shulker(name: &str) -> bool {
    name.ends_with("shulker_box")
}

impl Bot {
    /// The main-inventory slot of a carried shulker box (preferred: it comes back) or ender chest.
    pub(crate) fn rocket_box(&self) -> Option<usize> {
        let main = &self.state.inventory.main;
        let named = |i: usize, f: &dyn Fn(&str) -> bool| !main[i].is_empty() && self.state.items.name(main[i].network_id).is_some_and(f);
        (0..main.len()).find(|&i| named(i, &is_shulker)).or_else(|| (0..main.len()).find(|&i| named(i, &|n| n == ENDER_CHEST)))
    }

    pub(crate) fn can_restock(&self) -> bool {
        self.stored_rockets() > 0 || self.rocket_box().is_some()
    }

    /// Rockets in the main inventory outside the hotbar.
    fn stored_rockets(&self) -> u32 {
        let Some(id) = self.state.items.id(FIREWORK) else { return 0 };
        let stored = self.state.inventory.main.iter().skip(usize::from(Inventory::HOTBAR_SLOTS));
        stored.filter(|s| s.network_id == id && !s.is_empty()).map(|s| u32::from(s.count)).sum()
    }

    /// Moves rockets into the hotbar, from the main inventory, else from a carried box first. Returns the hotbar's
    /// rockets after.
    pub(crate) async fn restock_rockets(&mut self, human: bool) -> Result<u32, ActionError> {
        if self.stored_rockets() == 0 {
            self.unpack_rocket_box(human).await?;
        }
        self.rockets_to_hotbar().await?;
        Ok(self.hotbar_rockets())
    }

    /// Places the carried box beside the feet, takes its rockets and picks a shulker box back up.
    async fn unpack_rocket_box(&mut self, human: bool) -> Result<(), ActionError> {
        let slot = self.rocket_box().ok_or_else(|| ActionError::NotPossible("no shulker box or ender chest carried".into()))?;
        let stack = self.state.inventory.main[slot].clone();
        let shulker = self.state.items.name(stack.network_id).is_some_and(is_shulker);
        self.wait_ticks(SETTLE_TICKS).await?;
        let pos = self.box_cell().ok_or_else(|| ActionError::NotPossible("no room beside the feet for a box".into()))?;
        self.equip_hand_paced(SlotRef::Main(slot as u8), &stack, human).await?;
        self.place_block([pos[0], pos[1] - 1, pos[2]], Face::Up).await?;
        let taken = self.take_all_of(pos, FIREWORK).await.map(drop);
        if shulker {
            self.recover_shulker(pos, stack.network_id).await?;
        }
        taken
    }

    /// An open cell beside the feet, on solid ground, with room above (a shulker box opens upwards), clear of the body.
    fn box_cell(&self) -> Option<BlockPos> {
        let feet = self.backend.movement()?.position()?;
        let [x, y, z] = feet.map(|v| v.floor() as i32);
        let open = |p: BlockPos| self.block_at(p).is_some_and(|(_, s)| s.is_air());
        let solid = |p: BlockPos| self.block_at(p).is_some_and(|(_, s)| s.is_solid());
        let apart = |f: f32, c: i32| f <= c as f32 - BOX_CLEAR || f >= c as f32 + 1.0 + BOX_CLEAR;
        let clear = |cx: i32, cz: i32| apart(feet[0], cx) || apart(feet[2], cz);
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .map(|(dx, dz)| [x + dx, y, z + dz])
            .find(|&p| open(p) && open([p[0], p[1] + 1, p[2]]) && solid([p[0], p[1] - 1, p[2]]) && clear(p[0], p[2]))
    }

    /// Opens the container at `pos`, moves every stack of item `name` into the inventory (until it is full) and
    /// closes it. Returns the stacks moved.
    pub(crate) async fn take_all_of(&mut self, pos: BlockPos, name: &str) -> Result<usize, ActionError> {
        let container = self.open_container_at(pos).await?;
        let item = self.state.items.id(name);
        let slots: Vec<u8> = container.slots.iter().enumerate().filter(|(_, s)| !s.is_empty() && Some(s.network_id) == item).filter_map(|(i, _)| u8::try_from(i).ok()).collect();
        let mut result = Ok(0);
        for slot in slots {
            match self.move_to_inventory(slot).await {
                Ok(_) => result = result.map(|n| n + 1),
                // The inventory is full.
                Err(ActionError::NotPossible(_)) => break,
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
        }
        let closed = self.close_container().await;
        result.and_then(|n| closed.map(|_| n))
    }

    async fn recover_shulker(&mut self, pos: BlockPos, item: i32) -> Result<(), ActionError> {
        let boxes = |bot: &Bot| bot.state.inventory.main.iter().filter(|s| !s.is_empty() && s.network_id == item).count();
        let (held, before) = (boxes(self), self.item_drops(item));
        self.break_block(pos).await?;
        // A drop beside the feet can be picked up before it is ever seen.
        let dropped = move |bot: &Bot, _: &_| match boxes(bot) > held {
            true => Some(None),
            false => bot.item_drops(item).into_iter().find(|d| !before.contains(d)).map(Some),
        };
        let Ok(drop) = self.wait_until(DROP_TIMEOUT, dropped).await else {
            let items: Vec<_> = self.state.entities.iter().filter(|e| e.kind == ITEM_KIND).map(|e| (e.runtime_id, e.item.as_ref().map(|s| s.network_id), e.feet())).collect();
            tracing::debug!(?items, block = ?self.block_at(pos).map(|(_, s)| &s.name), item, "no shulker box drop seen: walking onto its cell");
            // Live 2026-11-05: a broken box once showed no item entity at all; the drop is still where the box was.
            self.goto_with(Goal::Block(pos), GotoOpts::default()).await?;
            let back = move |bot: &Bot, _: &_| (boxes(bot) > held).then_some(());
            return self.wait_until(DROP_TIMEOUT, back).await.map_err(|_| ActionError::Rejected("the broken shulker box was not picked up".into()));
        };
        match drop {
            Some(drop) => self.pick_up_drop(drop, move |bot: &Bot| boxes(bot) > held, "shulker box").await,
            None => Ok(()),
        }
    }

    fn item_drops(&self, item: i32) -> Vec<u64> {
        self.state.entities.iter().filter(|e| e.kind == ITEM_KIND && e.item.as_ref().is_some_and(|s| s.network_id == item)).map(|e| e.runtime_id).collect()
    }

    /// Moves rocket stacks from the main inventory into empty hotbar slots.
    async fn rockets_to_hotbar(&mut self) -> Result<(), ActionError> {
        let Some(rocket) = self.state.items.id(FIREWORK) else { return Ok(()) };
        let hotbar = usize::from(Inventory::HOTBAR_SLOTS);
        loop {
            let main = &self.state.inventory.main;
            let from = (hotbar..main.len()).find(|&i| !main[i].is_empty() && main[i].network_id == rocket);
            let to = (0..hotbar).find(|&i| main[i].is_empty());
            let (Some(from), Some(to)) = (from, to) else { return Ok(()) };
            let count = u8::try_from(main[from].count).unwrap_or(u8::MAX);
            self.move_item(SlotRef::Main(from as u8), SlotRef::Main(to as u8), count).await?;
        }
    }
}
