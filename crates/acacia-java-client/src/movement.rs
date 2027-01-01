//! Runs the local player's physics and tells the server, as `LocalPlayer.sendChanges` does.

use acacia_java_physics::attributes::{Attribute, Operation};
use acacia_java_physics::{Blocks, Keys, Placement, Player};
use acacia_java_proto::packets::{
    COMMAND_START_FALL_FLYING, COMMAND_START_SPRINTING, COMMAND_STOP_SPRINTING, ClientboundAbilities, Empty, MovePlayerPos, MovePlayerPosRot, MovePlayerRot, MovePlayerStatusOnly,
    PlayerCommand, PlayerInput, PlayerPosition, PlayerRotation, PositionMoveRotation, ServerboundAbilities,
};
use acacia_java_proto::entity::read_lp_vec3;
use acacia_java_proto::{Error as WireError, VarInt, Wire, ids, read_varint};

use crate::entity::seek_data;
use crate::frame::Error;
use crate::join::Client;
use crate::riding::Riding;
use crate::world::{Mover, World};

use ids::play::{clientbound as from, serverbound as to};

const ABILITY_FLYING: u8 = 2;
const ABILITY_MAY_FLY: u8 = 4;
const DATA_SHARED_FLAGS: u8 = 0;
const SERIALIZER_BYTE: i32 = 0;
const FLAG_SPRINTING: u8 = 1 << 3;
const FLAG_SWIMMING: u8 = 1 << 4;
/// `LivingEntity.DATA_LIVING_ENTITY_FLAGS`; bit 4 is the auto spin attack the server sets on a riptide.
const DATA_LIVING_FLAGS: u8 = 8;
const LIVING_SPIN_ATTACK: u8 = 4;
const FLAG_FALL_FLYING: u8 = 1 << 7;
const MIN_MOVE_SQUARED: f64 = 2.0E-4 * 2.0E-4;
const POSITION_REMINDER_TICKS: u32 = 20;

impl Blocks for World {
    fn state(&self, x: i32, y: i32, z: i32) -> Option<u32> {
        self.block([x, y, z])
    }

    fn min_y(&self) -> i32 {
        World::min_y(self)
    }
}

/// What the server was last told, next to the simulated player.
pub struct Movement {
    pub player: Player,
    /// The seat while the player rides; the player's own physics pauses meanwhile.
    pub riding: Option<Riding>,
    /// Server corrections of driven vehicles since joining: [height only, horizontal].
    pub vehicle_corrections: [u32; 2],
    pub health: f32,
    pub food: i32,
    /// Shared-flag updates from the server with the glide on, since joining: one follows an accepted glide start.
    pub glide_echoes: u32,
    sent_keys: Keys,
    sent_sprinting: bool,
    sent_flying: bool,
    sent_gliding: bool,
    sent_pos: [f64; 3],
    sent_rot: [f32; 2],
    sent_on_ground: bool,
    sent_collision: bool,
    position_reminder: u32,
}

impl Default for Movement {
    fn default() -> Self {
        Self {
            player: Player::at([0.0; 3]),
            riding: None,
            vehicle_corrections: [0; 2],
            health: 20.0,
            food: 20,
            glide_echoes: 0,
            sent_keys: Keys::default(),
            sent_sprinting: false,
            sent_flying: false,
            sent_gliding: false,
            sent_pos: [0.0; 3],
            sent_rot: [0.0; 2],
            sent_on_ground: false,
            sent_collision: false,
            position_reminder: 0,
        }
    }
}

/// A teleport packet's change as a [`Placement`].
pub(crate) fn placement(c: &PositionMoveRotation) -> Placement {
    Placement { pos: [c.x, c.y, c.z], delta: [c.delta_x, c.delta_y, c.delta_z], y_rot: c.y_rot, x_rot: c.x_rot }
}

impl Movement {
    /// `setValuesFromPositionPacket` on the player; returns where it put it.
    pub(crate) fn teleported(&mut self, packet: &PlayerPosition) -> Placement {
        let p = &self.player;
        let source = Placement { pos: p.pos, delta: p.delta, y_rot: p.yaw, x_rot: p.pitch };
        let to = source.teleported(&placement(&packet.change), packet.relatives);
        (self.player.pos, self.player.delta, self.player.yaw, self.player.pitch) = (to.pos, to.delta, to.y_rot, to.x_rot);
        to
    }

    /// `handleRotatePlayer`: turns the player where it stands; returns its (yaw, pitch).
    pub(crate) fn turned(&mut self, packet: &PlayerRotation) -> (f32, f32) {
        let p = &mut self.player;
        p.yaw = if packet.relative_y { p.yaw } else { 0.0 } + packet.y_rot;
        p.pitch = (if packet.relative_x { p.pitch } else { 0.0 } + packet.x_rot).clamp(-90.0, 90.0);
        (p.yaw, p.pitch)
    }

    pub(crate) fn apply(&mut self, id: i32, mut input: &[u8], player_id: i32) -> Result<(), WireError> {
        if id == from::SET_ENTITY_MOTION && read_varint(&mut input)? == player_id {
            self.player.delta = read_lp_vec3(&mut input)?;
        } else if id == from::ADD_ENTITY_MOTION && read_varint(&mut input)? == player_id {
            let impulse = read_lp_vec3(&mut input)?;
            (0..3).for_each(|i| self.player.delta[i] += impulse[i]);
        } else if id == from::SET_ENTITY_DATA && read_varint(&mut input)? == player_id {
            let mut living = input;
            if seek_data(&mut living, DATA_LIVING_FLAGS)? == Some(SERIALIZER_BYTE) {
                self.player.spin_attack = u8::read(&mut living)? & LIVING_SPIN_ATTACK != 0;
            }
            self.read_shared_flags(&mut input)?;
        } else if id == from::UPDATE_ATTRIBUTES && read_varint(&mut input)? == player_id {
            self.read_attributes(&mut input)?;
        } else if id == from::PLAYER_ABILITIES {
            let abilities = ClientboundAbilities::read(&mut input)?;
            self.player.flying = abilities.flags & ABILITY_FLYING != 0;
            self.player.may_fly = abilities.flags & ABILITY_MAY_FLY != 0;
            self.player.flying_speed = abilities.flying_speed;
            self.sent_flying = self.player.flying;
        }
        Ok(())
    }

    /// Only the server ends a glide: the client glides on, landed or not, until the shared flags say otherwise.
    /// The sprint and swim flags are overwritten too (not through `setSprinting`, so the speed modifier stays); a
    /// differing sprint flag makes the next tick send a command. Items come in index order, so the flags come first.
    fn read_shared_flags(&mut self, input: &mut &[u8]) -> Result<(), WireError> {
        if u8::read(input)? == DATA_SHARED_FLAGS && read_varint(input)? == SERIALIZER_BYTE {
            let flags = u8::read(input)?;
            self.player.fall_flying = flags & FLAG_FALL_FLYING != 0;
            self.glide_echoes += u32::from(self.player.fall_flying);
            self.player.sprinting = flags & FLAG_SPRINTING != 0;
            self.player.swimming = flags & FLAG_SWIMMING != 0;
        }
        Ok(())
    }

    /// `handleUpdateAttributes`: the server's view replaces the client's, sprint modifier included, so a sprint
    /// toggled within the round trip runs at the echoed speed until the next toggle. Grim predicts the same.
    fn read_attributes(&mut self, input: &mut &[u8]) -> Result<(), WireError> {
        for _ in 0..read_varint(input)? {
            let attribute = Attribute::from_id(read_varint(input)?);
            let base = f64::read(input)?;
            let mut modifiers = Vec::new();
            for _ in 0..read_varint(input)? {
                let id = String::read(input)?;
                let amount = f64::read(input)?;
                if let Some(op) = Operation::from_id(read_varint(input)?) {
                    modifiers.push((id, amount, op));
                }
            }
            if let Some(attribute) = attribute {
                self.player.attributes.sync(attribute, base, &modifiers);
            }
        }
        Ok(())
    }

    /// What a new `LocalPlayer` has sent: nothing, or the old one's input and sprint when its data is kept.
    pub(crate) fn reset_sent(&mut self, kept: Option<(Keys, bool)>) {
        let (keys, sprinting) = kept.unwrap_or_default();
        (self.sent_keys, self.sent_sprinting) = (keys, sprinting);
        (self.sent_flying, self.sent_gliding, self.sent_on_ground, self.sent_collision) = (false, false, false, false);
        (self.sent_pos, self.sent_rot, self.position_reminder) = ([0.0; 3], [0.0; 2], 0);
    }

    fn collision_flags(&self) -> u8 {
        u8::from(self.player.on_ground) | u8::from(self.player.horizontal_collision) << 1
    }
}

fn input_flags(k: Keys) -> u8 {
    [k.forward, k.backward, k.left, k.right, k.jump, k.shift, k.sprint].iter().enumerate().fold(0, |flags, (bit, on)| flags | u8::from(*on) << bit)
}

impl Client {
    /// One client tick: simulates the player with `keys` and sends what changed. Does nothing before the first
    /// teleport or while the player's chunk is missing.
    pub fn step(&mut self, keys: Keys) -> Result<(), Error> {
        // No level while the server reconfigures; queued actions wait for the next one.
        if self.configuring() {
            return Ok(());
        }
        self.tick_profile_key()?;
        self.tick(keys)?;
        // `ClientLevel.update` runs light after the frame's ticks: a block change shows in the next tick's light.
        self.world.update_light();
        // `Minecraft.tick` ends every tick with a level this way, also while the player can't tick.
        self.send(to::CLIENT_TICK_END, &Empty {})
    }

    fn tick(&mut self, keys: Keys) -> Result<(), Error> {
        self.send_actions()?;
        self.apply_release();
        self.world.tick_entities();
        self.tick_loading()?;
        let at = self.movement.player.pos.map(|v| v.floor() as i32);
        if !self.loaded() || !self.world.has_chunk(at) {
            return Ok(());
        }
        // `isImmobile` while dead or asleep; the bed screen holds no keys either.
        let keys = if self.movement.dead() || self.bed().is_some() { Keys::default() } else { keys };
        self.update_status();
        if self.movement.riding.is_some() {
            self.ride_step(keys)?;
        } else {
            let feet = self.movement.player.pos[1];
            self.movement.player.solid_entities = self.world.collision_boxes(Mover::Player { feet }, &[]);
            self.movement.player.solid_entities.extend(self.lids.boxes(&self.world));
            self.spin_targets();
            self.movement.player.tick(&self.world, keys);
            self.push_player();
            self.send_changes()?;
            let me = self.world.player_id;
            for _ in self.world.entities.values().filter(|e| e.attached_to == Some(me)) {
                self.movement.player.firework_boost();
            }
        }
        self.move_lids();
        self.tick_charge();
        let player = &self.movement.player;
        self.pose.position = player.pos;
        self.pose.y_rot = player.yaw;
        self.pose.x_rot = player.pitch;
        Ok(())
    }

    fn send_command(&mut self, action: i32) -> Result<(), Error> {
        self.send_command_with(action, 0)
    }

    pub(crate) fn send_command_with(&mut self, action: i32, data: i32) -> Result<(), Error> {
        let packet = PlayerCommand { entity: VarInt(self.world.player_id), action: VarInt(action), data: VarInt(data) };
        self.send(to::PLAYER_COMMAND, &packet)
    }

    fn send_changes(&mut self) -> Result<(), Error> {
        let (flying, gliding) = (self.movement.player.flying, self.movement.player.fall_flying);
        // Vanilla sends these two from aiStep, so they arrive before the tick's input; Grim's ElytraB relies on it.
        if flying != self.movement.sent_flying {
            self.send(to::PLAYER_ABILITIES, &ServerboundAbilities { flags: if flying { ABILITY_FLYING } else { 0 } })?;
            self.movement.sent_flying = flying;
        }
        if gliding && !self.movement.sent_gliding {
            self.send_command(COMMAND_START_FALL_FLYING)?;
        }
        self.movement.sent_gliding = gliding;
        self.send_keys()?;
        self.send_sprint()?;
        self.send_position()
    }

    /// `PlayerInput` when the keys changed.
    pub(crate) fn send_keys(&mut self) -> Result<(), Error> {
        let keys = self.movement.player.keys;
        if keys != self.movement.sent_keys {
            self.send(to::PLAYER_INPUT, &PlayerInput { flags: input_flags(keys) })?;
            self.movement.sent_keys = keys;
        }
        Ok(())
    }

    pub(crate) fn send_sprint(&mut self) -> Result<(), Error> {
        let sprinting = self.movement.player.sprinting;
        if sprinting != self.movement.sent_sprinting {
            self.send_command(if sprinting { COMMAND_START_SPRINTING } else { COMMAND_STOP_SPRINTING })?;
            self.movement.sent_sprinting = sprinting;
        }
        Ok(())
    }

    fn send_position(&mut self) -> Result<(), Error> {
        let m = &mut self.movement;
        let [x, y, z] = m.player.pos;
        let (y_rot, x_rot) = (m.player.yaw, m.player.pitch);
        let flags = m.collision_flags();
        let moved: f64 = (0..3).map(|a| (m.player.pos[a] - m.sent_pos[a]).powi(2)).sum();
        m.position_reminder += 1;
        let send_pos = moved > MIN_MOVE_SQUARED || m.position_reminder >= POSITION_REMINDER_TICKS;
        let send_rot = m.sent_rot != [y_rot, x_rot];
        let status_changed = m.sent_on_ground != m.player.on_ground || m.sent_collision != m.player.horizontal_collision;
        if send_pos {
            m.sent_pos = m.player.pos;
            m.position_reminder = 0;
        }
        m.sent_rot = [y_rot, x_rot];
        m.sent_on_ground = m.player.on_ground;
        m.sent_collision = m.player.horizontal_collision;
        match (send_pos, send_rot) {
            (true, true) => self.send(to::MOVE_PLAYER_POS_ROT, &MovePlayerPosRot { x, y, z, y_rot, x_rot, flags }),
            (true, false) => self.send(to::MOVE_PLAYER_POS, &MovePlayerPos { x, y, z, flags }),
            (false, true) => self.send(to::MOVE_PLAYER_ROT, &MovePlayerRot { y_rot, x_rot, flags }),
            (false, false) if status_changed => self.send(to::MOVE_PLAYER_STATUS_ONLY, &MovePlayerStatusOnly { flags }),
            (false, false) => Ok(()),
        }
    }
}
