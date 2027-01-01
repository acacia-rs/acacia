//! Walks a key script on an offline server for the anticheat gate (tools/grim-gate.sh):
//! `java_gate <host> <port> <settle_seconds> <glider:0|1> [steps]`. Steps are xkeys.py's: `w=3`, `Control_L+w=2`,
//! `wait=1`, `down=w`, `up=w`, `look=dx,dy`, plus `dig=N`: dig the block underfoot, finishing on the Nth tick after
//! the start; mouse and hotbar steps only pass the time.
use std::time::Duration;

use acacia_java_client::Client;
use acacia_java_physics::Keys;
use acacia_java_proto::actions::Direction;
use acacia_java_proto::ids;
use tokio::time::{Instant, timeout_at};

const TICK: Duration = Duration::from_millis(50);
const LOOK_TICKS: u32 = 10;
/// Degrees per pixel at the default sensitivity.
const DEGREES_PER_PIXEL: f32 = 0.15;

fn press(keys: &mut Keys, name: &str, on: bool) {
    match name {
        "w" => keys.forward = on,
        "s" => keys.backward = on,
        "a" => keys.left = on,
        "d" => keys.right = on,
        "space" => keys.jump = on,
        "Shift_L" => keys.shift = on,
        "Control_L" => keys.sprint = on,
        _ => {}
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Dig {
    None,
    Start,
    Continue,
    Stop,
}

#[derive(Clone, Copy)]
struct Tick {
    keys: Keys,
    turn: [f32; 2],
    dig: Dig,
}

impl Tick {
    fn held(keys: Keys) -> Self {
        Tick { keys, turn: [0.0; 2], dig: Dig::None }
    }
}

fn expand(steps: &[String]) -> Vec<Tick> {
    let mut held = Keys::default();
    let mut ticks = Vec::new();
    for step in steps {
        let (name, value) = step.split_once('=').expect("step is name=value");
        let seconds = value.parse::<f32>().ok();
        let count = seconds.map_or(1, |s| ((s * 20.0).round() as usize).max(1));
        match name {
            "down" => press(&mut held, value, true),
            "up" => press(&mut held, value, false),
            "look" => {
                let (dx, dy) = value.split_once(',').expect("look=dx,dy");
                let per_tick = |pixels: &str| pixels.parse::<f32>().expect("pixels") * DEGREES_PER_PIXEL / LOOK_TICKS as f32;
                ticks.extend(std::iter::repeat_n(Tick { turn: [per_tick(dx), per_tick(dy)], ..Tick::held(held) }, LOOK_TICKS as usize));
            }
            "dig" => {
                let n: usize = value.parse().expect("dig=ticks");
                ticks.push(Tick { dig: Dig::Start, ..Tick::held(held) });
                ticks.extend(std::iter::repeat_n(Tick { dig: Dig::Continue, ..Tick::held(held) }, n.saturating_sub(1)));
                ticks.push(Tick { dig: Dig::Stop, ..Tick::held(held) });
            }
            _ => {
                let mut keys = held;
                name.split('+').for_each(|k| press(&mut keys, k, true));
                ticks.extend(std::iter::repeat_n(Tick::held(keys), count));
            }
        }
    }
    ticks
}

/// `MultiPlayerGameMode`'s order: actions before the player's tick, a punch with each.
fn dig(client: &mut Client, step: Dig, pos: [i32; 3]) -> Result<(), acacia_java_client::Error> {
    match step {
        Dig::None => return Ok(()),
        Dig::Start => drop(client.start_destroy(pos, Direction::Up, false)?),
        Dig::Continue => {}
        Dig::Stop => {
            client.stop_destroy(pos, Direction::Up)?;
            println!("dug {pos:?}");
        }
    }
    client.punch()
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let settle = (args[2].parse::<f32>()? * 20.0) as usize;
    let cheat = std::env::var("ACACIA_GATE_CHEAT").unwrap_or_default();
    let mut client = Client::join_offline(&args[0], args[1].parse()?, "AcaciaGate").await?;
    client.movement.player.has_glider = args[3] == "1";
    if let Ok(text) = std::env::var("ACACIA_GATE_SAY") {
        client.chat(&text)?;
        client.command(&format!("say {text}"))?;
    }
    let mut script = vec![Tick::held(Keys::default()); settle];
    script.extend(expand(&args[4..]));
    let (mut corrections, total) = (0, script.len());
    let mut next = Instant::now() + TICK;
    let mut at = 0;
    while at < total {
        match timeout_at(next, client.next()).await {
            Ok(packet) => {
                let packet = packet?;
                if packet.id == ids::play::clientbound::PLAYER_POSITION && at > settle {
                    corrections += 1;
                    println!("server moved the bot at tick {at} to {:?}", client.pose.position);
                }
            }
            Err(_) => {
                let tick = script[at];
                let player = &mut client.movement.player;
                player.yaw += tick.turn[0];
                player.pitch = (player.pitch + tick.turn[1]).clamp(-90.0, 90.0);
                let underfoot = player.pos.map(|c| c.floor() as i32);
                dig(&mut client, tick.dig, [underfoot[0], underfoot[1] - 1, underfoot[2]])?;
                client.step(tick.keys)?;
                // Control runs: prove the gate can fail. `hover` holds its height in the air, `timer` plays a
                // tenth too fast, anything else is a growing speed hack.
                if at > settle {
                    let player = &mut client.movement.player;
                    match cheat.as_str() {
                        "" => {}
                        "hover" if !player.on_ground && player.delta[1] < 0.0 => player.delta[1] = 0.0784,
                        "hover" => {}
                        "timer" if at % 10 == 0 => client.step(tick.keys)?,
                        "timer" => {}
                        _ => (player.delta[0], player.delta[2]) = (player.delta[0] * 1.3, player.delta[2] * 1.3),
                    }
                }
                at += 1;
                // No catch-up bursts after a stall: Grim's TimerLimit counts them.
                next = (next + TICK).max(Instant::now());
            }
        }
    }
    println!("finished at {:?} after {total} ticks, {corrections} server corrections", client.pose.position);
    Ok(())
}
