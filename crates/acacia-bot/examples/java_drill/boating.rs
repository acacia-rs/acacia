//! `boat` (Optimal) and `boat_human` (Human): `boat_to` across a channel 23 blocks long with a boat from the
//! hotbar: places it, paddles, gets off on the far bank by the target, breaks the boat and picks it up.

use acacia_bot::pathfind::boat::BoatOpts;
use acacia_bot::pathfind::MovementProfile;

use crate::drills::{check, start, Outcome};
use crate::{Drill, FLOOR};

pub const NAMES: &[&str] = &["boat", "boat_human"];

pub async fn run(name: &str, d: &mut Drill, x: i32) -> Outcome {
    let channel = format!("fill {} {} -3 {} {FLOOR} 3 water", x + 2, FLOOR - 1, x + 24);
    let base = start(d, x, &[&channel, "give @s oak_boat"]).await?;
    let target = [x + 27, FLOOR + 1, 0];
    let profile = if name == "boat_human" { MovementProfile::Human } else { MovementProfile::Optimal };
    let crossed = d.bot.boat_to(target, BoatOpts { profile, ..BoatOpts::default() }).await;
    d.ticks(20).await?;
    let feet = d.feet();
    let off = (feet[0] - f64::from(target[0]) - 0.5).hypot(feet[2] - 0.5);
    let state = d.bot.state();
    let boats: u32 = state.inventory.main.iter().filter(|s| state.items.name(s.network_id) == Some("minecraft:oak_boat")).map(|s| u32::from(s.count)).sum();
    let ok = crossed.is_ok() && off <= 1.5 && boats == 1;
    Ok((base, check(ok, || format!("boat_to {crossed:?}, stood {feet:.2?} ({off:.1} off), boats held {boats}"))))
}
