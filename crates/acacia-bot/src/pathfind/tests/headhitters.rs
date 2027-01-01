//! Head-hitters: leaps under a ceiling, which bump it and come down sooner.

use super::drive::{PROFILES, Style, assert_arrived, drive, macro_opts, plan, standing};
use super::grid::Grid;
use super::leaps::{gap_course, leap_and_follow};
use crate::pathfind::{Aim, Goal, JumpAt, LeapCtl, Macro, MoveKind, MovementProfile, PathNode, run};

const START: [f32; 3] = [-0.5, 1.0, 0.5];

/// [`gap_course`] under a ceiling `room` blocks above the feet, overhanging the floor's sides (else a neo leaves
/// from under it round its edge).
fn under_ceiling(gap: i32, room: i32) -> Grid {
    let g = gap_course(gap);
    g.fill([-12, 1 + room, -6], [gap + 14, 1 + room, 6], "stone");
    g
}

/// Under three blocks of headroom gaps up to 3 land, under two only a gap of 1; every landing bumps the ceiling.
#[test]
#[ignore = "slow in debug; run in release"]
fn head_hitter_reach_by_rollout() {
    let mut reach = Vec::new();
    for profile in PROFILES {
        for room in [2, 3] {
            for gap in 1..=4 {
                let g = under_ceiling(gap, room);
                let (mut landed, mut bonked) = (0, 0);
                for back in 0..=2 {
                    let m = standing([-0.5 - back as f32, 1.0, 0.5]);
                    for k in 0..=14 {
                        let mut leap = LeapCtl::new([gap + 1, 0, 0], 1.0, JumpAt::Tick(k), None, Aim::new(profile, 0));
                        let t = run(&mut m.fork().expect("started"), &mut leap, m.controls, 80, &g.terrain());
                        if t.landed {
                            landed += 1;
                            bonked += usize::from(t.bodies.iter().any(|b| b.bonk));
                        }
                    }
                }
                eprintln!("{profile:?} headroom {room} gap {gap}: {landed} land, {bonked} of them bonked");
                assert_eq!(landed, bonked, "{profile:?} headroom {room} gap {gap}");
                reach.push((room, gap, landed > 0));
            }
        }
    }
    assert!(reach.iter().all(|&(room, gap, lands)| lands == (gap <= 3 && (room == 3 || gap == 1))), "{reach:?}");
}

/// The planner leaps them and the follower lands them as predicted.
#[test]
fn leaps_gaps_under_a_ceiling() {
    for (room, gap) in [(2, 1), (3, 1), (3, 2), (3, 3)] {
        let g = under_ceiling(gap, room);
        for profile in PROFILES {
            let leaps = leap_and_follow(&g, START, [gap + 4, 1, 0], profile);
            eprintln!("headroom {room} gap {gap}, {profile:?}: {leaps:?}");
            assert!(leaps.is_some_and(|l| l.iter().any(|&(k, p)| k == MoveKind::Parkour && p[0] > gap)), "headroom {room} gap {gap}, {profile:?}");
        }
    }
}

/// No 45° strafe-jump in Bedrock: forward + strafe is normalised to forward's speed (`motion::move_relative`) and
/// the sprint-jump boost follows the facing, so sprint-hopping turned 45° with strafe held falls behind straight
/// (9% over 40 ticks). Not a move to plan.
#[test]
fn strafing_at_forty_five_degrees_gains_nothing() {
    let g = Grid::floor(-24, 40);
    let along = |strafe: f32, yaw: f32| {
        let mut m = standing([0.5, 1.0, 0.5]);
        let mut r = m.fork().expect("started");
        m.controls = crate::movement::Controls { forward: 1.0, strafe, sprint: true, jump: true, yaw, ..m.controls };
        (0..40).for_each(|_| {
            r.step(&m.controls, &g.terrain());
        });
        r.st.pos[0] - 0.5
    };
    let straight = along(0.0, -90.0);
    // Whichever side the strafe pushes, the best pairing runs along +x.
    let strafed = [(1.0, -45.0), (-1.0, -45.0), (1.0, -135.0), (-1.0, -135.0)].map(|(s, y)| along(s, y)).into_iter().fold(f32::MIN, f32::max);
    eprintln!("40 ticks sprint-hopping +x: straight {straight:.4}, strafed at 45° {strafed:.4}");
    assert!(strafed < straight && strafed > straight * 0.8, "straight {straight}, strafed {strafed}");
}

/// A ceiling two blocks up cuts every single jump short of a 2-gap. Hopping along the run-up under it comes faster
/// than in the open (each bump lands at once, each jump pushes again) and crosses: `Optimal` only (`Solver::hopped`).
#[test]
fn a_two_gap_under_a_ceiling_two_up_takes_a_hopped_run_up() {
    let g = under_ceiling(2, 2);
    let human = plan(&g, &standing(START), &Goal::Block([6, 1, 0]), &macro_opts(MovementProfile::Human));
    assert!(!human.complete && human.nodes.iter().all(|n| n.kind != MoveKind::Parkour), "{:?}", human.nodes);
    let (opts, goal) = (macro_opts(MovementProfile::Optimal), Goal::Block([6, 1, 0]));
    let path = plan(&g, &standing(START), &goal, &opts);
    let hopped = |n: &PathNode| matches!(n.mac, Some(Macro::Leap(l)) if l.hops.is_some());
    assert!(path.complete && path.nodes.iter().any(hopped), "{:?}", path.nodes.iter().map(|n| (n.kind, n.pos)).collect::<Vec<_>>());
    // TODO: it arrives after two re-plans; under a ceiling the hops are not yet followed exactly as planned.
    let o = drive(&g, &mut standing(START), path.nodes, &goal, &opts, Style::default(), |_, _| {});
    assert_arrived(&o, [6, 1, 0]);
}
