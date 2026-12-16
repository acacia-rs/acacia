use tokio::time::Instant;

use super::geometry::{box_aims, distance_to_box, entity_box, ENTITY_REACH};
use super::wire::{self, SwingSource};
use crate::human::{ATTACK_GAP, ENTITY_HOVER, ENTITY_SWING};
use crate::reflex::Reflex;
use crate::{ActionError, Bot};

impl Bot {
    /// Attacks a tracked entity (needs `Trackers::entities`): ends any break, waits out the human click gap
    /// ([`ATTACK_GAP`]), faces a point of it the eye sees, swings and sends `UseItemOnEntity` Attack.
    /// `NotPossible` beyond [`ENTITY_REACH`] from the eye, `NotVisible` when blocks hide it.
    pub async fn attack(&mut self, runtime_id: u64) -> Result<(), ActionError> {
        self.stop_mining();
        if let Some(wait) = self.reflexes.attack_ready.and_then(|t| t.checked_duration_since(Instant::now())) {
            self.pause(wait).await?;
        }
        self.use_on_entity(runtime_id, true).await
    }

    /// Right-clicks a tracked entity (`UseItemOnEntity` Interact): trade, ride, feed, name...
    /// The swing follows on its own 120-200 ms later, as vanilla's does.
    pub async fn interact_entity(&mut self, runtime_id: u64) -> Result<(), ActionError> {
        self.use_on_entity(runtime_id, false).await
    }

    /// Vanilla clicks an entity only after reporting the crosshair on it (`Interact` MouseOverEntity
    /// with the hit point, 75-1277 ms before in the capture).
    async fn use_on_entity(&mut self, runtime_id: u64, attack: bool) -> Result<(), ActionError> {
        let (aim, _) = self.entity_in_reach(runtime_id)?;
        self.look_at(aim).await?;
        if self.reflexes.hovered != Some(runtime_id) {
            let (_, hit) = self.entity_in_reach(runtime_id)?;
            self.send_bedrock(&wire::mouse_over(runtime_id, hit));
            self.reflexes.hovered = Some(runtime_id);
            let pause = self.human.between(ENTITY_HOVER);
            self.pause(pause).await?;
            // Anticheats ray-cast from the rotation sent last: re-aim at where the target is now.
            let (aim, _) = self.entity_in_reach(runtime_id)?;
            self.look_at(aim).await?;
        }
        self.click_entity_aimed(runtime_id, attack)
    }

    /// Left- (`attack`) or right-clicks a tracked entity now, with the current aim: reports the
    /// crosshair on it if it was elsewhere, swings and sends `UseItemOnEntity`.
    pub fn click_entity_aimed(&mut self, runtime_id: u64, attack: bool) -> Result<(), ActionError> {
        let (_, hit) = self.entity_in_reach(runtime_id)?;
        if self.reflexes.hovered != Some(runtime_id) {
            self.send_bedrock(&wire::mouse_over(runtime_id, hit));
            self.reflexes.hovered = Some(runtime_id);
        }
        tracing::debug!(runtime_id, attack, ?hit, eye = ?self.eye_position(), "entity click");
        if attack {
            self.reflexes.attack_ready = Some(Instant::now() + self.human.between(ATTACK_GAP));
        }
        #[cfg(feature = "java")]
        if self.java().is_some() {
            return self.java_click_entity(runtime_id, attack, hit);
        }
        if attack {
            self.swing_from(Some(SwingSource::Attack));
        }
        self.send_bedrock(&wire::use_on_entity(self.hand(), runtime_id, attack, hit));
        if !attack {
            self.later(ENTITY_SWING, Reflex::Swing(SwingSource::Interact));
        }
        Ok(())
    }

    /// Distance from the eye to the entity's hitbox, as reach is judged; `None` when it is not tracked.
    #[cfg(feature = "java")]
    pub(crate) fn entity_distance(&self, runtime_id: u64) -> Option<f32> {
        let (min, max) = self.reach_box(runtime_id)?;
        Some(distance_to_box(self.eye_position(), min, max))
    }

    fn reach_box(&self, runtime_id: u64) -> Option<([f32; 3], [f32; 3])> {
        let entity = self.state.entities.get(runtime_id)?;
        Some(self.entity_bounds(runtime_id).unwrap_or_else(|| entity_box(entity)))
    }

    /// An aim point the eye sees on the entity, and where the ray towards it enters the hitbox, if it is
    /// tracked and within reach.
    fn entity_in_reach(&self, runtime_id: u64) -> Result<([f32; 3], [f32; 3]), ActionError> {
        let (min, max) = self.reach_box(runtime_id).ok_or_else(|| {
            ActionError::NotPossible(format!("entity {runtime_id} is not tracked (is Trackers::entities on?)"))
        })?;
        let eye = self.eye_position();
        let distance = distance_to_box(eye, min, max);
        if distance > ENTITY_REACH {
            return Err(ActionError::NotPossible(format!("entity {runtime_id} is {distance:.2} blocks away")));
        }
        let mut aims = box_aims(eye, min, max);
        let Some(sight) = self.sight() else { return aims.next().ok_or_else(|| ActionError::NotPossible("no aim".into())) };
        aims.find(|&(_, hit)| sight.clear(eye, hit))
            .ok_or_else(|| ActionError::NotVisible(format!("entity {runtime_id} is behind blocks")))
    }

    /// On Java, the box the vanilla client gives the entity (scale, pose, the type's shape); Bedrock assumes one.
    fn entity_bounds(&self, runtime_id: u64) -> Option<([f32; 3], [f32; 3])> {
        #[cfg(feature = "java")]
        if let Some(java) = self.java() {
            let e = java.client.world.entities.get(&i32::try_from(runtime_id).ok()?)?;
            let b = e.bounding_box()?;
            return Some((b.min.map(|v| v as f32), b.max.map(|v| v as f32)));
        }
        let _ = runtime_id;
        None
    }
}
