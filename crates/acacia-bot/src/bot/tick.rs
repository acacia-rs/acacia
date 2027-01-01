use acacia_client::proto::packets::PlayerAuthInput;
use acacia_client::proto::types::{Action, InputData};

use crate::spawn::{self, SpawnPacket};
use crate::trace;
use crate::world::PhysicsWorld;
use crate::Bot;

/// Start movement after this long with the spawn chunk loaded even without support below (5 s).
const SPAWN_WAIT_TICKS: u32 = 100;
/// Solid entities this near the feet (blocks) take part in the tick: more than a tick's travel.
const SOLID_REACH: f32 = 4.0;

impl Bot {
    /// The client ticks that came due, then the snapshot, entity moves and a [`crate::BotEvent::Tick`] for a sink
    /// (see [`crate::snapshot`], [`crate::events`]).
    pub(super) fn run_ticks(&mut self, ticks: u32) {
        for _ in 0..ticks {
            match self.backend {
                super::Backend::Bedrock(_) => self.on_tick(),
                #[cfg(feature = "java")]
                super::Backend::Java(_) => self.java_tick(),
            }
        }
        // Nothing to show of an unplaced player: readers would see it at the origin.
        if !self.backend.placed() {
            return;
        }
        self.publish_snapshot(ticks);
        self.events.on_ticks(&self.state, &mut self.out);
        if self.out.is_sink() && self.events.wants(crate::Events::TICKS) {
            self.out.push(crate::BotEvent::Tick);
        }
    }

    /// One Bedrock client tick: scheduled actions, then idle input or the physics simulation.
    pub(super) fn on_tick(&mut self) {
        self.governor.tick(self.backend.movement().and_then(|m| m.setback_age()));
        self.state.entities.advance();
        self.state.environment.tick();
        self.tick_respawn();
        self.tick_reflexes();
        self.tick_survival();
        let Some(b) = self.backend.bedrock_mut() else { return };
        if let Some(sync) = b.sync.tick(&self.state.player) {
            b.client.send(&sync);
        }
        if let Some(subchunks) = &mut b.subchunks {
            let feet = &self.state.player.position;
            for request in subchunks.tick(feet.x, feet.z) {
                b.client.send(&request);
            }
            if let Some(world) = &mut b.world {
                world.follow(feet.x, feet.z);
            }
        }
        let step = b.spawn.tick();
        let me = self.state.player.runtime_entity_id;
        step.before.into_iter().for_each(|p| spawn::send(&b.client, me, p));
        let (standing, simulates) = (b.idle.is_some(), b.movement.is_some());
        if !standing {
            self.play_tick();
        } else if step.input {
            self.idle_tick();
        }
        if let Some(pause) = step.stall {
            self.ticker.stall(pause);
        }
        let Some(b) = self.backend.bedrock_mut() else { return };
        if step.after.contains(&SpawnPacket::Settled) {
            b.sync.spawned();
        }
        step.after.into_iter().for_each(|p| spawn::send(&b.client, me, p));
        if standing && simulates {
            self.start_movement();
        } else if standing {
            // The server is the source of an idle bot's position: nothing to wait for but its acknowledgement.
            self.travel_tick(true);
        }
    }

    /// A physics bot's tick once it has left the loading screen.
    fn play_tick(&mut self) {
        if self.has_physics() && self.state.player.alive && (self.ride_physics_tick() || self.bed_physics_tick()) {
            return;
        }
        self.tick_mining();
        self.physics_tick();
    }

    /// Adds `flag` to the next `PlayerAuthInput` (Bedrock only).
    pub(crate) fn queue_flag(&mut self, flag: InputData) {
        if let Some(b) = self.backend.bedrock_mut() {
            b.queued_flags.push(flag);
        }
    }

    /// Adds the one-tick flags actions queued (gliding, item use) to this tick's input, skipping any it
    /// already carries: BDS drops the player for a `PlayerAuthInput` listing a flag twice.
    pub(crate) fn add_queued_flags(&mut self, input: &mut PlayerAuthInput) {
        let Some(b) = self.backend.bedrock_mut() else { return };
        for flag in b.queued_flags.drain(..) {
            if !input.input_data.contains(&flag) {
                input.input_data.push(flag);
            }
        }
    }

    fn idle_tick(&mut self) {
        let Some(b) = self.backend.bedrock_mut() else { return };
        let Some(idle) = b.idle.as_mut() else { return };
        if let Some(mut input) = idle.tick(&self.state.player, b.spawn.screen_mode()) {
            self.seat_idle_input(&mut input);
            self.add_queued_flags(&mut input);
            self.send_bedrock(&input);
        }
    }

    /// Starts the simulation at the server's position once the terrain there has arrived: at spawn, and
    /// again after each dimension change (dimension.rs).
    fn start_movement(&mut self) {
        let Some(b) = self.backend.bedrock_mut() else { return };
        let (Some(world), Some(movement)) = (&b.world, &mut b.movement) else { return };
        let (Some(view), Some(registry)) = (world.view(), world.registry()) else { return };
        let p = &self.state.player;
        let feet = [p.position.x, p.position.y, p.position.z];
        let travelled = b.travel.is_some();
        let mut placed = if travelled { super::dimension::terrain_arrived(view, feet) } else { crate::world::is_chunk_loaded(view, feet) };
        // Geyser's StartGame position is a placeholder until its first teleport, so wait for ground or
        // liquid near the feet as well as the chunk (or give up waiting when spawned mid-air).
        if placed && !travelled {
            movement.spawn_wait += 1;
            placed = crate::world::has_support_below(view, registry, feet) || movement.spawn_wait >= SPAWN_WAIT_TICKS;
        }
        // The loading screen ends without waiting for terrain: gophertunnel proxies (Oomph) hold every backend
        // packet, chunks included, until SetLocalPlayerAsInitialised.
        placed &= b.spawn.initialized();
        // After the spawn the look is the player's own; the server's is from before the change.
        let (yaw, pitch) = if b.spawned { (movement.controls.yaw, movement.controls.pitch) } else { (p.yaw, p.pitch) };
        if !self.travel_tick(placed) {
            return;
        }
        let Some(b) = self.backend.bedrock_mut() else { return };
        let Some(movement) = &mut b.movement else { return };
        movement.start(feet, yaw, pitch);
        if let Some(r) = &mut b.recorder {
            r.write(&trace::Event::Start { feet, yaw, pitch });
        }
        b.spawned = true;
        if let Some(idle) = b.idle.take() {
            movement.continue_from(&idle, self.state.player.teleports);
        }
    }

    fn physics_tick(&mut self) {
        let elytra = self.wears_elytra();
        if self.backend.movement().is_some_and(|m| !m.is_started()) {
            return self.start_movement();
        }
        self.drift_left_boat();
        let Some(b) = self.backend.bedrock_mut() else { return };
        let (Some(world), Some(movement)) = (&b.world, &mut b.movement) else { return };
        movement.elytra = elytra;
        let (Some(view), Some(registry)) = (world.view(), world.registry()) else { return };
        // Dead players don't move; simulating on would sink or fall away from the server's position.
        if !self.state.player.alive {
            return;
        }
        let worn = crate::movement::equipment::worn(&self.state.inventory, &self.state.items);
        if movement.set_equipment(worn)
            && let Some(r) = &mut b.recorder
        {
            r.write(&trace::Event::Equipment(worn));
        }
        movement.set_abilities(&self.state.player);
        if let Some(feet) = movement.position() {
            let solids = self.state.entities.solid_boxes(feet, SOLID_REACH);
            if let Some(r) = &mut b.recorder {
                r.solids(&solids);
            }
            movement.set_solids(solids);
        }
        let pending = std::mem::take(&mut movement.pending_actions);
        if let Some(mut input) = movement.tick(&PhysicsWorld { view, registry }) {
            if let Some(r) = &mut b.recorder {
                r.input(&input);
            }
            crate::movement::attach_actions(&mut input, pending);
            self.add_queued_flags(&mut input);
            // BDS grants the input's StartFlying only after this action (its handler checks the may-fly rights).
            if input.input_data.contains(&InputData::StartFlying) {
                let me = self.state.player.runtime_entity_id;
                self.send_bedrock(&crate::sleep::player_action(me, Action::StartFlying));
            }
            self.send_bedrock(&input);
        }
    }
}
