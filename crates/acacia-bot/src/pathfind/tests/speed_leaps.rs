//! Leaps under a speed effect: rollouts and the jump arc start from the live state's attribute, so a faster bot is
//! offered the wider gaps it clears.

use super::grid::Grid;
use super::search::opts;
use crate::movement::{Movement, Rollout};
use crate::pathfind::{Goal, MoveKind, MovementProfile, Path, SearchOpts, search_from};

/// Speed II: the base attribute 0.1 raised by 20% a level.
const SPEED_II: f32 = 0.14;

fn plan(gap: i32, attribute: Option<f32>) -> Path {
    let g = Grid::new();
    g.fill([-8, 0, -1], [0, 0, 1], "stone").fill([gap + 1, 0, -1], [gap + 6, 0, 1], "stone");
    let mut m = Movement::new();
    m.start([-5.5, 1.0, 0.5], -90.0, 0.0);
    let mut st = m.state().expect("started").clone();
    if let Some(a) = attribute {
        st.set_movement_attribute(a);
    }
    let o = SearchOpts { macros: true, profile: MovementProfile::Optimal, budget: std::time::Duration::from_secs(30), ..opts(true) };
    search_from(&g.terrain(), &Rollout::new(st), &Goal::Block([gap + 3, 1, 0]), &o)
}

#[test]
fn speed_widens_the_gaps_leapt() {
    assert!(!plan(5, None).complete, "a five gap without speed");
    let p = plan(5, Some(SPEED_II));
    assert!(p.complete && p.nodes.iter().any(|n| n.kind == MoveKind::Parkour), "{:?}", p.nodes);
    assert!(!plan(6, Some(SPEED_II)).complete, "a six gap at speed II");
}
