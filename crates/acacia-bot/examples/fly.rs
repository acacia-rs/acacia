//! Elytra autopilot drill on a strict server-authoritative BDS where the bot is operator: gives an elytra and
//! rockets, then `fly_to` a target `dx`, `dz` from the spawn; prints the corrections, ticks, rockets used and where
//! it landed (docs/pathfind-plan.md "M2: elytra resupply, Mending, Nether").
//! `cargo run -p acacia-bot --example fly -- <server> <name|@account> <dx> <dz> [rockets]`
//! `BEDROCK_PROFILE=human` flies the Human profile; `FLY_ELYTRAS=420,0` gives elytras with those damages (the first
//! is worn: a worn-out one makes the flight swap in the next); `FLY_STOCK=ender|shulker` carries 64 more rockets in a
//! box, restocked from mid-route (give few `rockets`); `FLY_MEND=1` gives the elytras Mending and an XP station.
mod support;

use acacia_bot::pathfind::flight::FlyOpts;
use acacia_bot::pathfind::{Goal, GotoOpts, MovementProfile};
use acacia_bot::XpStation;
use support::{corrections, Error};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).try_init();
    support::watchdog(600);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let server = args.first().cloned().unwrap_or_else(|| "127.0.0.1:19184".into());
    let name = args.get(1).cloned().unwrap_or_else(|| "Flyer".into());
    let num = |i: usize, default: i32| args.get(i).and_then(|v| v.parse().ok()).unwrap_or(default);
    let (dx, dz, rockets) = (num(2, 1000), num(3, 0), num(4, 64));
    let profile = match std::env::var("BEDROCK_PROFILE").as_deref() {
        Ok("human") => MovementProfile::Human,
        _ => MovementProfile::Optimal,
    };
    let (mut bot, _pad) = support::connect(&server, &name).await?;
    let damages = std::env::var("FLY_ELYTRAS").unwrap_or_else(|_| "0".into());
    // Peaceful: mobs (Nether ghasts and blazes, overworld night) are entity avoidance's, not the pilot's.
    let mut cmds = vec!["/gamemode survival @s".to_string(), "/clear @s".into(), "/difficulty peaceful".into()];
    cmds.extend(damages.split(',').map(|d| format!("/give @s elytra 1 {}", d.trim())));
    cmds.push(format!("/give @s firework_rocket {rockets}"));
    for cmd in cmds {
        bot.command(&cmd);
        bot.wait_ticks(4).await?;
    }
    bot.wait_ticks(20).await?;
    let start = bot.block_position().ok_or("no position")?;
    if let Ok(stock) = std::env::var("FLY_STOCK") {
        stock_box(&mut bot, start, &stock).await?;
    }
    let xp_station = match std::env::var("FLY_MEND") {
        Ok(_) => Some(mend_setup(&mut bot, start, damages.split(',').count()).await?),
        Err(_) => None,
    };
    let elytra = bot.state().items.id("minecraft:elytra");
    let damages: Vec<i32> = bot.state().inventory.main.iter().filter(|s| !s.is_empty() && Some(s.network_id) == elytra).map(|s| s.damage()).collect();
    println!("elytra damages carried {damages:?}");
    let nether = std::env::var("FLY_NETHER").is_ok();
    let start = if nether { nether_setup(&mut bot).await? } else { start };
    // In the Nether the target's floor is unknown: the landing takes one under y 72 (`cave_pilot::FLOOR_SCAN`).
    let target = [start[0] + dx, if nether { 64 } else { start[1] }, start[2] + dz];
    let (before, t0) = (corrections(&bot), std::time::Instant::now());
    let opts = FlyOpts { profile, xp_station, ..FlyOpts::default() };
    let result = bot.fly_to(target, opts).await;
    let feet = bot.bedrock().and_then(|b| b.movement()).and_then(|m| m.position()).ok_or("no position")?;
    let off = (feet[0] - (target[0] as f32 + 0.5)).hypot(feet[2] - (target[2] as f32 + 0.5));
    let secs = t0.elapsed().as_secs_f32();
    let rocket = bot.state().items.id("minecraft:firework_rocket");
    println!(
        "{profile:?} {result:?}: {} corrections, {secs:.1} s, landed {off:.2} from {target:?} at {feet:?}, elytra left {:?} s, rockets left {}",
        corrections(&bot) - before,
        bot.elytra_left(),
        bot.state().inventory.main.iter().filter(|s| !s.is_empty() && Some(s.network_id) == rocket).map(|s| u32::from(s.count)).sum::<u32>()
    );
    Ok(())
}

/// `FLY_NETHER`: into the Nether, onto the open cavern floor nearest the origin, with room above and around to
/// take off. Returns the feet cell.
async fn nether_setup(bot: &mut acacia_bot::Bot) -> Result<[i32; 3], Error> {
    bot.command("/execute in nether run tp @s 0.5 64 0.5");
    for _ in 0..1200 {
        if bot.state().player.dimension == 1 && bot.bedrock().and_then(|b| b.movement()).is_some_and(|m| m.is_started()) {
            break;
        }
        bot.wait_ticks(1).await?;
    }
    if bot.state().player.dimension != 1 {
        return Err("no arrival in the Nether".into());
    }
    bot.wait_ticks(100).await?;
    let air = |p: [i32; 3]| bot.block_state(p).is_some_and(|s| s.is_air());
    let room = |[x, y, z]: [i32; 3]| {
        let solid = bot.block_state([x, y, z]).is_some_and(|s| s.is_solid() && !s.name.contains("lava"));
        solid && (1..=10).all(|dy| air([x, y + dy, z])) && [(-3, -3), (3, 3), (-3, 3), (3, -3), (6, 0)].iter().all(|&(dx, dz)| (2..=8).all(|dy| air([x + dx, y + dy, z + dz])))
    };
    let mut best: Option<(i32, [i32; 3])> = None;
    for x in (-48..=48).step_by(2) {
        for z in (-48..=48).step_by(2) {
            for y in 35..90 {
                if best.is_some_and(|(d, _)| d <= x * x + z * z) || !room([x, y, z]) {
                    continue;
                }
                best = Some((x * x + z * z, [x, y + 1, z]));
            }
        }
    }
    let [x, y, z] = best.ok_or("no open cavern floor near the Nether origin")?.1;
    println!("nether start {:?}", [x, y, z]);
    let teleports = bot.bedrock().and_then(|b| b.movement()).map_or(0, |m| m.teleports);
    bot.command(&format!("/tp @s {}.5 {y} {}.5", x, z));
    for _ in 0..200 {
        if bot.bedrock().and_then(|b| b.movement()).is_some_and(|m| m.teleports > teleports) {
            bot.wait_ticks(20).await?;
            return Ok([x, y, z]);
        }
        bot.wait_ticks(1).await?;
    }
    Err("no teleport onto the cavern floor".into())
}

/// `FLY_MEND`: enchants the `elytras` given (hotbar 0..) with Mending and makes an XP station of a chest of bottles o'
/// enchanting beside the bot.
async fn mend_setup(bot: &mut acacia_bot::Bot, [x, y, z]: [i32; 3], elytras: usize) -> Result<XpStation, Error> {
    for slot in 0..elytras as u8 {
        bot.select_hotbar(slot)?;
        bot.wait_ticks(4).await?;
        bot.command("/enchant @s mending");
        bot.wait_ticks(4).await?;
    }
    let chest = [x - 1, y, z];
    for cmd in [format!("/setblock {} {y} {z} chest", chest[0]), format!("/replaceitem block {} {y} {z} slot.container 0 experience_bottle 64", chest[0]), format!("/replaceitem block {} {y} {z} slot.container 1 experience_bottle 64", chest[0])] {
        bot.command(&cmd);
        bot.wait_ticks(4).await?;
    }
    Ok(XpStation { stand: [x, y, z], bottles: Some(chest) })
}

/// `FLY_STOCK=ender` puts 64 rockets in the ender chest and gives one; `shulker` fills a shulker box beside the bot,
/// which the bot breaks and picks up.
async fn stock_box(bot: &mut acacia_bot::Bot, [x, y, z]: [i32; 3], stock: &str) -> Result<(), Error> {
    let cmds = match stock {
        "ender" => vec!["/replaceitem entity @s slot.enderchest 0 firework_rocket 64".to_string(), "/give @s ender_chest".into()],
        // Beside the feet: the drop must land within pickup reach.
        _ => vec![format!("/setblock {} {y} {z} shulker_box", x + 1), format!("/replaceitem block {} {y} {z} slot.container 0 firework_rocket 64", x + 1)],
    };
    for cmd in cmds {
        bot.command(&cmd);
        bot.wait_ticks(4).await?;
    }
    if stock != "ender" {
        bot.break_block([x + 1, y, z]).await?;
        bot.wait_ticks(10).await?;
        bot.goto_with(Goal::Block([x + 1, y, z]), GotoOpts::default()).await?;
        for _ in 0..10 {
            bot.wait_ticks(10).await?;
            // The plain box's item is `undyed_shulker_box`.
            let named = |s: &acacia_bot::state::ItemStack| bot.state().items.name(s.network_id).is_some_and(|n| n.ends_with("shulker_box"));
            if bot.state().inventory.main.iter().any(|s| !s.is_empty() && named(s)) {
                return Ok(());
            }
        }
        return Err("the shulker box was not picked up".into());
    }
    Ok(())
}
