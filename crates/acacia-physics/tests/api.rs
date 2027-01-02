use acacia_physics::test_world::{TestBlock, TestWorld};
use acacia_physics::{Input, Outcome, PlayerState, tick};

fn flat() -> TestWorld {
    let mut w = TestWorld::new();
    w.fill(Some(TestBlock::Stone), [-4, -1, -4], [4, -1, 4]);
    w
}

#[test]
fn idle_on_ground_reports_vanilla_delta() {
    let w = flat();
    let mut st = PlayerState::new([0.5, 0.0, 0.5]);
    st.on_ground = true;
    // Tick 1 starts with zero velocity, so only tick 2 collides vertically.
    tick(&mut st, &Input::default(), &w);
    let out = tick(&mut st, &Input::default(), &w);
    assert_eq!(out.delta, [0.0, -0.0784, 0.0]);
    assert!(out.on_ground && out.vertical_collision && !out.horizontal_collision);
    assert_eq!(out.eye_position, [0.5, 1.62001, 0.5]);
}

#[test]
fn jump_fires_once_and_reports_it() {
    let w = flat();
    let mut st = PlayerState::new([0.5, 0.0, 0.5]);
    st.on_ground = true;
    let jump = Input { jump: true, ..Input::default() };
    assert!(tick(&mut st, &jump, &w).jumped);
    assert!(!tick(&mut st, &jump, &w).jumped);
}

#[test]
fn teleport_is_consumed_next_tick() {
    let w = flat();
    let mut st = PlayerState::new([0.5, 0.0, 0.5]);
    st.queue_teleport([2.5, 0.0, 2.5]);
    let out = tick(&mut st, &Input::default(), &w);
    assert_eq!(out.outcome, Outcome::Teleport);
    assert!(out.teleported);
    assert_eq!((out.position, out.delta), ([2.5, 0.0, 2.5], [0.0; 3]));
}

#[test]
fn a_slide_reaches_its_target_in_three_ticks_and_is_no_teleport() {
    let w = flat();
    let mut st = PlayerState::new([0.5, 0.0, 0.5]);
    st.queue_slide([3.5, 0.0, 0.5], true);
    for x in [1.5, 2.5, 3.5, 3.5] {
        let out = tick(&mut st, &Input::default(), &w);
        assert!((out.position[0] - x).abs() < 1e-5 && !out.teleported, "{:?}", out.position);
    }
    assert!(st.on_ground && st.slide.is_none());
}

#[test]
fn keys_move_the_player_during_a_slide_and_a_teleport_ends_it() {
    let w = flat();
    let mut st = PlayerState::new([0.5, 0.0, 0.5]);
    st.queue_slide([2.5, 0.0, 0.5], true);
    let forward = Input { move_vector: [0.0, 1.0], ..Input::default() };
    assert!(tick(&mut st, &forward, &w).position[2] > 0.5);
    st.queue_teleport([-1.5, 0.0, 0.5]);
    for _ in 0..3 {
        tick(&mut st, &Input::default(), &w);
    }
    assert_eq!(st.pos[0], -1.5);
}

#[test]
fn an_immobile_player_hangs_in_the_air_and_falls_from_rest_once_released() {
    let w = flat();
    let mut st = PlayerState::new([0.5, 5.0, 0.5]);
    for _ in 0..5 {
        tick(&mut st, &Input::default(), &w);
    }
    let at = st.pos;
    st.immobile = true;
    let held = Input { move_vector: [0.0, 1.0], jump: true, ..Input::default() };
    for _ in 0..5 {
        let out = tick(&mut st, &held, &w);
        assert_eq!((out.outcome, out.position, out.delta, out.jumped), (Outcome::Immobile, at, [0.0; 3], false));
    }
    st.immobile = false;
    let fell = at[1] - tick(&mut st, &Input::default(), &w).position[1];
    assert!(fell < 0.08, "{fell}");
}

#[test]
fn correction_rewinds_state() {
    let w = flat();
    let mut st = PlayerState::new([0.5, 3.0, 0.5]);
    st.apply_correction([1.5, 0.0, 1.5], [0.0, -0.0784, 0.0], true);
    let out = tick(&mut st, &Input::default(), &w);
    assert_eq!(out.position, [1.5, 0.0, 1.5]);
    assert!(out.on_ground);
}
