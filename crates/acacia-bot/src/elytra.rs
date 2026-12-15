//! Elytra actions: equipping one, starting and stopping a glide, firework boosts (input shapes from the
//! 2026-10-02 vanilla capture). The glide itself is simulated (`Controls::glide`); its Start/StopGliding
//! flags come from the simulation's transitions, landing included.

use std::time::Duration;

use acacia_client::proto::codec::read_varint64;
use acacia_client::proto::packets::SetEntityData;
use acacia_client::proto::types::{MetadataDictionaryItemValue, MetadataFlags1};
use acacia_client::proto::{Packet, RawPacket};

use acacia_world::neutral::Item;

use crate::human::HOTBAR_SWITCH;
use crate::items::SlotRef;
use crate::survival::{Destination, EquipMethod};
use crate::state::{Inventory, ItemStack};
use crate::{ActionError, Bot};

#[cfg(feature = "java")]
#[path = "elytra_java.rs"]
mod java;

/// Armor slot of the chestplate.
const CHEST: u8 = 1;
/// How long the server has to confirm a glide with the `GLIDING` actor flag.
const GLIDE_TIMEOUT: Duration = Duration::from_secs(1);
/// An elytra's durability; it glides while more than 1 is left.
const ELYTRA_DURABILITY: i32 = 432;

fn elytra_left(damage: i32) -> i32 {
    ELYTRA_DURABILITY - 1 - damage
}

impl Bot {
    /// Puts an elytra from the main inventory on (swapping out any chestplate). No-op when one is worn.
    pub async fn equip_elytra(&mut self) -> Result<(), ActionError> {
        if self.wears_elytra() {
            return Ok(());
        }
        let from = self.find_item(Item::Elytra).ok_or_else(|| ActionError::NotPossible("no elytra in the inventory".into()))?;
        self.equip(from, Destination::Chest).await
    }

    pub fn wears_elytra(&self) -> bool {
        self.worn_elytra().is_some()
    }

    pub(crate) fn is_elytra(&self, s: &ItemStack) -> bool {
        self.state.item(s) == Some(Item::Elytra)
    }

    pub(crate) fn worn_elytra(&self) -> Option<&ItemStack> {
        self.state.inventory.armor.get(usize::from(CHEST)).filter(|s| self.is_elytra(s))
    }

    /// Seconds of gliding the worn elytra has left (it loses one durability a second and stops gliding at 1).
    pub fn elytra_left(&self) -> Option<i32> {
        self.worn_elytra().map(|s| elytra_left(s.damage()))
    }

    /// Seconds of gliding left over every elytra carried, worn or not.
    pub fn glide_budget(&self) -> i32 {
        let spares = self.state.inventory.main.iter().filter(|s| self.is_elytra(s));
        spares.chain(self.worn_elytra()).map(|s| elytra_left(s.damage()).max(0)).sum()
    }

    /// The main inventory slot of the freshest elytra with more than `min_left` seconds of gliding.
    pub fn spare_elytra(&self, min_left: i32) -> Option<usize> {
        let main = &self.state.inventory.main;
        let spare = (0..main.len()).filter(|&i| self.is_elytra(&main[i])).max_by_key(|&i| elytra_left(main[i].damage()));
        spare.filter(|&i| elytra_left(main[i].damage()) > min_left)
    }

    /// Puts on the main inventory's freshest elytra with more than `min_left` seconds of gliding, mid-flight too:
    /// brought to the hand and used, as a player swaps one (no screen, so the keys stay down), then the rockets go
    /// back in the hand. Returns false when there is no such elytra.
    pub async fn swap_elytra(&mut self, min_left: i32) -> Result<bool, ActionError> {
        let Some(slot) = self.spare_elytra(min_left) else { return Ok(false) };
        self.equip_by(SlotRef::Main(slot as u8), Destination::Chest, EquipMethod::Use).await?;
        if self.find_item(Item::FireworkRocket).is_some() {
            self.hold_fireworks().await?;
        }
        Ok(true)
    }

    /// Opens the elytra mid-air as vanilla does on a jump press while falling: the press plus
    /// `StartGliding` and `WantUp` in the next `PlayerAuthInput`, no `PlayerAction`. Waits for the
    /// server's `GLIDING` flag (`Rejected` without it). Physics bots only, airborne with an elytra worn.
    pub async fn start_gliding(&mut self) -> Result<(), ActionError> {
        #[cfg(feature = "java")]
        if self.java().is_some() {
            return self.java_start_gliding().await;
        }
        let Some(movement) = self.backend.movement().filter(|m| m.is_started()) else {
            return Err(ActionError::NotPossible("gliding needs a physics bot".into()));
        };
        if movement.on_ground() {
            return Err(ActionError::NotPossible("on the ground".into()));
        }
        if !self.wears_elytra() {
            return Err(ActionError::NotPossible("no elytra worn".into()));
        }
        self.set_glide(true);
        self.press_jump().await?;
        let me = self.state.player.runtime_entity_id;
        match self.wait_until(GLIDE_TIMEOUT, |_, p| gliding_flag(p, me).filter(|&g| g)).await {
            Err(ActionError::Timeout) => {
                self.set_glide(false);
                Err(ActionError::Rejected("the server did not start the glide".into()))
            }
            other => other.map(drop),
        }
    }

    /// Closes the elytra (physics bots only). In the air vanilla does it on a jump press (`StopGliding`
    /// + the press flags); landing ends a glide by itself.
    pub async fn stop_gliding(&mut self) -> Result<(), ActionError> {
        #[cfg(feature = "java")]
        if self.java().is_some() {
            return self.java_stop_gliding().await;
        }
        let Some(movement) = self.backend.movement().filter(|m| m.is_started()) else {
            return Err(ActionError::NotPossible("gliding needs a physics bot".into()));
        };
        let airborne = !movement.on_ground();
        self.set_glide(false);
        if airborne {
            return self.press_jump().await;
        }
        self.next_tick(|_, _| false).await.map(drop)
    }

    /// Whether the simulation is gliding (physics bots).
    pub fn is_gliding(&self) -> bool {
        #[cfg(feature = "java")]
        if let Some(java) = self.java() {
            return java.client().movement.player.fall_flying;
        }
        self.backend.movement().is_some_and(|m| m.gliding())
    }

    /// Uses a firework rocket from the hotbar like vanilla: `Animate` "useitem" + `UseItem` ClickAir,
    /// no `StartUsingItem`. Selecting the rocket first takes a human pause. On Java the server's rocket entity
    /// boosts the glide (see `acacia_java_physics::Player::firework_boost`).
    pub async fn boost_with_firework(&mut self) -> Result<(), ActionError> {
        self.hold_fireworks().await?;
        #[cfg(feature = "java")]
        if self.java().is_some() {
            self.java_use_item();
            self.java_swing();
            return Ok(());
        }
        self.use_item_like_vanilla();
        if let Some(b) = self.backend.bedrock_mut()
            && let Some(movement) = &mut b.movement
        {
            movement.predict_glide_boost();
            if let Some(r) = &mut b.recorder {
                r.write(&crate::trace::Event::GlideBoost);
            }
        }
        Ok(())
    }

    /// Selects a hotbar slot with firework rockets, after a human pause if it was not selected. A flight does it
    /// before taking off: switched mid-glide, the pause costs the boost's timing (live: a takeoff rocket came too late).
    pub async fn hold_fireworks(&mut self) -> Result<(), ActionError> {
        let mut hotbar = self.state.inventory.main.iter().take(usize::from(Inventory::HOTBAR_SLOTS));
        let slot = hotbar.position(|s| self.state.item(s) == Some(Item::FireworkRocket));
        let slot = slot.ok_or_else(|| ActionError::NotPossible("no firework rocket in the hotbar".into()))?;
        if usize::from(self.state.inventory.selected_hotbar_slot) != slot {
            self.select_hotbar(slot as u8)?;
            let delay = self.human.between(HOTBAR_SWITCH);
            self.pause(delay).await?;
        }
        Ok(())
    }

    fn set_glide(&mut self, on: bool) {
        if let Some(movement) = self.backend.movement_mut() {
            movement.controls.glide = on;
        }
    }

    /// Holds jump for one tick, then releases it.
    async fn press_jump(&mut self) -> Result<(), ActionError> {
        let Some(controls) = self.backend.controls_mut() else { return Ok(()) };
        let held = std::mem::replace(&mut controls.jump, true);
        let press = self.claim(crate::cancel::Held::Jump(held));
        let ticked = self.next_tick(|_, _| false).await;
        self.release(press);
        ticked.map(drop)
    }
}

/// The `GLIDING` flag if `packet` is a `SetEntityData` for `runtime_id` that carries the flags.
pub(crate) fn gliding_flag(packet: &RawPacket, runtime_id: u64) -> Option<bool> {
    if packet.id != SetEntityData::ID || read_varint64(&mut &packet.body[..]).ok()? != runtime_id {
        return None;
    }
    packet.decode::<SetEntityData>().ok()?.metadata.into_iter().find_map(|m| match m.value {
        MetadataDictionaryItemValue::Flags(f) => Some(f.0 & MetadataFlags1::GLIDING.0 != 0),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use acacia_client::proto::types::{EntityProperties, MetadataDictionaryItem, MetadataDictionaryItemKey, MetadataDictionaryItemType};

    use super::*;
    use crate::state::queries::test_support::raw;

    fn flags(runtime_id: u64, flags: i64) -> RawPacket {
        let item = MetadataDictionaryItem {
            key: MetadataDictionaryItemKey::Flags,
            r#type: MetadataDictionaryItemType::Long,
            legacy_type: 0,
            value: MetadataDictionaryItemValue::Flags(MetadataFlags1(flags)),
        };
        raw(&SetEntityData { runtime_entity_id: runtime_id, metadata: vec![item], properties: EntityProperties { ints: vec![], floats: vec![] }, tick: 0 })
    }

    #[test]
    fn reads_the_own_gliding_flag() {
        assert_eq!(gliding_flag(&flags(3, MetadataFlags1::GLIDING.0 | 1), 3), Some(true));
        assert_eq!(gliding_flag(&flags(3, 1), 3), Some(false));
        assert_eq!(gliding_flag(&flags(4, MetadataFlags1::GLIDING.0), 3), None);
    }
}
