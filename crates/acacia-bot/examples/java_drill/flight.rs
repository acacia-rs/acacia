//! `fly`: `fly_to` 120 blocks south over the flat world with an elytra and rockets from the ground: takes off,
//! cruises, lands within the radius and takes no fall damage.

use acacia_bot::pathfind::flight::FlyOpts;

use crate::drills::{check, start, Outcome};
use crate::{Drill, FLOOR};

pub const NAMES: &[&str] = &["fly"];

const DISTANCE: i32 = 120;

pub async fn run(d: &mut Drill, x: i32) -> Outcome {
    let base = start(d, x, &["give @s elytra", "give @s firework_rocket 16"]).await?;
    let target = [x, FLOOR + 1, DISTANCE];
    let opts = FlyOpts::default();
    let flown = d.bot.fly_to(target, opts.clone()).await;
    d.ticks(20).await?;
    let feet = d.feet();
    let off = (feet[0] - f64::from(x) - 0.5).hypot(feet[2] - f64::from(DISTANCE) - 0.5);
    let health = d.bot.state().player.health;
    let ok = flown.is_ok() && off <= f64::from(opts.land_radius) + 1.0 && health >= 20.0;
    Ok((base, check(ok, || format!("fly_to {flown:?}, landed {feet:.2?} ({off:.1} off), health {health}"))))
}
