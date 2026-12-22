//! Live check of digging, bridging, pillaring and gates: builds each course in the sky with
//! commands (needs operator), then runs the navigator through it and prints PASS/FAIL.
//! `cargo run -p acacia-bot --example dig_course -- <server> <name|@account> [x z]`
//! `ONLY=tunnel,bridge` picks courses (`drops`: water-bucket drops from 16 to 24 down, only when named); the courses are built at y 150 around x/z (default 1000).
use std::sync::Arc;
use std::time::Duration;

use acacia_bot::client::auth::{Account, AuthClient, AuthConfig, FileTokenCache};
use acacia_bot::client::Client;
use acacia_bot::pathfind::{Goal, GotoOpts, NavStatus, Navigator};
use acacia_bot::{Bot, BotConfig};

const Y: i32 = 150;
const TIMEOUT: Duration = Duration::from_secs(90);

struct Course {
    name: &'static str,
    /// Commands with `{x}`/`{y}`/`{z}` replaced by the course origin (feet level).
    build: &'static [&'static str],
    /// Goal relative to the origin.
    goal: [i32; 3],
}

const COURSES: &[Course] = &[
    Course {
        name: "tunnel",
        build: &[
            "fill {x-1} {y-1} {z-1} {x+13} {y+2} {z+1} stone",
            "fill {x} {y} {z} {x+3} {y+1} {z} air",
            "fill {x+9} {y} {z} {x+12} {y+1} {z} air",
        ],
        goal: [12, 0, 0],
    },
    Course {
        name: "bridge",
        build: &["fill {x} {y-1} {z} {x+2} {y-1} {z} stone", "fill {x+7} {y-1} {z} {x+10} {y-1} {z} stone"],
        goal: [9, 0, 0],
    },
    // Too wide to leap off a pillar: several blocks bridged in a row.
    Course {
        name: "wide",
        build: &["fill {x} {y-1} {z} {x+2} {y-1} {z} stone", "fill {x+13} {y-1} {z} {x+15} {y-1} {z} stone"],
        goal: [14, 0, 0],
    },
    // Pads off each other's corners.
    Course {
        name: "corner",
        build: &["fill {x-1} {y-1} {z-1} {x} {y-1} {z} stone", "fill {x+6} {y-1} {z+3} {x+8} {y-1} {z+3} stone"],
        goal: [7, 0, 3],
    },
    // Single blocks far apart on the diagonal: bridged corner to corner.
    Course {
        name: "diagonal",
        build: &["fill {x} {y-1} {z} {x} {y-1} {z} stone", "fill {x+9} {y-1} {z+9} {x+10} {y-1} {z+10} stone"],
        goal: [9, 0, 9],
    },
    Course { name: "pillar", build: &["fill {x-1} {y-1} {z-1} {x+1} {y-1} {z+1} stone"], goal: [0, 3, 0] },
    Course {
        name: "gate",
        build: &[
            "fill {x-1} {y-1} {z-1} {x+13} {y+2} {z+1} stone",
            "fill {x} {y} {z} {x+12} {y+1} {z} air",
            "setblock {x+5} {y} {z} fence_gate [\"direction\"=1]",
        ],
        goal: [12, 0, 0],
    },
    // Leaps only (`leap_`): three-gaps up a block each, off single stones, cleared from the last 0.1 before the edge.
    Course {
        name: "leap_climb",
        build: &[
            "fill {x-1} {y-1} {z} {x+6} {y-1} {z} stone",
            "setblock {x+10} {y} {z} stone",
            "setblock {x+14} {y+1} {z} stone",
            "setblock {x+18} {y+2} {z} stone",
            "fill {x+22} {y+3} {z} {x+25} {y+3} {z} stone",
        ],
        goal: [24, 4, 0],
    },
    Course {
        name: "leap_gap4",
        build: &["fill {x-1} {y-1} {z} {x+6} {y-1} {z} stone", "fill {x+11} {y-1} {z} {x+15} {y-1} {z} stone"],
        goal: [13, 0, 0],
    },
    // Off a cliff onto water from the bucket.
    Course { name: "drop5", build: &["fill {x-2} {y-1} {z-1} {x} {y-1} {z+1} stone", "fill {x-2} {y-6} {z-3} {x+8} {y-6} {z+3} stone"], goal: [5, -5, 0] },
    Course { name: "drop12", build: &["fill {x-2} {y-1} {z-1} {x} {y-1} {z+1} stone", "fill {x-2} {y-13} {z-3} {x+8} {y-13} {z+3} stone"], goal: [5, -12, 0] },
    Course { name: "down", build: &["fill {x-1} {y-5} {z-1} {x+1} {y-1} {z+1} stone"], goal: [0, -3, 0] },
    // Round a pillar on the diagonal: a hop that swings out, then a leap turned in the air. Last, for its width in z.
    Course {
        name: "leap_pillar",
        build: &["fill {x-2} {y-1} {z-2} {x+4} {y-1} {z+4} stone", "fill {x+7} {y-1} {z+7} {x+10} {y-1} {z+10} stone", "fill {x+6} {y-1} {z+6} {x+6} {y+2} {z+6} stone"],
        goal: [9, 0, 9],
    },
];

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).try_init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let server = args.first().cloned().unwrap_or_else(|| "127.0.0.1:19190".into());
    let name = args.get(1).cloned().unwrap_or_else(|| "Digger".into());
    let base_x: i32 = args.get(2).map_or(Ok(1000), |s| s.parse())?;
    let base_z: i32 = args.get(3).map_or(Ok(1000), |s| s.parse())?;
    let only: Option<Vec<String>> = std::env::var("ONLY").ok().map(|s| s.split(',').map(str::to_owned).collect());

    let mut builder = Client::builder(&server);
    builder = match name.strip_prefix('@') {
        Some(account) => {
            let auth = Arc::new(AuthClient::new(AuthConfig::default())?);
            let account = Account::new(auth, Arc::new(FileTokenCache::new(".tokens")?), account);
            let (key, credentials) = account.login_credentials().await?;
            builder.online(credentials, key)
        }
        None => builder.offline(&name),
    };
    let mut bot = Bot::connect(builder, BotConfig { physics: true, ..BotConfig::default() }).await?;
    while bot.bedrock().and_then(|b| b.movement()).is_none_or(|m| !m.is_started()) {
        bot.wait_ticks(1).await?;
    }
    println!("spawned as {}", bot.name());

    let mut failed = 0;
    // `drops`: every depth from 16 to 24 (from about 14 down the last tick may cross the whole water).
    if only.as_ref().is_some_and(|o| o.iter().any(|n| n == "drops")) {
        for down in 16..=24 {
            let result = drop(&mut bot, [base_x, Y, base_z - 10 * (down - 15)], down).await;
            failed += i32::from(result.is_err());
            println!("{} drop {down}: {}", if result.is_ok() { "PASS" } else { "FAIL" }, result.unwrap_or_else(|e| e.to_string()));
        }
        println!("unprotected, 10 down: lost {} health", unprotected(&mut bot, [base_x, Y, base_z - 10]).await?);
    }
    for (i, course) in COURSES.iter().enumerate() {
        if only.as_ref().is_some_and(|o| !o.iter().any(|n| n == course.name)) {
            continue;
        }
        let origin = [base_x, Y, base_z + 10 * i as i32];
        match run(&mut bot, course, origin).await {
            Ok(summary) => println!("PASS {}: {summary}", course.name),
            Err(e) => {
                failed += 1;
                println!("FAIL {}: {e}", course.name);
            }
        }
    }
    println!("{failed} failed");
    bot.disconnect().await;
    Ok(())
}

/// A ledge `down` blocks over a floor, to be dropped off.
async fn drop(bot: &mut Bot, at: [i32; 3], down: i32) -> Result<String, Box<dyn std::error::Error>> {
    let floor: &str = format!("fill {{x-2}} {{y-{0}}} {{z-3}} {{x+8}} {{y-{0}}} {{z+3}} stone", down + 1).leak();
    let build = vec!["fill {x-2} {y-1} {z-1} {x} {y-1} {z+1} stone", floor].leak();
    run(bot, &Course { name: "drop", build, goal: [5, -down, 0] }, at).await
}

/// What a fall costs here with no water under it: the drops' check that the server hurts at all.
async fn unprotected(bot: &mut Bot, [x, y, z]: [i32; 3]) -> Result<f32, Box<dyn std::error::Error>> {
    let before = bot.state().player.health;
    bot.command(&format!("/tp @s {x} {} {z}", y + 10));
    bot.wait_ticks(60).await?;
    Ok(before - bot.state().player.health)
}

async fn run(bot: &mut Bot, course: &Course, [x, y, z]: [i32; 3]) -> Result<String, Box<dyn std::error::Error>> {
    let cmd = |bot: &Bot, c: &str| bot.command(&format!("/{}", expand(c, x, y, z)));
    // Park above the course so the chunks load, then clear it and build.
    cmd(bot, "tp @s {x} {y+20} {z}");
    bot.wait_ticks(60).await?;
    cmd(bot, "fill {x-3} {y-6} {z-3} {x+15} {y+6} {z+3} air");
    for c in course.build {
        cmd(bot, c);
    }
    for c in ["clear @s", "give @s diamond_pickaxe", "give @s dirt 64", "give @s water_bucket", "effect @s clear"] {
        cmd(bot, c);
    }
    cmd(bot, "tp @s {x} {y} {z}");
    bot.wait_ticks(60).await?;

    let start = bot.block_position().ok_or("no position")?;
    let [dx, dy, dz] = course.goal;
    let goal = Goal::Block([x + dx, y + dy, z + dz]);
    let mut opts = GotoOpts::default();
    let (drops, leaps) = (course.name.starts_with("drop"), course.name.starts_with("leap"));
    let builds = !drops && !leaps;
    (opts.search.allow_dig, opts.search.allow_bridge, opts.search.allow_water_drops) = (builds, builds, drops);
    let mut health = bot.state().player.health;
    let full = health;
    let mut nav = Navigator::new(goal.clone(), opts);
    let corrections = bot.bedrock().and_then(|b| b.movement()).map_or(0, |m| m.corrections);
    let started = tokio::time::Instant::now();
    let mut worked = 0u32;
    loop {
        if started.elapsed() > TIMEOUT {
            bot.stop_pathing();
            return Err(format!("timed out at {:?} (from {start:?} to {goal:?})", bot.block_position()).into());
        }
        health = health.min(bot.state().player.health);
        match nav.tick(bot).await {
            Ok(NavStatus::Arrived) => break,
            Ok(NavStatus::Working) => worked += 1,
            Ok(_) => {}
            Err(e) => return Err(format!("{e} at {:?} after {} replans", bot.block_position(), nav.replans()).into()),
        }
    }
    let took = started.elapsed().as_secs_f32();
    // The damage and the bucket's refill are the server's to report.
    bot.wait_ticks(20).await?;
    health = health.min(bot.state().player.health);
    let corrections = bot.bedrock().and_then(|b| b.movement()).map_or(0, |m| m.corrections) - corrections;
    let summary = format!(
        "{took:.1}s, {worked} working ticks, {} replans, {corrections} corrections, health {health} of {full}, water bucket {}, at {:?}",
        nav.replans(),
        bot.find_item_named("minecraft:water_bucket").is_some(),
        bot.block_position()
    );
    if health < full { Err(summary.into()) } else { Ok(summary) }
}

/// Replaces `{x}`, `{y+2}`, `{z-1}`, ... with absolute coordinates.
fn expand(template: &str, x: i32, y: i32, z: i32) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let close = open + rest[open..].find('}').expect("unclosed {");
        let expr = &rest[open + 1..close];
        let base = match &expr[..1] {
            "x" => x,
            "y" => y,
            _ => z,
        };
        out.push_str(&(base + expr[1..].parse::<i32>().unwrap_or(0)).to_string());
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out
}
