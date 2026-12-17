//! The tick-level leap search (`Solver::keyed`) on leaps round a wall's end and past pillars, straight from the
//! solver.

use acacia_physics::BlockPos;

use super::drive::standing;
use super::grid::Grid;
use crate::movement::Controls;
use crate::pathfind::MovementProfile;
use crate::pathfind::detour::Detour;
use crate::pathfind::leap_moves::walled;
use crate::pathfind::solve::Solver;

/// A floor at z -6..=0 from x -12 on with a wall `thick` thick from x 0 across it (as `tests::neos`).
fn wall_course(thick: i32) -> Grid {
    let g = Grid::new();
    g.fill([-12, 0, -6], [thick + 10, 0, 0], "stone").fill([0, 1, -6], [thick - 1, 3, 0], "stone");
    g
}

/// A lane at z 0 up to x 0, a 3×3 pad from `pad` and a three-high pillar at `pillar`, void between.
fn pillar_course(pad: (i32, i32), pillar: (i32, i32)) -> Grid {
    let g = Grid::new();
    g.fill([-6, 0, 0], [0, 0, 0], "stone").fill([pad.0, 0, pad.1], [pad.0 + 2, 0, pad.1 + 2], "stone");
    g.fill([pillar.0, 0, pillar.1], [pillar.0, 3, pillar.1], "stone");
    g
}

/// The keyed leap from standing at `from` to `target`: its ticks and the rollout ticks the search took.
fn keyed(g: &Grid, from: [f32; 3], target: BlockPos) -> (Option<u32>, u64) {
    let t = g.terrain();
    let m = standing(from);
    let start = m.fork().expect("started");
    let mut s = Solver::new(&t, &|_| false, &|_| false, MovementProfile::Optimal, true, Controls::default());
    let field = Detour::clear_of(|c| walled(&t, [target[0], from[1] as i32, target[2]], c, from[1], 1.25));
    let solved = s.keyed(&start, target, target[1] as f32, &field);
    (solved.map(|s| s.ticks), s.ticks)
}

/// From rest three cells back, the search lands neos round walls one and two thick and leaps past a pillar beside
/// the line, each for the cost of a few shape solves.
#[test]
fn lands_round_walls_and_past_pillars() {
    let cases: Vec<(&str, Grid, [f32; 3], BlockPos)> = vec![
        ("neo 1 thick", wall_course(1), [-2.5, 1.0, 0.5], [1, 1, 0]),
        ("neo 1 thick, a cell beyond", wall_course(1), [-2.5, 1.0, 0.5], [2, 1, 0]),
        ("neo 2 thick", wall_course(2), [-2.5, 1.0, 0.5], [2, 1, 0]),
        ("pillar (2,1) past (1,1)", pillar_course((2, 1), (1, 1)), [-1.5, 1.0, 0.5], [2, 1, 1]),
        ("pillar (3,1) past (2,1)", pillar_course((3, 1), (2, 1)), [-1.5, 1.0, 0.5], [3, 1, 1]),
        ("pillar (3,2) past (2,1)", pillar_course((3, 2), (2, 1)), [-1.5, 1.0, 0.5], [3, 1, 2]),
    ];
    for (name, g, from, target) in cases {
        let (ticks, spent) = keyed(&g, from, target);
        eprintln!("{name}: {ticks:?} in {spent} rollout ticks");
        assert!(ticks.is_some_and(|t| t <= 26) && spent < 5000, "{name}: {ticks:?} in {spent}");
    }
}

/// Behind the wall there is no turning in: nothing is found, and the search gives up within its beam.
#[test]
fn gives_up_on_a_landing_behind_the_wall() {
    let (ticks, spent) = keyed(&wall_course(1), [-2.5, 1.0, 0.5], [1, 1, -1]);
    assert!(ticks.is_none() && spent < 5000, "{ticks:?} in {spent}");
}
