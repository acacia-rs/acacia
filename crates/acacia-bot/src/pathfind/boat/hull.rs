//! What a boat leg steps and reads of the boat it drives, so one pilot paddles either edition's boat.

use acacia_physics::{BoatState, Vec3, WorldView, boat_tick};

use super::grid::water_level;
use super::solve::Keys;

/// An edition's driven boat, stepped in world `W` by the pilot's rollouts.
pub trait Hull<W: ?Sized>: Clone {
    /// Centre, at the edition's reported height.
    fn pos(&self) -> Vec3;
    fn vel(&self) -> Vec3;
    /// Where the bow points, as a player's yaw (degrees, unwrapped).
    fn heading(&self) -> f32;
    /// Degrees a tick the heading turns.
    fn turn(&self) -> f32;
    /// The water block level the boat floats on.
    fn water_y(&self) -> i32;
    fn step(&mut self, keys: Keys, w: &W);
}

impl<W: WorldView + ?Sized> Hull<W> for BoatState {
    fn pos(&self) -> Vec3 {
        self.pos
    }

    fn vel(&self) -> Vec3 {
        self.vel
    }

    fn heading(&self) -> f32 {
        // The bow points 90° left of a Bedrock boat's yaw.
        self.yaw - 90.0
    }

    fn turn(&self) -> f32 {
        self.yaw_vel
    }

    fn water_y(&self) -> i32 {
        water_level(self.pos[1])
    }

    fn step(&mut self, keys: Keys, w: &W) {
        boat_tick(self, keys, w);
    }
}
