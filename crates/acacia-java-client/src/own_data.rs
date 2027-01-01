//! What the server says about the player itself (`SetEntityData`, `UpdateAttributes`): the client lets it overwrite its
//! own state between ticks, also when it is only the late echo of what the client did.

use acacia_java_physics::attributes::{Attribute, Operation};
use acacia_java_physics::Pose;
use acacia_java_proto::{Error as WireError, Wire, read_varint};

use crate::entity::{NO_GRAVITY, POSE, SERIALIZER_BOOLEAN, SERIALIZER_BYTE, SERIALIZER_POSE, seek_data};
use crate::movement::Movement;

const DATA_SHARED_FLAGS: u8 = 0;
const FLAG_SPRINTING: u8 = 1 << 3;
const FLAG_SWIMMING: u8 = 1 << 4;
const FLAG_FALL_FLYING: u8 = 1 << 7;
/// `LivingEntity.DATA_LIVING_ENTITY_FLAGS`.
const DATA_LIVING_FLAGS: u8 = 8;
const LIVING_SPIN_ATTACK: u8 = 4;

impl Movement {
    pub(crate) fn read_own_data(&mut self, items: &[u8]) -> Result<(), WireError> {
        // Each item is sought from the start: a miss has read past the next one's index.
        let value = |index: u8, serializer: i32| -> Result<Option<&[u8]>, WireError> {
            let mut at = items;
            Ok((seek_data(&mut at, index)? == Some(serializer)).then_some(at))
        };
        if let Some(mut at) = value(DATA_SHARED_FLAGS, SERIALIZER_BYTE)? {
            self.apply_shared_flags(u8::read(&mut at)?);
        }
        if let Some(mut at) = value(NO_GRAVITY, SERIALIZER_BOOLEAN)? {
            self.player.no_gravity = bool::read(&mut at)?;
        }
        if let Some(pose) = value(POSE, SERIALIZER_POSE)?.map(|mut at| read_varint(&mut at)).transpose()?.and_then(own_pose) {
            self.player.pose = pose;
        }
        if let Some(mut at) = value(DATA_LIVING_FLAGS, SERIALIZER_BYTE)? {
            self.player.spin_attack = u8::read(&mut at)? & LIVING_SPIN_ATTACK != 0;
        }
        Ok(())
    }

    /// Only the server ends a glide: the client glides on, landed or not, until the shared flags say otherwise.
    /// The sprint and swim flags are overwritten too (not through `setSprinting`, so the speed modifier stays); a
    /// differing sprint flag makes the next tick send a command.
    fn apply_shared_flags(&mut self, flags: u8) {
        self.player.fall_flying = flags & FLAG_FALL_FLYING != 0;
        self.glide_echoes += u32::from(self.player.fall_flying);
        self.player.sprinting = flags & FLAG_SPRINTING != 0;
        self.player.swimming = flags & FLAG_SWIMMING != 0;
    }

    /// `handleUpdateAttributes`: the server's view replaces the client's, sprint modifier included, so a sprint
    /// toggled within the round trip runs at the echoed speed until the next toggle. Grim predicts the same.
    pub(crate) fn read_own_attributes(&mut self, input: &mut &[u8]) -> Result<(), WireError> {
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
}

/// `Pose` ids a living player takes; its box follows at once and the next tick's end picks the pose anew.
fn own_pose(id: i32) -> Option<Pose> {
    Some(match id {
        0 => Pose::Standing,
        1 => Pose::FallFlying,
        2 => Pose::Sleeping,
        3 => Pose::Swimming,
        4 => Pose::SpinAttack,
        5 => Pose::Crouching,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_servers_pose_and_flags_overwrite_the_players() {
        let mut m = Movement::default();
        m.player.pose = Pose::Swimming;
        m.player.sprinting = true;
        // Shared flags 0, no gravity on, standing, end.
        m.read_own_data(&[0, 0, 0, 5, 8, 1, 6, 20, 0, 0xff]).unwrap();
        assert!(!m.player.sprinting && m.player.no_gravity && m.player.pose == Pose::Standing);
        // A packet of the pose alone leaves the rest.
        m.read_own_data(&[6, 20, 3, 0xff]).unwrap();
        assert!(m.player.no_gravity && m.player.pose == Pose::Swimming);
    }
}
