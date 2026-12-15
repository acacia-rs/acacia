//! Picking an item drop up by walking onto it (it may drift, on water).

use std::time::Duration;

use super::{Goal, GotoOpts};
use crate::{ActionError, Bot};

/// Walks to a drop, each followed by a wait for it to be in the inventory.
const PICKUP_TRIES: u32 = 4;
const PICKUP_WAIT: Duration = Duration::from_secs(1);

impl Bot {
    /// Walks to item entity `drop` until `back` (it is in the inventory) holds; `what` names it in the error.
    pub(crate) async fn pick_up_drop(&mut self, drop: u64, back: impl Fn(&Bot) -> bool + Clone, what: &str) -> Result<(), ActionError> {
        let held = move |bot: &Bot, _: &_| back(bot).then_some(());
        for _ in 0..PICKUP_TRIES {
            let Some(f) = self.state.entities.get(drop).map(|e| e.feet()) else { break };
            tracing::debug!(drop, feet = ?f, what, "walking to a drop");
            if let Err(e) = self.goto_with(Goal::Near([f.x.floor() as i32, f.y.floor() as i32, f.z.floor() as i32], 1.0), GotoOpts::default()).await {
                tracing::debug!(error = %e, what, "walk to a drop");
            }
            if self.wait_until(PICKUP_WAIT, held.clone()).await.is_ok() {
                return Ok(());
            }
        }
        // The slot update can trail the pickup.
        if self.wait_until(PICKUP_WAIT, held).await.is_ok() {
            return Ok(());
        }
        let left = self.state.entities.get(drop).map(|e| e.feet());
        Err(ActionError::Rejected(format!("the {what}'s drop was not picked up (left at {left:?})")))
    }
}
