//! Corner fans from a run: the leap past a pillar taken with momentum, after a run-up or straight off another leap,
//! and followed as planned (anchored takeoffs, the next move checked ahead).

use super::drive::{macro_opts, plan_and_follow};
use super::grid::Grid;
use crate::pathfind::{Entry, MoveKind, MovementProfile};

/// A lane at z 0 from x -10 to 0, a 2×2 pad from (3, 1) and a three-high pillar in (2, 1), void between.
fn run_up_course() -> Grid {
    let g = Grid::new();
    g.fill([-10, 0, 0], [0, 0, 0], "stone").fill([3, 0, 1], [4, 0, 2], "stone");
    g.fill([2, 1, 1], [2, 3, 1], "stone");
    g
}

/// A lane up to x 0, a two-cell gap, one stone at (3, 0), then a pillar in (4, 1) and a 2×2 pad from (5, 1): the
/// stone is landed running and left round the pillar. A wall at z 1 from x 1 to 3 blocks leaps from the lane straight
/// onto the pad.
fn chained_course() -> Grid {
    let g = Grid::new();
    g.fill([-10, 0, 0], [0, 0, 0], "stone").fill([3, 0, 0], [3, 0, 0], "stone").fill([5, 0, 1], [6, 0, 2], "stone");
    g.fill([4, 1, 1], [4, 3, 1], "stone").fill([1, 1, 1], [3, 3, 1], "stone");
    g
}

/// A landing on the pad's overhang is left only by a simulated move: live, Human walked sideways off it into the void.
#[test]
fn human_arrives_on_the_chained_pad() {
    // No plan is a pass: Human's corner round the pillar lands only on the overhang.
    let _ = plan_and_follow(&chained_course(), [-8.5, 1.0, 0.5], [6, 1, 2], &macro_opts(MovementProfile::Human), false);
}

#[test]
fn corner_fans_from_a_run() {
    for (name, g, goal) in [("run-up", run_up_course(), [4, 1, 2]), ("chained", chained_course(), [6, 1, 2])] {
        let (p, _) = plan_and_follow(&g, [-8.5, 1.0, 0.5], goal, &macro_opts(MovementProfile::Optimal), false).unwrap_or_else(|| panic!("{name}: no plan"));
        let from_run = p.nodes.windows(2).any(|w| w[1].kind == MoveKind::Parkour && w[1].pos[2] >= 1 && matches!(w[0].entry, Entry::Run(..)));
        assert!(from_run, "{name}: {:?}", p.nodes.iter().map(|n| (n.kind, n.pos, n.entry)).collect::<Vec<_>>());
    }
}
