//! Neo jumps: round the end of a wall that blocks the lane, with open air beside it (`leap_moves` "neo").

use super::drive::{PROFILES, macro_opts, plan_and_follow, standing};
use super::grid::Grid;
use super::leaps::leap_and_follow;
use crate::pathfind::{Aim, JumpAt, LeapCtl, MoveKind, MovementProfile, Neo, Perturbation, run};

const START: [f32; 3] = [-0.5, 1.0, 0.5];
/// The steering grid the sweeps search, (ahead, lean, out, past) of [`Neo`].
const AHEADS: [f32; 4] = [0.3, 0.6, 1.0, 1.5];
const LEANS: [f32; 4] = [0.7, 0.75, 0.8, 0.85];
const OUTS: [f32; 4] = [0.0, 0.03, 0.08, 0.15];
const PASTS: [f32; 3] = [-0.3, 0.0, 0.3];

/// A floor at z -6..=0 from x -12 on, and a wall `thick` blocks thick from x 0 across all of it, three high: the only
/// way on is round its end over the void at z 1 (or -7). The floor past the wall is `dy` from the start's.
fn neo_course(thick: i32, dy: i32) -> Grid {
    let g = Grid::new();
    g.fill([-12, 0, -6], [thick - 1, 0, 0], "stone").fill([thick, dy, -6], [thick + 10, dy, 0], "stone");
    g.fill([0, 1, -6], [thick - 1, 3, 0], "stone");
    g
}

/// Every steering in the grid, each with `beyond` cells past the wall's far face (0 or 1).
fn steerings() -> impl Iterator<Item = (i32, [f32; 4])> {
    let grid = AHEADS.into_iter().flat_map(|a| LEANS.into_iter().flat_map(move |l| OUTS.into_iter().flat_map(move |o| PASTS.map(|p| [a, l, o, p]))));
    let grid: Vec<[f32; 4]> = grid.collect();
    (0..=1).flat_map(move |beyond| grid.clone().into_iter().map(move |s| (beyond, s)))
}

/// A neo from rest `back` cells before a wall `thick` thick, landing `beyond` past it and `dy` down or up.
fn neo_leap(thick: i32, back: i32, (beyond, dy): (i32, i32), [ahead, lean, out, past]: [f32; 4], jump: JumpAt, aim: Aim) -> LeapCtl {
    let mut leap = LeapCtl::new([thick + beyond, dy, 0], (1 + dy) as f32, jump, None, aim);
    let (reach, wall) = ((thick + beyond + back) as u8, (back as u8, (back + thick - 1) as u8));
    leap.neo = Some(Neo { lane: (1, 0), side: (0, 1), reach, across: 0, wall, ahead, lean, out, past });
    leap
}

/// How many (steering, jump) land the neo round a wall `thick` thick from rest `back` cells before it.
fn landings(thick: i32, back: i32, dy: i32, profile: MovementProfile) -> usize {
    let g = neo_course(thick, dy);
    let m = standing([0.5 - back as f32, 1.0, 0.5]);
    let jumps = || std::iter::once(JumpAt::Edge).chain((0..=16).map(JumpAt::Tick));
    steerings()
        .flat_map(|(beyond, s)| jumps().map(move |j| (beyond, s, j)))
        .filter(|&(beyond, s, jump)| {
            let mut leap = neo_leap(thick, back, (beyond, dy), s, jump, Aim::new(profile, 0));
            run(&mut m.fork().expect("started"), &mut leap, m.controls, 80, &g.terrain()).landed
        })
        .count()
}

/// Flat, a neo clears a wall one or two thick; three only lands lower down. At full air speed (0.26 blocks a tick)
/// from the last takeoff before the wall, the twelve air ticks to the takeoff's height end at x 3.28 of the 3.3 a
/// three-thick wall needs, before the turn back in.
#[test]
#[ignore = "slow in debug; run in release"]
fn neo_reach_by_rollout() {
    let o = MovementProfile::Optimal;
    for thick in 1..=2 {
        let n: Vec<usize> = (1..=3).map(|back| landings(thick, back, 0, o)).collect();
        eprintln!("{thick}-block neo landings from 1-3 back: {n:?}");
        assert!(n.iter().any(|&k| k > 0), "{thick}-block neo");
    }
    let three: Vec<[usize; 3]> = (1..=6).map(|back| [0, -1, -2].map(|dy| landings(3, back, dy, o))).collect();
    eprintln!("3-block neo landings (flat, one down, two down) from 1-6 back: {three:?}");
    assert!(three.iter().all(|n| n[0] == 0) && three.iter().any(|n| n[1] + n[2] > 0), "{three:?}");
}

/// A neo's takeoff is a one-tick window: no Human neo survives a jump a tick early or late, so the planner offers
/// Human none. If this fails, Human neos became possible.
#[test]
#[ignore = "slow in debug; run in release"]
fn human_cannot_time_a_neo() {
    let profile = MovementProfile::Human;
    for (thick, back) in [(1, 1), (1, 2), (1, 3), (2, 3)] {
        let g = neo_course(thick, 0);
        let m = standing([0.5 - back as f32, 1.0, 0.5]);
        let (mut nominal, mut robust) = (0, 0);
        for (_, s) in steerings().filter(|&(beyond, _)| beyond == 0) {
            for k in 0..=14u8 {
                let lands = |p: &Perturbation| {
                    let jump = JumpAt::Tick((i16::from(k) + i16::from(p.jump)).max(0) as u8);
                    let mut leap = neo_leap(thick, back, (0, 0), s, jump, Aim::new(profile, 0x5eed));
                    leap.aim.bias = p.yaw;
                    let mut r = m.fork().expect("started");
                    r.st.pos[0] -= p.start;
                    run(&mut r, &mut leap, m.controls, 80, &g.terrain()).landed
                };
                if lands(&Perturbation::NOMINAL) {
                    nominal += 1;
                    robust += usize::from(profile.perturbations().iter().all(|p| lands(p)));
                }
            }
        }
        eprintln!("Human {thick}-block neo from {back} back: {nominal} land nominally, {robust} under every perturbation");
        assert_eq!(robust, 0, "Human {thick}-block neo from {back} back");
    }
}

#[test]
fn optimal_neos_round_one_and_two_block_walls() {
    for thick in 1..=3 {
        let g = neo_course(thick, 0);
        for profile in PROFILES {
            let leaps = leap_and_follow(&g, START, [thick + 4, 1, -2], profile);
            eprintln!("{thick}-block neo, {profile:?}: {leaps:?}");
            let neo = leaps.as_ref().is_some_and(|l| l.iter().any(|&(k, p)| k == MoveKind::Parkour && p[0] >= thick && p[2] <= 0));
            assert_eq!(neo, profile == MovementProfile::Optimal && thick <= 2, "{thick}-block neo, {profile:?}");
        }
    }
}

/// With a floor beside the wall, the bot walks round instead (no neo is offered).
#[test]
fn walks_round_a_wall_with_a_floor_beside_it() {
    let g = neo_course(1, 0);
    g.fill([-12, 0, 1], [11, 0, 1], "stone");
    let (path, _) = plan_and_follow(&g, START, [5, 1, -2], &macro_opts(MovementProfile::Optimal), false).expect("plan");
    assert!(path.nodes.iter().all(|n| !(n.kind == MoveKind::Parkour && n.pos[0] == 1 && n.pos[2] == 0)), "{:?}", path.nodes.iter().map(|n| (n.kind, n.pos)).collect::<Vec<_>>());
}
