//! Chains of leaps only momentum makes: one-block stones whose gaps no standing start clears, each leap taken
//! straight off the last landing (on its front edge where the next gap needs it) and followed as planned.

use super::drive::{PROFILES, macro_opts, plan_and_follow, standing};
use super::grid::Grid;
use crate::movement::Controls;
use crate::pathfind::solve::{STRAIGHT, Solver};
use crate::pathfind::{Entry, MoveKind, MovementProfile};

/// A lane up to x 0, then one-block stones at x `stones` along z 0 and a landing lane from `end`, void between.
fn stones_course(stones: &[i32], end: i32) -> Grid {
    let g = Grid::new();
    g.fill([-10, 0, 0], [0, 0, 0], "stone").fill([end, 0, 0], [end + 6, 0, 0], "stone");
    for &x in stones {
        g.fill([x, 0, 0], [x, 0, 0], "stone");
    }
    g
}

/// A four-gap off a one-block stone at a run lands from its front edge and from nowhere behind it (`node::EDGE_REACH`).
#[test]
fn a_four_gap_off_a_stone_needs_its_front_edge() {
    let g = stones_course(&[3, 8], 12);
    let t = g.terrain();
    let lands = |x: f32| {
        let mut m = standing([x, 1.0, 0.5]);
        m.tick(&t);
        let mut r = m.fork().expect("started");
        (r.st.pos[0], r.st.vel[0], r.st.sprinting, r.st.on_ground) = (x, 0.28, true, true);
        // The standing tick blocked a sprint start; a body at 0.28 b/t has none.
        r.st.sprint_movement_blocked = false;
        Solver::new(&t, &|_| false, &|_| false, MovementProfile::Optimal, false, Controls::default()).solve(&r, [8, 1, 0], 1.0, false, STRAIGHT).is_ok()
    };
    let landed = [3.5, 3.7, 3.9, 4.1].map(lands);
    assert_eq!(landed, [false, false, true, true]);
}

#[test]
fn leaps_gaps_only_a_run_clears_off_single_stones() {
    // Gaps of 2, 3, 4 then 3 for both profiles; 2, 4, 3 for Optimal. From rest on a stone a three-gap falls short.
    let cases: [(&[i32], i32, &[MovementProfile]); 2] = [(&[3, 7, 12], 16, &PROFILES), (&[3, 8], 12, &[MovementProfile::Optimal])];
    for (stones, end, profiles) in cases {
        let g = stones_course(stones, end);
        for &profile in profiles {
            let (p, _) = plan_and_follow(&g, [-8.5, 1.0, 0.5], [end + 2, 1, 0], &macro_opts(profile), false).unwrap_or_else(|| panic!("{stones:?} {profile:?}: no plan"));
            let on_stones: Vec<_> = p.nodes.iter().filter(|n| stones.contains(&n.pos[0])).map(|n| (n.kind, n.pos, n.entry)).collect();
            eprintln!("{stones:?} {profile:?}: {on_stones:?}");
            assert!(on_stones.iter().all(|&(k, _, e)| matches!(k, MoveKind::Parkour | MoveKind::Hop) && e != Entry::Rest), "{stones:?} {profile:?}");
        }
    }
}
