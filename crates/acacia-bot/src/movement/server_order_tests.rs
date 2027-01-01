//! Freezes and Normal-mode moves from the server, through the packets that carry them.

use acacia_client::proto::packets::{CorrectPlayerMovePrediction, CorrectPlayerMovePredictionPredictionType, MovePlayer, MovePlayerMode, SetEntityData};
use acacia_client::proto::types::{
    EntityProperties, InputData, MetadataDictionaryItem, MetadataDictionaryItemKey, MetadataDictionaryItemType, MetadataDictionaryItemValue, MetadataFlags1,
    Vec2f, Vec3f,
};
use acacia_client::proto::RawPacket;
use acacia_physics::test_world::{TestBlock, TestWorld};

use super::*;
use crate::state::Me;
use crate::state::queries::test_support::raw;

const ME: Me = Me { runtime_entity_id: 1, unique_entity_id: -1 };

fn floor() -> TestWorld {
    let mut w = TestWorld::new();
    w.fill(Some(TestBlock::Stone), [-20, 63, -20], [20, 63, 20]);
    w
}

fn flags(runtime_entity_id: u64, flags: MetadataFlags1) -> RawPacket {
    let item = MetadataDictionaryItem {
        key: MetadataDictionaryItemKey::Flags,
        r#type: MetadataDictionaryItemType::Long,
        legacy_type: 0,
        value: MetadataDictionaryItemValue::Flags(flags),
    };
    raw(&SetEntityData { runtime_entity_id, metadata: vec![item], properties: EntityProperties { ints: vec![], floats: vec![] }, tick: 0 })
}

fn slide_to(feet: [f32; 3]) -> RawPacket {
    raw(&MovePlayer {
        runtime_id: ME.runtime_entity_id as u32,
        position: Vec3f { x: feet[0], y: feet[1] + EYE_HEIGHT, z: feet[2] },
        pitch: 0.0,
        yaw: 0.0,
        head_yaw: 0.0,
        mode: MovePlayerMode::Normal,
        on_ground: true,
        ridden_runtime_id: 0,
        teleport: None,
        tick: 0,
    })
}

fn correction_at(tick: u64, feet: [f32; 3]) -> RawPacket {
    raw(&CorrectPlayerMovePrediction {
        prediction_type: CorrectPlayerMovePredictionPredictionType::Player,
        position: Vec3f { x: feet[0], y: feet[1] + EYE_HEIGHT, z: feet[2] },
        delta: Vec3f { x: 0.0, y: -0.0784, z: 0.0 },
        rotation: Vec2f { x: 0.0, z: 0.0 },
        angular_velocity: None,
        on_ground: true,
        tick,
    })
}

fn walking() -> Movement {
    let mut m = Movement::new();
    m.start([0.5, 64.0, 0.5], 0.0, 0.0);
    m.controls = Controls { forward: 1.0, ..Controls::default() };
    m
}

#[test]
fn no_ai_freezes_the_player_while_the_keys_are_still_sent() {
    let w = floor();
    let mut m = walking();
    m.tick(&w);
    m.apply(&flags(2, MetadataFlags1::NO_AI), &ME).unwrap();
    let before = m.position();
    m.tick(&w);
    assert_ne!(m.position(), before, "another entity's flag");
    m.apply(&flags(1, MetadataFlags1::NO_AI), &ME).unwrap();
    let held = m.position();
    for _ in 0..5 {
        let input = m.tick(&w).unwrap();
        assert!(input.input_data.contains(&InputData::Up));
        assert_eq!((m.position(), input.delta.z), (held, 0.0));
    }
    m.apply(&flags(1, MetadataFlags1(0)), &ME).unwrap();
    m.tick(&w);
    assert_ne!(m.position(), held);
}

#[test]
fn a_freeze_before_movement_starts_holds_from_the_first_tick() {
    let w = floor();
    let mut m = Movement::new();
    m.apply(&flags(1, MetadataFlags1::NO_AI), &ME).unwrap();
    m.start([0.5, 70.0, 0.5], 0.0, 0.0);
    m.tick(&w);
    assert_eq!(m.position(), Some([0.5, 70.0, 0.5]));
}

#[test]
fn a_rewind_keeps_a_later_freeze_and_replays_a_slide() {
    let w = floor();
    let mut m = Movement::new();
    m.start([0.5, 64.0, 0.5], 0.0, 0.0);
    let first = m.tick(&w).unwrap().tick;
    m.apply(&slide_to([6.5, 64.0, 0.5]), &ME).unwrap();
    for _ in 0..3 {
        let input = m.tick(&w).unwrap();
        assert!(!input.input_data.contains(&InputData::HandledTeleport));
    }
    assert_eq!(m.position(), Some([6.5, 64.0, 0.5]));
    m.apply(&flags(1, MetadataFlags1::NO_AI), &ME).unwrap();
    // The slide and the freeze both came after the corrected tick.
    m.apply(&correction_at(first, [0.5, 64.0, 2.5]), &ME).unwrap();
    m.controls.forward = 1.0;
    m.tick(&w);
    assert_eq!(m.position(), Some([6.5, 64.0, 0.5]));
}
