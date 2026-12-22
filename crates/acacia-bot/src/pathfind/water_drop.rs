//! A drop too deep to land unhurt, onto water poured at its foot on the way down and scooped up again after
//! ([`Step::WaterDrop`]).

use acacia_physics::{BlockPos, Vec3};
use acacia_world::neutral::Item;

use super::costs;
use super::execute::sense;
use super::follow::Sense;
use super::moves::{Ctx, Edge, MoveKind, offset, push};
use super::terrain::{Blocks, EPS, Spot, SpotKind, Terrain};
use super::work::{Step, Work};
use crate::interact::{Face, SwingSource};
use crate::movement::{Controls, Sim};
use crate::survival::Destination;
use crate::{ActionError, Bot};

/// Pours this many ticks of falling over the floor: water five ticks old flows, and pushes the body in it.
const POUR_LEAD: f32 = 2.5;
/// Highest feet over the floor that pour: the block's centre is then 5.1 from the eye, inside the reach.
const POUR_FROM: f32 = 3.0;
/// Speed (blocks/tick) a tick's push adds in the air and in water, and the share of it the air keeps.
const AIR_PUSH: f32 = 0.02 * 0.98;
const AIR_KEEP: f32 = 0.91;
/// Slower than this (blocks/tick) in the air is stopped.
const STOPPED: f32 = 2e-4;
/// Slower than this (blocks/tick) counts as standing: a body still drifting when the water goes is corrected, as
/// the tick the server takes it away varies (live BDS).
const STILL: f32 = 0.001;
const SETTLE_TICKS: u32 = 3;
/// Farther off the line than this (blocks), the bot centres on its block before walking off it.
const OFF_LINE: f32 = 0.15;
/// Ticks for the whole drop, and for the server to show the bucket full.
const DROP_TICKS: u32 = 120;
const SCOOP_TICKS: u32 = 6;
const SCOOP_TRIES: u32 = 3;

/// The drop from `p` to the dry floor at `to`, for a bot with a water bucket.
pub(super) fn edge<B: Blocks, S: Sim>(t: &Terrain<B>, (p, from): (BlockPos, Spot), (q, to): (BlockPos, Spot), ctx: &Ctx<S>, out: &mut Vec<Edge>) {
    let flat = to.kind == SpotKind::Stand && (to.feet - q[1] as f32).abs() < EPS && t.cell(offset(q, 0, -1, 0)).is_floor();
    if !ctx.kit.water || from.kind != SpotKind::Stand || from.wet || !flat || !t.cell(q).is_open() || !ctx.may_alter(q) {
        return;
    }
    let e = S::envelope();
    let mut work = Work::default();
    work.push(Step::WaterDrop { from: p, to: q });
    push(t, out, q, to, MoveKind::Descend, costs::walk_off(e) + costs::fall_ticks(e, from.feet - to.feet) + costs::WATER_DROP, work);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DropPhase {
    Going,
    /// Pour now (told once).
    Pour,
    Landed,
}

/// Steers a drop from the block at `from` to the middle of the cell `to`.
pub(super) struct DropCtl {
    from: BlockPos,
    to: BlockPos,
    last: Option<Vec3>,
    fell: bool,
    /// Ticks on the ground since.
    standing: u32,
    pub poured: bool,
}

impl DropCtl {
    pub fn new(from: BlockPos, to: BlockPos) -> Self {
        Self { from, to, last: None, fell: false, standing: 0, poured: false }
    }

    pub fn step(&mut self, s: &Sense, c: &mut Controls) -> DropPhase {
        let last = self.last.replace(s.pos).unwrap_or(s.pos);
        let (v, fall) = ([s.pos[0] - last[0], s.pos[2] - last[2]], last[1] - s.pos[1]);
        let rise = s.pos[1] - self.to[1] as f32;
        c.stop();
        (c.sneak, c.pitch) = (false, 90.0);
        self.fell |= !s.on_ground;
        let to = |p: BlockPos| [p[0] as f32 + 0.5 - s.pos[0], p[2] as f32 + 0.5 - s.pos[2]];
        let (here, there) = (to(self.from), to(self.to));
        let across = if self.from[0] == self.to[0] { here[0] } else { here[1] };
        // Off the edge the body is 0.2 short of the cell's middle and stops within 0.6: braking alone keeps it in.
        let push = match self.fell {
            true if self.poured && rise < 1.0 => (v[0].hypot(v[1]) > AIR_PUSH / 2.0).then_some([-v[0], -v[1]]),
            true => brake(v),
            false if across.abs() > OFF_LINE => Some(here),
            false => Some(there),
        };
        if let Some(push) = push {
            c.yaw = (-push[0]).atan2(push[1]).to_degrees();
            c.forward = 1.0;
        }
        if self.fell && s.on_ground {
            self.standing += 1;
            let still = v[0].hypot(v[1]) < STILL || self.standing > SETTLE_TICKS;
            return if still { DropPhase::Landed } else { DropPhase::Going };
        }
        let over = there[0].abs() < 0.5 && there[1].abs() < 0.5;
        if self.fell && !self.poured && over && rise <= POUR_FROM.min(POUR_LEAD * fall) {
            self.poured = true;
            return DropPhase::Pour;
        }
        DropPhase::Going
    }
}

/// Which way to push in the air to stop dead, moving `v` a tick: every push is as hard, so the last two are aimed to
/// cancel out what is left between them. `None` once stopped.
fn brake(v: [f32; 2]) -> Option<[f32; 2]> {
    let w = v.map(|c| c * AIR_KEEP);
    let (speed, next) = (w[0].hypot(w[1]), AIR_PUSH / AIR_KEEP);
    if speed < STOPPED {
        return None;
    }
    let back = [-w[0], -w[1]];
    // One push stops it, or it is too fast for two; slower than two can aim at, any push makes it fast enough.
    if (speed - AIR_PUSH).abs() < STOPPED || speed > AIR_PUSH + next || speed < next - AIR_PUSH {
        return Some(back);
    }
    // The speed left after this push is one the next push stops.
    let cos = ((next * next - speed * speed - AIR_PUSH * AIR_PUSH) / (2.0 * speed * AIR_PUSH)).clamp(-1.0, 1.0);
    let sin = (1.0 - cos * cos).sqrt();
    Some([w[0] * cos - w[1] * sin, w[0] * sin + w[1] * cos])
}

pub(super) async fn perform(bot: &mut Bot, from: BlockPos, to: BlockPos) -> Result<(), ActionError> {
    let slot = bot.find_item(Item::WaterBucket).ok_or_else(|| ActionError::NotPossible("no water bucket".into()))?;
    bot.equip(slot, Destination::Hand).await?;
    let mut ctl = DropCtl::new(from, to);
    for tick in 0..DROP_TICKS {
        let s = sense(bot).ok_or_else(|| ActionError::NotPossible("no physics position".into()))?;
        let Some(c) = bot.controls() else { break };
        match ctl.step(&s, c) {
            DropPhase::Pour => pour(bot, to)?,
            DropPhase::Landed => {
                tracing::debug!(tick, poured = ctl.poured, down = from[1] - to[1], "dropped");
                return if ctl.poured { scoop(bot, to).await } else { Err(ActionError::NotPossible(format!("missed the drop to {to:?}"))) };
            }
            DropPhase::Going => {}
        }
        bot.next_tick(|_, _| false).await?;
    }
    Err(ActionError::NotPossible(format!("did not land at {to:?}")))
}

/// Empties the held bucket onto the floor under `to`, the water shown at once: the landing is simulated with it.
fn pour(bot: &mut Bot, to: BlockPos) -> Result<(), ActionError> {
    bot.click_block(offset(to, 0, -1, 0), Face::Up, [0.5, 1.0, 0.5], SwingSource::Interact)?;
    let water = bot.backend.world().and_then(|w| Some(w.view()?.world().wire_id(w.registry()?.find("minecraft:water", "liquid_depth=0")?)));
    if let Some(water) = water {
        bot.predict_block(to, water);
    }
    Ok(())
}

/// Takes the water at `to` back into the bucket, shown gone at once as the pour is shown. Water that stays is left:
/// the drop is done.
async fn scoop(bot: &mut Bot, to: BlockPos) -> Result<(), ActionError> {
    let full = |bot: &Bot| bot.state.item(bot.state.inventory.held()) == Some(Item::WaterBucket);
    let air = bot.backend.world().and_then(|w| Some(w.view()?.world().wire_id(w.registry()?.air_id())));
    // Until the server shows the pour the bucket reads full, and a click would pour again.
    for _ in 0..SCOOP_TICKS {
        if !full(bot) {
            break;
        }
        bot.next_tick(|_, _| false).await?;
    }
    for _ in 0..SCOOP_TRIES {
        if !bot.block_at(to).is_some_and(|(_, s)| s.is_water()) {
            break;
        }
        bot.click_block(to, Face::Up, [0.5, 1.0, 0.5], SwingSource::Interact)?;
        let water = air.and_then(|air| bot.predict_block(to, air));
        for _ in 0..SCOOP_TICKS {
            bot.next_tick(|_, _| false).await?;
            if full(bot) {
                return Ok(());
            }
        }
        if let Some(water) = water {
            bot.unpredict_block(to, water);
        }
    }
    tracing::debug!(?to, "the poured water stayed");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brakes_to_a_stop_from_any_drift() {
        for i in 0..200 {
            let (speed, dir) = (0.001 + 0.001 * i as f32, i as f32);
            let mut v = [speed * dir.cos(), speed * dir.sin()];
            for _ in 0..12 {
                let push = brake(v).map_or([0.0; 2], |p| p.map(|c| c * AIR_PUSH / p[0].hypot(p[1])));
                v = [v[0] * AIR_KEEP + push[0], v[1] * AIR_KEEP + push[1]];
            }
            assert!(v[0].hypot(v[1]) < 1.2 * STOPPED, "from {speed}: {v:?}");
        }
    }
}
