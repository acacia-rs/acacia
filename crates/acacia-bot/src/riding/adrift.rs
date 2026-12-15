//! The boat a physics bot just got off. BDS moves it on as an empty boat (`boat_tick` without keys: friction twice a
//! tick, x0.81) and carries a player standing flush against its side along (the exit search puts the player there);
//! following it keeps the bot's position with the server's instead of corrected every tick (live 2026-11-11).

use acacia_physics::{self as physics, BoatState};

use crate::world::PhysicsWorld;
use crate::Bot;

/// Ticks a left boat is followed at most.
const FOLLOW_TICKS: u32 = 100;

pub(crate) struct Adrift {
    runtime_id: u64,
    st: BoatState,
    left: u32,
}

impl Adrift {
    pub(super) fn new(runtime_id: u64, st: BoatState) -> Self {
        Self { runtime_id, st, left: FOLLOW_TICKS }
    }
}

impl Bot {
    /// Moves the boat the bot got off on by a tick (the tracked boat takes its pose) and pushes the bot's simulation
    /// out of it.
    pub(crate) fn drift_left_boat(&mut self) {
        let gone = |a: &Adrift| a.left == 0 || self.state.entities.get(a.runtime_id).is_none();
        if self.ride.adrift.as_ref().is_some_and(gone) || self.state.riding.is_riding() {
            self.ride.adrift = None;
        }
        let (Some(a), Some(world), Some(movement)) = (self.ride.adrift.as_mut(), &self.world, &mut self.movement) else { return };
        let (Some(view), Some(registry)) = (world.view(), world.registry()) else { return };
        // The server's boat is a tick ahead of the input it pushes (live: pushes matched one tick late).
        let steps = if a.left == FOLLOW_TICKS { 2 } else { 1 };
        a.left -= 1;
        for _ in 0..steps {
            physics::boat_tick(&mut a.st, [0.0; 2], &PhysicsWorld { view, registry });
        }
        self.state.entities.set_pose(a.runtime_id, a.st.pos, a.st.yaw, 0.0);
        movement.push_out_of(&a.st.bounding_box());
    }
}
