//! Corner jumps: round a blocked cell onto the cell beside the lane, a neo landing one across (`leap_moves`).

use super::drive::PROFILES;
use super::grid::Grid;
use super::leaps::leap_and_follow;
use crate::pathfind::MoveKind;

/// Two cells of run-up behind: from the lane's end Human first walks back, and arriving there still moving back
/// its leap start diverges (one re-plan, seed 1), a start problem rather than the corner's.
const START: [f32; 3] = [-2.5, 1.0, 0.5];

/// A one-wide lane at z 0 up to x 0 and another at z 1 from x 2 on, void between; `pillar`: a three-high stone
/// column in cell (1, 0), which every leap's straight line from the first lane onto the second passes through.
fn corner_course(pillar: bool) -> Grid {
    let g = Grid::new();
    g.fill([-4, 0, 0], [0, 0, 0], "stone").fill([2, 0, 1], [6, 0, 1], "stone");
    if pillar {
        g.fill([1, 1, 0], [1, 3, 0], "stone");
    }
    g
}

#[test]
fn curves_round_a_pillar_on_the_diagonal() {
    for pillar in [false, true] {
        let g = corner_course(pillar);
        for profile in PROFILES {
            let leaps = leap_and_follow(&g, START, [5, 1, 1], profile);
            eprintln!("pillar {pillar}, {profile:?}: {leaps:?}");
            let over = leaps.as_ref().is_some_and(|l| l.iter().any(|&(k, p)| k == MoveKind::Parkour && p[0] >= 2 && p[2] == 1));
            assert!(over, "pillar {pillar}, {profile:?}: {leaps:?}");
        }
    }
}
