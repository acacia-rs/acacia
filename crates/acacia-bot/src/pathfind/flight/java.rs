//! [`Bot::fly_to`] on Java: the Java player as the pilot's [`Glider`], boosted by the rockets the client sees on it.

use std::collections::HashMap;

use acacia_java_client::Chunks;
use acacia_world::BlockRegistry;

use super::glider::{Glide, Glider};
use super::pilot::{FlightPilot, Order, ROCKET_TICKS};
use super::surface::{HURTS, Surface};
use crate::bot::Backend;
use crate::movement::{Controls, JavaSim, JavaView, Sim};
use crate::pathfind::{Blocks, Palette, Terrain};
use crate::Bot;

/// Ticks a used rocket may take to show up on the player before the pilot may want another.
const ROCKET_PENDING: u64 = 10;

/// The Java player and the rocket ticks left on it; a rocket pushes after the player's tick, as the client ticks it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct JavaGlider {
    pub sim: JavaSim,
    pub boost: i64,
}

impl<B: Blocks, P: Palette + ?Sized> Glider<Terrain<'_, B, P>> for JavaGlider {
    fn glide(&self) -> Glide {
        let (p, body) = (&self.sim.0, self.sim.body());
        Glide {
            pos: body.pos,
            vel: body.vel,
            yaw: p.yaw,
            pitch: p.pitch,
            on_ground: p.on_ground,
            gliding: p.fall_flying,
            boosted: self.boost > 0,
            fall: body.fall,
            h_collision: p.horizontal_collision,
        }
    }

    fn step(&mut self, c: &Controls, w: &Terrain<'_, B, P>) {
        self.sim.step_in(c, &JavaView(w.blocks()));
        if self.boost > 0 {
            self.boost -= 1;
            self.sim.0.firework_boost();
        }
    }

    fn set_boost(&mut self, ticks: i64) {
        self.boost = ticks;
    }
}

/// Boost ticks left on the live player: a rocket is not seen until the server's entity arrives.
fn live_boost(since_rocket: Option<u64>, attached: usize) -> i64 {
    match (since_rocket, attached) {
        (Some(t), 0) if t < ROCKET_PENDING => ROCKET_TICKS,
        (_, 0) => 0,
        (Some(t), _) => (ROCKET_TICKS - t as i64).max(1),
        (None, _) => ROCKET_TICKS / 2,
    }
}

/// Column tops straight from the Java chunks, kept for one tick's rollouts.
struct JavaSurface<'a> {
    chunks: &'a Chunks,
    tops: HashMap<(i32, i32), Option<i32>>,
}

impl Surface for JavaSurface<'_> {
    fn top(&mut self, x: i32, z: i32) -> Option<i32> {
        *self.tops.entry((x, z)).or_insert_with(|| self.chunks.top(x, z))
    }

    fn landable(&mut self, x: i32, z: i32) -> bool {
        let Some(y) = self.top(x, z).filter(|&y| y != i32::MIN) else { return false };
        let Some(s) = self.chunks.block([x, y, z]).and_then(|id| BlockRegistry::java().get(id)) else { return false };
        s.is_solid() && !s.is_liquid() && !s.kind().is_some_and(|k| HURTS.contains(&k))
    }
}

impl Bot {
    /// One pilot tick from the live Java player; `None` on Bedrock.
    pub(super) fn java_flight_order(&mut self, pilot: &mut FlightPilot, rockets: u32) -> Option<Order> {
        let Backend::Java(java) = &mut self.backend else { return None };
        let java = &mut **java;
        let world = &java.client.world;
        let attached = world.entities.values().filter(|e| e.attached_to == Some(world.player_id)).count();
        let glider = JavaGlider { sim: JavaSim(java.client.movement.player.clone()), boost: live_boost(pilot.since_rocket(), attached) };
        let terrain = Terrain::new(world.chunks(), BlockRegistry::java());
        let mut surface = JavaSurface { chunks: world.chunks(), tops: HashMap::new() };
        Some(pilot.tick(&glider, &terrain, &mut surface, rockets, &mut java.controls))
    }
}

#[cfg(test)]
mod tests {
    use acacia_java_physics::Player;
    use acacia_registry::Block;

    use super::*;
    use crate::pathfind::flight::FlyOpts;

    const GROUND: i32 = -61;

    struct Floor;

    impl Blocks for Floor {
        fn ids(&self, [_, y, _]: [i32; 3]) -> Option<(u32, u32)> {
            let block = if y <= GROUND { Block::Stone } else { Block::Air };
            Some((block.default_state().id(), Block::Air.default_state().id()))
        }
    }

    impl Surface for Floor {
        fn top(&mut self, _: i32, _: i32) -> Option<i32> {
            Some(GROUND)
        }

        fn landable(&mut self, _: i32, _: i32) -> bool {
            true
        }
    }

    #[test]
    fn a_takeoff_rocket_still_on_its_way_is_flown_climbing() {
        // Live: the glide opened at a standing jump's top, the takeoff rocket used, its entity not yet arrived.
        let mut player = Player::at([0.5, -58.897, 0.526]);
        (player.delta, player.fall_flying, player.has_glider, player.yaw) = ([0.0, -0.0662, 0.0139], true, true, -90.0);
        let terrain = Terrain::new(Floor, BlockRegistry::java());
        let mut pilot = FlightPilot::new([0, GROUND + 1, 120], FlyOpts::default(), 7);
        let mut c = Controls { yaw: -90.0, ..Controls::default() };
        let mut glider = JavaGlider { sim: JavaSim(player), boost: 0 };
        assert_eq!(pilot.tick(&glider, &terrain, &mut Floor, 16, &mut c), Order::Rocket);
        glider.step(&c, &terrain);
        glider.boost = live_boost(pilot.since_rocket(), 0);
        pilot.tick(&glider, &terrain, &mut Floor, 15, &mut c);
        assert!(c.pitch < 0.0, "pitch {}", c.pitch);
    }

    #[test]
    fn a_used_rocket_counts_until_it_has_come_and_gone() {
        assert_eq!(live_boost(None, 0), 0);
        assert_eq!(live_boost(Some(2), 0), ROCKET_TICKS);
        assert_eq!(live_boost(Some(5), 1), ROCKET_TICKS - 5);
        assert_eq!(live_boost(Some(40), 1), 1);
        assert_eq!(live_boost(Some(30), 0), 0);
    }
}
