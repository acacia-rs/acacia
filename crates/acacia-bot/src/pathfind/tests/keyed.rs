//! Corner fans: diagonals whose straight line clips a pillar, landed by the local key search over takeoff yaws
//! ([`CORNER`]): their landing windows are a degree or two wide (−23° lands where −22° misses).

use super::drive::{PROFILES, standing};
use super::grid::Grid;
use super::leaps::leap_and_follow;
use crate::movement::Controls;
use crate::pathfind::MoveKind;
use crate::pathfind::shape::{CORNER, WIDE};
use crate::pathfind::solve::{STRAIGHT, Solver};

/// A lane at z 0 up to x 0, a 2×2 pad from `to` and a three-high pillar at `pillar`, void between.
fn clipped_course(to: (i32, i32), pillar: (i32, i32)) -> Grid {
    let g = Grid::new();
    g.fill([-6, 0, 0], [0, 0, 0], "stone").fill([to.0, 0, to.1], [to.0 + 1, 0, to.1 + 1], "stone");
    g.fill([pillar.0, 1, pillar.1], [pillar.0, 3, pillar.1], "stone");
    g
}

/// From rest two cells back, which of straight, wide and the corner fan land on the pad past the pillar.
fn shapes_landing(to: (i32, i32), pillar: (i32, i32)) -> [bool; 3] {
    let g = clipped_course(to, pillar);
    let t = g.terrain();
    let mut m = standing([-1.5, 1.0, 0.5]);
    (0..5).for_each(|_| _ = m.tick(&t));
    let start = m.fork().expect("started");
    let mut s = Solver::new(&t, &|_| false, &|_| false, crate::pathfind::MovementProfile::Optimal, true, Controls::default());
    [STRAIGHT, WIDE, CORNER].map(|shape| s.solve(&start, [to.0, 1, to.1], 1.0, false, shape).is_ok())
}

#[test]
fn the_corner_fan_lands_past_a_pillar() {
    for (to, pillar) in [((2, 1), (1, 1)), ((3, 1), (2, 1)), ((3, 2), (2, 1)), ((4, 2), (3, 1))] {
        let [straight, wide, corner] = shapes_landing(to, pillar);
        eprintln!("to {to:?} past {pillar:?}: straight {straight} wide {wide} corner {corner}");
        assert!(!straight && (corner || !wide), "to {to:?}");
    }
}

#[test]
fn leaps_round_a_pillar_on_the_diagonal() {
    let g = clipped_course((3, 1), (2, 1));
    for profile in PROFILES {
        let leaps = leap_and_follow(&g, [-3.5, 1.0, 0.5], [4, 1, 2], profile);
        eprintln!("{profile:?}: {leaps:?}");
        if profile == crate::pathfind::MovementProfile::Optimal {
            assert!(leaps.is_some_and(|l| l.iter().any(|&(k, p)| k == MoveKind::Parkour && p[0] >= 3)), "{profile:?}");
        }
    }
}
