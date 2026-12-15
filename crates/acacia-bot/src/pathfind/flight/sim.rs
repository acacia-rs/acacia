//! A flight flown headless: the pilot's orders become what the server would confirm (the press, a rocket's boost of
//! random length). Used by the synthetic tests and by `examples/fly_sim.rs` on recorded terrain.

use acacia_physics::{BlockPos, PlayerState, Vec3, WorldView};

use super::{FlightPilot, FlyOpts, Order, Surface};
use crate::cadence::splitmix;
use crate::movement::{Controls, Rollout};

/// A world a flight is flown in.
pub trait Scene: WorldView {
    /// Runs `f` with the terrain heights the pilot reads.
    fn with_surface(&self, f: &mut dyn FnMut(&mut dyn Surface));
    /// Moves what the bot has seen to around `at`.
    fn look_from(&self, _at: [f32; 2]) {}
}

#[derive(Debug, Clone, PartialEq)]
pub struct Flown {
    pub feet: Vec3,
    pub ticks: u64,
    pub rockets: u32,
    /// Ticks gliding into a wall.
    pub walls: u32,
    /// Fall distance carried into the touchdown.
    pub fall: f32,
    /// Ticks spent in a liquid (the Nether's is lava).
    pub wet: u32,
    pub failed: Option<String>,
    /// The longest a pilot tick took, ms: live, one over the 50 ms tick delays the inputs.
    pub slowest_ms: f32,
}

impl Flown {
    pub fn off(&self, target: BlockPos) -> f32 {
        (self.feet[0] - (target[0] as f32 + 0.5)).hypot(self.feet[2] - (target[2] as f32 + 0.5))
    }
}

/// Flies from `start` to `target` with `rockets` in the hotbar. `FLIGHT_TRACE=land` prints the last 90 blocks tick
/// by tick, any other value every 25th tick.
pub fn simulate(scene: &impl Scene, start: Vec3, target: BlockPos, opts: FlyOpts, mut rockets: u32, seed: u64) -> Flown {
    let mut pilot = FlightPilot::new(target, opts, seed);
    let mut st = PlayerState::new(start);
    st.equipment.elytra = true;
    let mut live = Rollout::new(st);
    let mut c = Controls::default();
    // A new state is not on the ground until a tick finds it there.
    live.step(&c, scene);
    let trace = std::env::var("FLIGHT_TRACE").ok();
    let mut rng = seed ^ 11;
    let mut flown = Flown { feet: start, ticks: 0, rockets: 0, walls: 0, fall: 0.0, wet: 0, failed: None, slowest_ms: 0.0 };
    let mut pressed = false;
    for tick in 0..20 * 60 * 5 {
        scene.look_from([live.st.pos[0], live.st.pos[2]]);
        let mut order = Order::Fly;
        let began = std::time::Instant::now();
        scene.with_surface(&mut |s| order = pilot.tick(&live, scene, s, rockets, &mut c));
        flown.slowest_ms = flown.slowest_ms.max(began.elapsed().as_secs_f32() * 1000.0);
        let s = &live.st;
        let d = (s.pos[0] - (target[0] as f32 + 0.5)).hypot(s.pos[2] - (target[2] as f32 + 0.5));
        match trace.as_deref() {
            Some("land") if d < 90.0 => println!(
                "t{tick} d {d:6.2} y {:6.2} hz {:.3} vy {:+.3} pitch {:+6.1} fall {:.2} ground {}",
                s.pos[1], s.vel[0].hypot(s.vel[2]), s.vel[1], c.pitch, s.fall_distance, s.on_ground
            ),
            Some(v) if v != "land" && tick % 25 == 0 => println!(
                "t{tick} {order:?} pos {:?} vel {:?} ground {} gliding {} jump {} glide {}", s.pos, s.vel, s.on_ground, s.gliding, c.jump, c.glide
            ),
            _ => {}
        }
        flown.ticks = tick;
        match order {
            Order::Fly => {}
            Order::Open => (c.glide, c.jump, pressed) = (true, true, true),
            Order::Rocket => {
                assert!(rockets > 0, "rocket ordered with none left");
                // A flight-1 rocket's boost: 10 * 2 + rand(6) + rand(7) ticks.
                live.st.glide_boost_ticks = 20 + (splitmix(&mut rng) % 6 + splitmix(&mut rng) % 7) as i64;
                (rockets, flown.rockets) = (rockets - 1, flown.rockets + 1);
            }
            Order::Landed => break,
            Order::Fail(why) => {
                flown.failed = Some(why);
                break;
            }
        }
        let before = live.st.fall_distance;
        live.step(&c, scene);
        if pressed {
            (c.jump, pressed) = (false, false);
        }
        if live.st.gliding && (live.st.collide_x || live.st.collide_z) {
            flown.walls += 1;
            if trace.is_some() {
                println!("wall t{tick} pos {:?} vel {:?} pitch {:+.1} yaw {:.1}", live.st.pos, live.st.vel, c.pitch, c.yaw);
            }
        }
        if scene.block(live.st.pos.map(|v| v.floor() as i32)).liquid.is_some() {
            flown.wet += 1;
            flown.failed = Some(format!("into a liquid at {:?}", live.st.pos));
            break;
        }
        if live.st.on_ground && flown.fall == 0.0 && tick > 5 {
            flown.fall = before;
        }
        if tick + 1 == 20 * 60 * 5 {
            flown.failed = Some("timed out".into());
        }
    }
    flown.feet = live.st.pos;
    flown
}
