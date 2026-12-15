//! Repairing Mending elytras at an XP station: each damaged one is worn in turn while XP comes in, from bottles o'
//! enchanting thrown at the feet (taken from the station's chest or carried) or, without bottles, from the farm the
//! station stands in.

use std::time::Duration;

use acacia_physics::BlockPos;

use crate::elytra::ELYTRA;
use crate::items::SlotRef;
use crate::pathfind::{Goal, GotoOpts};
use crate::survival::Destination;
use crate::{ActionError, Bot};

const MENDING: i16 = 26;
const XP_BOTTLE: &str = "minecraft:experience_bottle";
/// How long a thrown bottle's orbs have to reach the bot and mend.
const ORB_WAIT: Duration = Duration::from_secs(3);
/// Bottles in a row that mend nothing (another Mending item took the XP) before the bot gives up.
const MAX_MISSES: u32 = 3;
/// With no bottles: how long the farm may go without mending before the bot gives up.
const FARM_STALL: Duration = Duration::from_secs(30);

/// Where a bot repairs its Mending gear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XpStation {
    /// The cell the bot stands in: beside the bottle chest, or the kill spot of an XP farm.
    pub stand: BlockPos,
    /// A container of bottles o' enchanting; `None` for a farm.
    pub bottles: Option<BlockPos>,
}

fn mendable(stack: &crate::state::ItemStack) -> bool {
    stack.damage() > 0 && stack.enchantments().iter().any(|&(id, _)| id == MENDING)
}

impl Bot {
    /// Damaged Mending elytras carried, worn or not.
    pub fn elytras_to_mend(&self) -> usize {
        let id = self.state.items.id(ELYTRA);
        let spares = self.state.inventory.main.iter().filter(|s| !s.is_empty() && Some(s.network_id) == id && mendable(s)).count();
        usize::from(self.worn_elytra().is_some_and(mendable)) + spares
    }

    fn spare_to_mend(&self) -> Option<usize> {
        let id = self.state.items.id(ELYTRA)?;
        let main = &self.state.inventory.main;
        (0..main.len()).find(|&i| !main[i].is_empty() && main[i].network_id == id && mendable(&main[i]))
    }

    /// Walks to `station` and mends every carried Mending elytra as far as its XP goes, the worn one first; the last
    /// one mended stays worn. Returns the durability restored.
    pub async fn mend_elytras(&mut self, station: &XpStation) -> Result<i32, ActionError> {
        self.goto_with(Goal::Block(station.stand), GotoOpts::default()).await?;
        if let Some(chest) = station.bottles {
            let stacks = self.take_all_of(chest, XP_BOTTLE).await?;
            tracing::debug!(stacks, "bottles o' enchanting taken");
        }
        let mut restored = 0;
        loop {
            if !self.worn_elytra().is_some_and(mendable) {
                let Some(slot) = self.spare_to_mend() else { break };
                self.equip(SlotRef::Main(slot as u8), Destination::Chest).await?;
            }
            let before = self.worn_elytra().map_or(0, |s| s.damage());
            let mended = self.mend_worn().await?;
            restored += before - self.worn_elytra().map_or(before, |s| s.damage());
            if !mended {
                break;
            }
        }
        tracing::info!(restored, left = self.elytras_to_mend(), "elytras mended");
        Ok(restored)
    }

    /// Takes in XP until the worn elytra is whole. False when the XP ran out or stopped mending it.
    async fn mend_worn(&mut self) -> Result<bool, ActionError> {
        let damage = |bot: &Bot| bot.worn_elytra().map_or(0, |s| s.damage());
        let mut misses = 0;
        while damage(self) > 0 {
            let before = damage(self);
            let lower = move |bot: &Bot, _: &_| (damage(bot) < before).then_some(());
            if self.find_item(XP_BOTTLE).is_none() {
                if self.wait_until(FARM_STALL, lower).await.is_err() {
                    return Ok(false);
                }
                continue;
            }
            self.throw_bottle_down().await?;
            if self.wait_until(ORB_WAIT, lower).await.is_err() {
                misses += 1;
                if misses >= MAX_MISSES {
                    return Ok(false);
                }
            } else {
                misses = 0;
            }
        }
        Ok(true)
    }

    async fn throw_bottle_down(&mut self) -> Result<(), ActionError> {
        let slot = self.find_item(XP_BOTTLE).ok_or_else(|| ActionError::NotPossible("no bottle o' enchanting".into()))?;
        self.equip(slot, Destination::Hand).await?;
        let eye = self.eye_position();
        self.look_at([eye[0], eye[1] - 2.0, eye[2] + 0.01]).await?;
        self.use_item();
        Ok(())
    }
}
