//! One Java drill on an offline server where the bot is operator (tools/java-drills.sh runs the suite on Paper +
//! Grim): the drill sets itself up by commands, runs its course, then prints
//! `DRILL <name> setbacks <n> check <ok|reason>`; the runner adds Grim's alerts for the same window.
//! `DRILL_BEDROCK=1` joins as a Bedrock player instead, on Geyser (tools/anticheat).
//! `cargo run -p acacia-bot --features java --example java_drill -- <host> <port> <drill> [name]`
mod actions;
mod attrs;
mod back_seats;
mod beds;
mod books;
mod brewing;
mod digging;
mod fishing;
mod boating;
mod flight;
#[path = "../support/forge.rs"]
mod forge;
mod fuzz;
mod signs;
mod camel;
mod creative;
mod control;
mod crowd;
mod drills;
mod inside;
mod lids;
mod minecart;
mod relight;
mod riptide;
mod seat_moves;
mod seats;
mod sizes;

use std::sync::{Arc, Mutex};

use acacia_bot::client::{Client, TransportKind};
use acacia_bot::{Bot, BotConfig, BotEvent, Events};

/// A drill's place on the flat world (surface y -60), clear of the others.
pub const FLOOR: i32 = -61;
const SETTLE_TICKS: u32 = 40;
/// Longer than Grim's 20-tick setback resend: no correction in this window means setup has settled.
const QUIET_TICKS: u32 = 25;
const MAX_QUIET_WAITS: u32 = 6;

pub struct Drill {
    pub bot: Bot,
    pub events: Arc<Mutex<Vec<BotEvent>>>,
    /// Where a drill's second player joins.
    pub server: (String, u16),
}

impl Drill {
    /// Runs `commands`, each a few ticks apart, then lets the setup's teleports land.
    pub async fn setup(&mut self, commands: &[&str]) -> Result<(), String> {
        for c in commands {
            self.bot.command(c);
            self.ticks(3).await?;
        }
        self.ticks(SETTLE_TICKS).await?;
        // Grim sometimes sets back silently after the far setup teleport and resends every 20 ticks until settled.
        for _ in 0..MAX_QUIET_WAITS {
            let before = self.setbacks();
            self.ticks(QUIET_TICKS).await?;
            if self.setbacks() == before {
                break;
            }
        }
        Ok(())
    }

    /// A failed wait, with the connection's close reason when it closed.
    fn why(&self, e: impl std::fmt::Display) -> String {
        match self.bot.disconnect_reason() {
            Some(reason) => format!("{e}: {reason:?}"),
            None => e.to_string(),
        }
    }

    /// `DRILL_TRACE=1` prints the player after every tick.
    pub async fn ticks(&mut self, n: u32) -> Result<(), String> {
        if std::env::var_os("DRILL_TRACE").is_none() {
            let waited = self.bot.wait_ticks(n).await;
            return waited.map_err(|e| self.why(e));
        }
        for _ in 0..n {
            let waited = self.bot.wait_ticks(1).await;
            waited.map_err(|e| self.why(e))?;
            if let Some(j) = self.bot.java() {
                let p = &j.client().movement.player;
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
                let (s, ms) = (now.as_secs() % 86_400, now.subsec_millis());
                let clock = format!("{:02}:{:02}:{:02}.{ms:03}", s / 3600, s / 60 % 60, s % 60);
                println!(
                    "tick {clock} {:.5?} delta {:.5?} ground {} setbacks {} keys {:?} effects {:?}",
                    p.pos, p.delta, p.on_ground, j.setbacks(), p.keys, p.effects
                );
            }
        }
        Ok(())
    }

    /// Holds `forward` (and jump, sprint) for `n` ticks.
    pub async fn walk(&mut self, n: u32, forward: f32, jump: bool, sprint: bool) -> Result<(), String> {
        for _ in 0..n {
            if let Some(c) = self.bot.controls() {
                (c.forward, c.jump, c.sprint) = (forward, jump, sprint);
            }
            self.ticks(1).await?;
        }
        if let Some(c) = self.bot.controls() {
            (c.forward, c.jump, c.sprint) = (0.0, false, false);
        }
        Ok(())
    }

    pub fn feet(&self) -> [f64; 3] {
        let bedrock = || self.bot.bedrock().and_then(|b| b.movement()).and_then(|m| m.position()).map(|p| p.map(f64::from));
        self.bot.java().map(|j| j.client().movement.player.pos).or_else(bedrock).unwrap_or_default()
    }

    pub fn setbacks(&self) -> u32 {
        let bedrock = || self.bot.bedrock().and_then(|b| b.movement()).map(|m| m.corrections);
        self.bot.java().map(|j| j.setbacks()).or_else(bedrock).unwrap_or(0)
    }

    pub fn seen(&self, f: impl Fn(&BotEvent) -> bool) -> bool {
        self.events.lock().unwrap().iter().any(f)
    }
}

impl Drill {
    /// Joins `server` as `name` and waits for the join's teleports to settle.
    pub async fn connect(server: &(String, u16), name: &str) -> Result<Self, String> {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let mut config = BotConfig::default();
        config.events = Events::ALL;
        config.trackers.entities = true;
        config.auto_respawn = true;
        config.event_sink = Some(Arc::new(move |e| sink.lock().unwrap().push(e)));
        let bot = if std::env::var_os("DRILL_BEDROCK").is_some() {
            config.physics = true;
            let builder = Client::builder(format!("{}:{}", server.0, server.1)).offline(name).transport(TransportKind::RakNet);
            Bot::connect(builder, config).await.map_err(|e| e.to_string())?
        } else {
            Bot::connect_java_offline(&server.0, server.1, name, config).await.map_err(|e| e.to_string())?
        };
        let mut d = Drill { bot, events, server: server.clone() };
        d.ticks(SETTLE_TICKS).await?;
        Ok(d)
    }
}

/// `watch`: a staff member off to the side, printing every chat line until the server stops: many anticheats tell
/// only players with the alert permission.
async fn watch(d: &mut Drill) -> Result<(), Box<dyn std::error::Error>> {
    d.bot.command("gamemode spectator @s");
    // One command a line: what turns a plugin's alerts on.
    for command in std::fs::read_to_string("watch.cmds").unwrap_or_default().lines() {
        d.bot.command(command);
        d.ticks(5).await?;
    }
    while d.ticks(2).await.is_ok() {
        for e in d.events.lock().unwrap().drain(..) {
            if let BotEvent::Chat(m) = e {
                println!("{}", m.message.replace('\n', " / "));
            }
        }
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [host, port, drill] = &args[..3] else { return Err("usage: java_drill <host> <port> <drill> [name]".into()) };
    let name = args.get(3).map_or("Driller", String::as_str);
    let mut d = Drill::connect(&(host.clone(), port.parse()?), name).await?;
    if drill == "watch" {
        return watch(&mut d).await;
    }
    let (start, check) = match drills::run(drill, &mut d).await {
        Ok((start, check)) => (start, check),
        Err(e) => (d.setbacks(), Err(e)),
    };
    let check = check.err().unwrap_or_else(|| "ok".into());
    println!("DRILL {drill} setbacks {} check {check}", d.setbacks() - start);
    d.bot.disconnect().await;
    Ok(())
}
