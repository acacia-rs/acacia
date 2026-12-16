//! The Java boat under the shared boat pilot: [`JavaHull`] steps `acacia_java_physics::Boat` over the planner's terrain.

use acacia_java_physics::{Boat, Keys as JavaKeys};
use acacia_physics::Vec3;
use acacia_world::BlockRegistry;

use super::paddler::Paddler;
use super::hull::Hull;
use super::pilot::BoatOrder;
use super::solve::Keys;
use crate::bot::Backend;
use crate::movement::JavaView;
use crate::pathfind::terrain::{Blocks, Palette, Terrain};
use crate::{ActionError, Bot};

#[derive(Debug, Clone)]
pub(crate) struct JavaHull(pub Boat);

impl<B: Blocks, P: Palette + ?Sized> Hull<Terrain<'_, B, P>> for JavaHull {
    fn pos(&self) -> Vec3 {
        self.0.pos.map(|c| c as f32)
    }

    fn vel(&self) -> Vec3 {
        self.0.delta.map(|c| c as f32)
    }

    fn heading(&self) -> f32 {
        self.0.yaw
    }

    fn turn(&self) -> f32 {
        self.0.delta_rotation
    }

    fn water_y(&self) -> i32 {
        // A floating boat's bottom sits inside its water block (`JAVA_FLOAT`).
        self.0.pos[1].floor() as i32
    }

    fn step(&mut self, [strafe, forward]: Keys, w: &Terrain<'_, B, P>) {
        let keys = JavaKeys { forward: forward > 0.0, backward: forward < 0.0, left: strafe > 0.0, right: strafe < 0.0, ..JavaKeys::default() };
        self.0.tick(&JavaView(w.blocks()), keys);
    }
}

impl Bot {
    /// One paddling tick of the Java boat the bot drives; `None` on Bedrock.
    pub(super) fn java_paddle(&mut self, paddler: &mut Paddler, tick: u64) -> Option<Result<BoatOrder, ActionError>> {
        let Backend::Java(java) = &mut self.backend else { return None };
        let boat = java.client.movement.riding.as_ref().and_then(|r| r.driven.as_ref()?.boat()).cloned();
        let Some(boat) = boat else { return Some(Err(ActionError::NotPossible("not driving a boat".into()))) };
        let terrain = Terrain::new(java.client.world.chunks(), BlockRegistry::java());
        Some(paddler.tick(tick, &JavaHull(boat), &terrain, &mut java.controls))
    }
}

#[cfg(test)]
mod tests {
    use acacia_java_physics::Blocks as JavaBlocks;
    use acacia_registry::Block;

    use super::*;
    use crate::pathfind::boat::exit::JAVA_FLOAT;

    /// Still water at y 0 over stone.
    struct Pool;

    impl JavaBlocks for Pool {
        fn state(&self, _: i32, y: i32, _: i32) -> Option<u32> {
            let block = match y {
                -1 => Block::Stone,
                0 => Block::Water,
                _ => Block::Air,
            };
            Some(block.default_state().id())
        }

        fn min_y(&self) -> i32 {
            -64
        }
    }

    #[test]
    fn a_java_boat_floats_at_its_resting_height() {
        let mut boat = Boat::new(&Pool, [0.5, 0.5, 0.5], 0.0, false);
        for _ in 0..200 {
            boat.tick(&Pool, JavaKeys::default());
        }
        assert!((boat.pos[1] as f32 - JAVA_FLOAT).abs() < 1e-3, "floats at {}", boat.pos[1]);
    }

    impl Blocks for Pool {
        fn ids(&self, [x, y, z]: [i32; 3]) -> Option<(u32, u32)> {
            Some((self.state(x, y, z)?, 0))
        }
    }

    #[test]
    fn java_water_floats_a_boat_in_the_planner() {
        let terrain = Terrain::new(&Pool, acacia_world::BlockRegistry::java());
        assert!(crate::pathfind::boat::grid::WaterGrid::new(&terrain, 0).clear(0.5, 0.5, 0.0));
    }
}
