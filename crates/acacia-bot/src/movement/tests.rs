use acacia_client::proto::packets::{ChangeDimension, CorrectPlayerMovePrediction, MovePlayer, MovePlayerMode,CorrectPlayerMovePredictionPredictionType};
use acacia_client::proto::types::{Vec2f, Vec3f};
use acacia_client::proto::RawPacket;

use super::*;
use crate::state::Me;
use crate::state::queries::test_support::raw;

const ME: Me = Me { runtime_entity_id: 1, unique_entity_id: -1 };

fn correction(prediction_type: CorrectPlayerMovePredictionPredictionType, y: f32) -> RawPacket {
    raw(&CorrectPlayerMovePrediction {
        prediction_type,
        position: Vec3f { x: 0.5, y, z: 0.5 },
        delta: Vec3f { x: 0.0, y: 0.0, z: 0.0 },
        rotation: Vec2f { x: 0.0, z: 0.0 },
        angular_velocity: None,
        on_ground: true,
        tick: 0,
    })
}

#[test]
fn vehicle_corrections_do_not_move_the_player() {
    let mut m = Movement::new();
    m.start([0.5, -60.0, 0.5], 0.0, 0.0);
    // BDS corrects a driven boat with its own position; as a player position it is 1.62 too low.
    m.apply(&correction(CorrectPlayerMovePredictionPredictionType::Vehicle, -59.625), &ME).unwrap();
    assert_eq!(m.position(), Some([0.5, -60.0, 0.5]));
    m.apply(&correction(CorrectPlayerMovePredictionPredictionType::Player, -57.0), &ME).unwrap();
    assert_eq!(m.position().map(|p| p[1]), Some(-57.0 - EYE_HEIGHT));
}

/// Sprinting state after sprinting forward with the key, then releasing the key for 10 ticks with forward held.
fn sprinting_after_key_release(mouse_input: bool) -> bool {
    use acacia_physics::test_world::{TestBlock, TestWorld};
    let mut world = TestWorld::new();
    world.fill(Some(TestBlock::Stone), [-5, 63, -5], [5, 63, 100]);
    let mut m = Movement::new();
    m.mouse_input = mouse_input;
    m.start([0.5, 64.0, 0.5], 0.0, 0.0);
    m.controls = Controls { forward: 1.0, sprint: true, ..Controls::default() };
    for _ in 0..10 {
        m.tick(&world);
    }
    assert!(m.sprinting());
    m.controls.sprint = false;
    for _ in 0..10 {
        m.tick(&world);
    }
    m.sprinting()
}

#[test]
fn a_keyboard_sprint_outlasts_its_key_and_a_touch_one_does_not() {
    assert!(sprinting_after_key_release(true));
    assert!(!sprinting_after_key_release(false));
}

#[test]
fn a_dimension_change_stops_the_simulation_until_it_starts_again_standing() {
    let world = acacia_physics::test_world::TestWorld::new();
    let mut m = Movement::new();
    m.start([0.5, -60.0, 0.5], 0.0, 0.0);
    let before = m.tick(&world).unwrap().tick;
    let change = ChangeDimension { dimension: 1, position: Vec3f { x: 30.5, y: 70.0, z: 30.5 }, respawn: false, loading_screen_id: Some(0) };
    m.apply(&raw(&change), &ME).unwrap();
    assert!(!m.is_started() && m.tick(&world).is_none(), "no input from the dimension left");
    // A correction for the old dimension's last inputs must not move the next simulation.
    m.apply(&correction(CorrectPlayerMovePredictionPredictionType::Player, -57.0), &ME).unwrap();
    m.start([30.5, 70.0, 30.5], 0.0, 0.0);
    assert!(m.on_ground(), "BDS carries the standing state over");
    let input = m.tick(&world).unwrap();
    assert_eq!(input.tick, before + 1, "the input tick count goes on");
    // In mid-air the first input falls one tick of gravity, as the server's does.
    let (y, fall) = (input.position.y - EYE_HEIGHT, input.delta.y);
    assert!((y - 69.9216).abs() < 1e-4 && (fall + 0.155232).abs() < 1e-6, "feet {y}, delta {fall}");
}

fn move_player(runtime_id: u64, feet: [f32; 3], yaw: f32, pitch: f32) -> RawPacket {
    raw(&MovePlayer {
        runtime_id: runtime_id as u32,
        position: Vec3f { x: feet[0], y: feet[1] + EYE_HEIGHT, z: feet[2] },
        pitch,
        yaw,
        head_yaw: yaw,
        mode: MovePlayerMode::Teleport,
        on_ground: true,
        ridden_runtime_id: 0,
        teleport: None,
        tick: 0,
    })
}

#[test]
fn a_rotation_only_teleport_turns_the_next_input_and_other_moves_do_not() {
    let world = acacia_physics::test_world::TestWorld::new();
    let mut m = Movement::new();
    m.start([0.5, -60.0, 0.5], 10.0, 5.0);
    m.tick(&world).unwrap();
    let look = |m: &mut Movement| {
        let i = m.tick(&world).unwrap();
        (i.yaw, i.pitch)
    };
    assert_eq!(look(&mut m), (10.0, 5.0));
    // Another player's teleport and our own turn do not touch the look.
    m.apply(&move_player(2, [0.5, -60.0, 0.5], 99.0, 40.0), &ME).unwrap();
    assert_eq!(look(&mut m), (10.0, 5.0));
    m.controls.yaw = 30.0;
    assert_eq!(look(&mut m).0, 30.0);
    // Same position, new rotation.
    let at = m.position().unwrap();
    m.apply(&move_player(ME.runtime_entity_id as u64, at, -120.0, 25.0), &ME).unwrap();
    assert_eq!(look(&mut m), (-120.0, 25.0));
    assert_eq!(look(&mut m), (-120.0, 25.0), "the turn sticks");
}

#[test]
fn a_teleport_before_the_simulation_starts_sets_the_look_it_starts_with() {
    let mut m = Movement::new();
    m.apply(&move_player(ME.runtime_entity_id as u64, [0.5, -60.0, 0.5], 77.0, -12.0), &ME).unwrap();
    assert_eq!((m.controls.yaw, m.controls.pitch), (77.0, -12.0));
}
