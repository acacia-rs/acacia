//! Performs a move's [`Work`](super::Work) with the bot's own actions: [`Bot::break_block`] with
//! the best tool, [`Bot::place_block`] with a scaffold block, [`Bot::use_item_on_block`] on doors.

use acacia_physics::BlockPos;
use acacia_world::neutral::prop;

use super::boat::BoatOpts;
use super::follow::Sense;
use super::goal::Goal;
use super::profile::MovementProfile;
use super::maneuver;
use super::moves::MoveKind;
use super::water_drop;
use super::work::Step;
use super::PathNode;
use crate::interact::Face;
use crate::movement::Controls;
use crate::survival::Destination;
use crate::{ActionError, Bot};

/// Ticks to sneak to an edge before placing anyway.
const EDGE_TICKS: u32 = 30;
/// Ticks for a pillar jump to clear the cell.
const RISE_TICKS: u32 = 12;

pub(super) async fn perform(bot: &mut Bot, node: &PathNode, goal: &Goal, scaffold: &[acacia_world::neutral::Item], profile: MovementProfile) -> Result<(), ActionError> {
    bot.stop_pathing();
    let from = bot.block_position().unwrap_or(node.pos);
    for step in node.work.steps() {
        match step {
            // Boxed: `boat_to` walks with a nested goto, which comes back here.
            Step::Boat => Box::pin(bot.boat_to(node.pos, BoatOpts { profile, ..BoatOpts::default() })).await?,
            Step::SailOn => Box::pin(bot.sail_toward(node.pos, goal, BoatOpts { profile, ..BoatOpts::default() })).await?,
            Step::WaterDrop { from, to } => water_drop::perform(bot, from, to).await?,
            Step::Break(pos) => dig(bot, pos).await?,
            Step::Door { pos, open } => door(bot, pos, open).await?,
            Step::Place { against, face } => {
                let placed = place(bot, (node.kind, (from, node.pos)), against, face, scaffold).await;
                if let Some(c) = bot.controls() {
                    c.stop();
                    c.sneak = false;
                }
                placed?;
            }
        }
    }
    Ok(())
}

async fn dig(bot: &mut Bot, pos: BlockPos) -> Result<(), ActionError> {
    if bot.block_at(pos).is_some_and(|(_, s)| s.is_air() || s.is_liquid()) {
        return Ok(());
    }
    bot.equip_best_tool(pos).await?;
    bot.break_block(pos).await
}

async fn door(bot: &mut Bot, pos: BlockPos, open: bool) -> Result<(), ActionError> {
    let state = |bot: &Bot| bot.block_at(pos).and_then(|(_, s)| s.get(prop::Open));
    match state(bot) {
        Some(v) if v == open => return Ok(()),
        None => return Err(ActionError::NotPossible(format!("no door at {pos:?}"))),
        Some(_) => {}
    }
    bot.door_confirmed(pos, open).await
}

/// `leg`: the cells the move goes from and to.
async fn place(bot: &mut Bot, (kind, leg): (MoveKind, (BlockPos, BlockPos)), against: BlockPos, face: Face, scaffold: &[acacia_world::neutral::Item]) -> Result<(), ActionError> {
    let target = face.adjacent(against);
    if bot.block_at(target).is_some_and(|(_, s)| !s.is_air() && !s.is_liquid()) {
        return Ok(());
    }
    let slot = bot.scaffold_slot(scaffold).ok_or_else(|| ActionError::NotPossible("no scaffold blocks left".into()))?;
    bot.equip(slot, Destination::Hand).await?;
    if kind == MoveKind::Pillar {
        bot.look_at([against[0] as f32 + 0.5, (against[1] + 1) as f32, against[2] as f32 + 0.5]).await?;
        if !maneuver_until(bot, RISE_TICKS, |s, c| maneuver::rise(s, target, c)).await? {
            return Err(ActionError::NotPossible(format!("could not jump above {target:?}")));
        }
    } else {
        maneuver_until(bot, EDGE_TICKS, |s, c| maneuver::to_bridge(s, target, face, leg, c)).await?;
    }
    bot.place_block(against, face).await
}

/// Lets ticks pass with `step` setting the controls until it reports done (true) or `ticks` run out.
async fn maneuver_until(bot: &mut Bot, ticks: u32, mut step: impl FnMut(&Sense, &mut Controls) -> bool) -> Result<bool, ActionError> {
    for _ in 0..ticks {
        let Some(sense) = sense(bot) else { return Err(ActionError::NotPossible("no physics position".into())) };
        let Some(controls) = bot.controls() else { return Ok(false) };
        if step(&sense, controls) {
            return Ok(true);
        }
        bot.next_tick(|_, _| false).await?;
    }
    Ok(false)
}

pub(super) fn sense(bot: &Bot) -> Option<Sense> {
    let (pos, on_ground) = bot.backend.feet()?;
    let feet = [pos[0].floor() as i32, pos[1].floor() as i32, pos[2].floor() as i32];
    let in_water = bot.block_at(feet).is_some_and(|(_, s)| s.is_water());
    Some(Sense { pos, on_ground, in_water })
}
