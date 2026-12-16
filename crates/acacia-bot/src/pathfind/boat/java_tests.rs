//! A Java leg on synthetic water: planned with Java's exit rule, paddled by the Java boat sim to rest.

use acacia_java_physics::{Blocks as JavaBlocks, Boat};
use acacia_registry::Block;
use acacia_world::BlockRegistry;

use super::exit::Rider;
use super::hull::Hull;
use super::java::JavaHull;
use super::pilot::{BoatOrder, BoatPilot};
use super::plan_leg;
use crate::movement::Controls;
use crate::pathfind::profile::MovementProfile;
use crate::pathfind::terrain::{Blocks, Terrain};

/// Stone to y 0, with water at y -1 and 0 in the channel `0 <= x <= 20`, `|z| <= 3`.
struct Channel;

impl JavaBlocks for Channel {
    fn state(&self, x: i32, y: i32, z: i32) -> Option<u32> {
        let water = (0..=20).contains(&x) && z.abs() <= 3;
        let block = match y {
            -1 | 0 if water => Block::Water,
            ..=0 => Block::Stone,
            _ => Block::Air,
        };
        Some(block.default_state().id())
    }

    fn min_y(&self) -> i32 {
        -64
    }
}

impl Blocks for Channel {
    fn ids(&self, [x, y, z]: [i32; 3]) -> Option<(u32, u32)> {
        Some((self.state(x, y, z)?, 0))
    }
}

#[test]
fn a_java_leg_rests_where_the_rider_steps_onto_the_far_bank() {
    let terrain = Terrain::new(&Channel, BlockRegistry::java());
    let target = [23, 1, 0];
    let mut hull = JavaHull(Boat::new(&Channel, [2.5, 0.6, 0.5], -90.0, false));
    for _ in 0..40 {
        hull.0.tick(&Channel, Default::default());
    }
    let pos = <JavaHull as Hull<Terrain<'_, Channel>>>::pos(&hull);
    let leg = plan_leg(&terrain, [pos[0], pos[2]], 0, target, Rider::Java, MovementProfile::Optimal).expect("leg");
    let planned = leg.exit.expect("a stop by the target");
    assert!(planned[0] > 20.5 && planned[1] == 1.0, "planned exit {planned:?}");
    let mut pilot = BoatPilot::new(&leg, Rider::Java, MovementProfile::Optimal, 2000, 1);
    let mut c = Controls::default();
    for tick in 0..2000 {
        match pilot.tick(&hull, &terrain, &mut c) {
            BoatOrder::Paddle => hull.step([c.strafe, c.forward], &terrain),
            BoatOrder::Arrived => {
                let at = Hull::<Terrain<'_, Channel>>::pos(&hull);
                let feet = Rider::Java.exit(&terrain, at, hull.0.yaw, c.yaw, [0.0; 2]).expect("an exit");
                let off = (feet[0] - 23.5).hypot(feet[2] - 0.5);
                assert!(feet[1] == 1.0 && off < 2.5, "tick {tick}: rests at {at:?}, exits to {feet:?}");
                return;
            }
            BoatOrder::Fail(why) => panic!("{why} at {:?}", hull.0.pos),
        }
    }
    panic!("not arrived");
}
