//! A forged `PlayerAuthInput`, for controls that prove a server checks Bedrock movement.

use acacia_bot::proto::packets::{
    PlayerAuthInput, PlayerAuthInputInputMode, PlayerAuthInputInteractionModel, PlayerAuthInputPlayMode,
};
use acacia_bot::proto::types::{Vec2f, Vec3f};

use acacia_bot::Bot;

const AHEAD: f32 = 0.5;
const EYE: f32 = 1.62;

/// Claims a position half a block ahead (+x) of the simulated one; false before movement starts.
pub fn forge(bot: &Bot) -> bool {
    let Some(bedrock) = bot.bedrock() else { return false };
    let Some(movement) = bedrock.movement() else { return false };
    let Some([px, py, pz]) = movement.position() else { return false };
    bedrock.client().send(&PlayerAuthInput {
        pitch: 0.0,
        yaw: -90.0,
        position: Vec3f { x: px + AHEAD, y: py + EYE, z: pz },
        move_vector: Vec2f { x: 0.0, z: 1.0 },
        head_yaw: -90.0,
        input_data: Vec::new(),
        input_mode: PlayerAuthInputInputMode::Touch,
        play_mode: PlayerAuthInputPlayMode::Normal,
        interaction_model: PlayerAuthInputInteractionModel::Touch,
        interact_rotation: Vec2f { x: 0.0, z: 0.0 },
        tick: movement.input_tick() + 1,
        delta: Vec3f { x: AHEAD, y: 0.0, z: 0.0 },
        transaction: None,
        item_stack_request: None,
        block_action: None,
        vehicle_rotation: None,
        predicted_vehicle: None,
        analogue_move_vector: Vec2f { x: 0.0, z: 0.0 },
        camera_orientation: Vec3f { x: 1.0, y: 0.0, z: 0.0 },
        raw_move_vector: Vec2f { x: 0.0, z: 1.0 },
    })
}
