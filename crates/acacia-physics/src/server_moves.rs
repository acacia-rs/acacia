//! Moves the server makes: teleports, and the slide of a `MovePlayer` in Normal mode (see README, "Server moves").

use crate::math::Vec3;
use crate::state::PlayerState;
use crate::world::WorldView;

const SLIDE_TICKS: u8 = 3;

/// A Normal-mode `MovePlayer` under way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slide {
    target: Vec3,
    left: u8,
}

impl PlayerState {
    /// Queues a server teleport (feet position); the next `tick` lands there with zero velocity.
    pub fn queue_teleport(&mut self, feet: Vec3) {
        self.pending_teleport = Some(feet);
        self.slide = None;
    }

    /// Queues a slide to `feet` over the next ticks, which move as usual on top of it.
    pub fn queue_slide(&mut self, feet: Vec3, on_ground: bool) {
        self.slide = Some(Slide { target: feet, left: SLIDE_TICKS });
        self.on_ground = on_ground;
    }

    pub(crate) fn step_slide<W: WorldView + ?Sized>(&mut self, world: &W) {
        let Some(Slide { target, left }) = self.slide.take() else { return };
        let starts_unloaded = left == SLIDE_TICKS && {
            let mut there = self.clone();
            there.pos = target;
            !world.is_area_loaded(&there.fresh_box())
        };
        if left == 1 || starts_unloaded {
            self.set_pos(target);
        } else {
            // The client multiplies by the reciprocal; dividing rounds differently.
            let share = 1.0 / f32::from(left);
            self.set_pos(std::array::from_fn(|i| self.pos[i] + (target[i] - self.pos[i]) * share));
            self.slide = Some(Slide { target, left: left - 1 });
        }
        let bb = self.fresh_box();
        self.remember_box(bb);
        self.supporting_block = None;
        self.set_vel([0.0; 3]);
    }
}
