//! What the flight pilot steps and reads of a gliding player, so one pilot flies either edition's physics.

use acacia_physics::{Vec3, WorldView};

use super::tube::{Route, tube_score};
use crate::movement::{Controls, Rollout};

/// A gliding body as the pilot reads it each tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    /// Feet.
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub gliding: bool,
    /// A rocket is still pushing.
    pub boosted: bool,
    pub fall: f32,
    pub h_collision: bool,
}

/// An edition's player simulation, stepped in world `W` by the pilot's rollouts.
pub trait Glider<W: ?Sized>: Clone {
    /// The edition scores tube routes ([`Glider::tube_score`]): cavern flights and the spiral down.
    const TUBES: bool = false;

    fn glide(&self) -> Glide;
    fn step(&mut self, c: &Controls, w: &W);
    /// Pushed by a rocket for `ticks` more ticks (0: none).
    fn set_boost(&mut self, ticks: i64);
    /// [`tube_score`] of holding `pitch` facing `yaw` along `route`.
    fn tube_score(&self, _yaw: f32, _pitch: f32, _route: &Route, _w: &W, _landing: bool) -> f32 {
        f32::INFINITY
    }
}

impl<W: WorldView + ?Sized> Glider<W> for Rollout {
    const TUBES: bool = true;

    fn tube_score(&self, yaw: f32, pitch: f32, route: &Route, w: &W, landing: bool) -> f32 {
        tube_score(self, yaw, pitch, route, w, landing)
    }

    fn glide(&self) -> Glide {
        let st = &self.st;
        Glide {
            pos: st.pos,
            vel: st.vel,
            yaw: st.yaw,
            pitch: st.pitch,
            on_ground: st.on_ground,
            gliding: st.gliding,
            boosted: st.glide_boost_ticks != 0,
            fall: st.fall_distance,
            h_collision: st.collide_x || st.collide_z,
        }
    }

    fn step(&mut self, c: &Controls, w: &W) {
        Rollout::step(self, c, w);
    }

    fn set_boost(&mut self, ticks: i64) {
        self.st.glide_boost_ticks = ticks;
    }
}
