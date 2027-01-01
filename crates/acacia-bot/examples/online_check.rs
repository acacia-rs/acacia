//! Signed-in check of a protocol bump against a local BDS that only takes online NetherNet joins (1.26.70+): joins,
//! walks a square, mines obsidian with a diamond pickaxe, and prints corrections, teleports and the mining time.
//! `cargo run -p acacia-bot --example online_check -- <server> <token dir> <account> <BDS console fifo> [switch]`
//! `switch` signs in with the Switch title, which the cached tokens must be for.
use std::sync::Arc;
use std::time::{Duration, Instant};

use acacia_bot::client::auth::{Account, AuthClient, AuthConfig, FileTokenCache, Title};
use acacia_bot::client::{Client, TransportKind};
use acacia_bot::{Bot, BotConfig};

const USAGE: &str = "usage: online_check <server> <token dir> <account> <BDS console fifo> [switch]";

fn report(bot: &Bot, label: &str) {
    let m = bot.bedrock().and_then(|b| b.movement()).expect("physics bot");
    println!("{label}: pos {:?} corrections {} teleports {}", m.position(), m.corrections, m.teleports);
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [server, tokens, account, console, rest @ ..] = &args[..] else { return Err(USAGE.into()) };
    let title = if rest.iter().any(|a| a == "switch") { Title::NintendoSwitch } else { Title::default() };

    let auth = Arc::new(AuthClient::new(AuthConfig { title, ..AuthConfig::default() })?);
    let account = Account::new(auth, Arc::new(FileTokenCache::new(tokens)?), account.as_str());
    let (key, credentials) = account.login_credentials().await?;
    let builder = Client::builder(server).online(credentials, key).transport(TransportKind::NetherNet);
    let mut bot = Bot::connect(builder, BotConfig { physics: true, ..BotConfig::default() }).await?;
    println!("spawned");
    bot.wait_ticks(80).await?;
    report(&bot, "standing");

    for yaw in [0.0, 90.0, 180.0, -90.0] {
        let c = bot.controls().ok_or("no controls")?;
        (c.forward, c.yaw) = (1.0, yaw);
        bot.wait_ticks(40).await?;
    }
    bot.controls().ok_or("no controls")?.forward = 0.0;
    bot.wait_ticks(20).await?;
    report(&bot, "walked");

    let feet = bot.bedrock().and_then(|b| b.movement()).and_then(|m| m.position()).ok_or("not placed")?;
    let [x, y, z] = [feet[0].floor() as i32, (feet[1] + 0.01).floor() as i32, feet[2].floor() as i32 + 2];
    std::fs::write(console, format!("gamemode survival @a\nclear @a\ngive @a diamond_pickaxe\nsetblock {x} {y} {z} obsidian\n"))?;
    bot.wait_ticks(40).await?;
    bot.select_hotbar(0)?;
    bot.wait_ticks(10).await?;
    let start = Instant::now();
    let result = bot.break_block([x, y, z]).await;
    println!("obsidian: {result:?} in {:.2} s", start.elapsed().as_secs_f32());
    bot.wait_ticks(20).await?;
    std::fs::write(console, format!("testforblock {x} {y} {z} air\n"))?;
    bot.wait_ticks(20).await?;
    report(&bot, "mined");
    bot.close();
    let _ = tokio::time::timeout(Duration::from_secs(3), async { while bot.next().await.is_some() {} }).await;
    Ok(())
}
