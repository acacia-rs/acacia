//! Boat legs into unloaded water ("sail on, land late"): the search ends its path afloat at the loaded water's edge
//! nearest the goal, and the live leg sails on while unknown water beats every bank, then lands.

use super::grid::{Grid, search};
use super::search::{ORIGIN, kinds, opts};
use crate::pathfind::boat::{BoatSource, land_leg, sail_leg};
use crate::pathfind::{Entry, Goal, MoveKind, MovementProfile, SearchOpts};

/// A floating boat's wire height on water whose top block is at y 0.
const FLOAT_Y: f32 = 0.96;
const FAR_EAST: Goal = Goal::Block([200, 1, 0]);

/// Stone to y 0 (feet at 1) over z -10..=10 from x -32, and a river 7 wide (z -3..=3) from x 5 to `end` (inclusive),
/// two deep, in chunks -r..=r.
fn river(r: i32, end: i32) -> Grid {
    let g = Grid::sized(r);
    let edge = 16 * (r + 1) - 1;
    g.fill([-32, -2, -10], [edge, 0, 10], "stone");
    g.fill_state([5, -1, -3], [end, 0, 3], "water", "liquid_depth=0");
    g
}

fn carried() -> SearchOpts {
    SearchOpts { boats: true, boat_source: BoatSource { carried: true, seen: Vec::new() }, ..opts(true) }
}

#[test]
fn a_river_into_unloaded_chunks_ends_the_path_afloat() {
    // Loaded to x 47; the river runs to it.
    let g = river(2, 47);
    let p = search(&g.terrain(), ORIGIN, &FAR_EAST, &carried());
    let last = p.nodes.last().unwrap_or_else(|| panic!("no path"));
    assert!(!p.complete && last.kind == MoveKind::Boat && last.entry == Entry::Afloat && last.pos[0] >= 44, "{:?} ending {last:?}", kinds(&p));
}

#[test]
fn a_stalled_sail_lands_on_the_best_bank_known() {
    let g = river(2, 47);
    let land = land_leg(&g.terrain(), [40.5, FLOAT_Y, 0.5], &FAR_EAST, [0.0; 3], MovementProfile::Human).expect("landing leg");
    assert!(land.route.complete && land.exit.is_some() && land.target[0] >= 40 && land.target[2].abs() == 4, "{land:?}");
}

#[test]
fn a_column_whose_sections_are_still_awaited_is_unknown_water() {
    // Live, the next chunk arrives as a column first and its sections later: read as air, the lake ended there
    // and a side bank was landed on.
    let mut g = river(2, 47);
    g.view.insert_sub_chunk(3, 10, 0, &[8, 0]).expect("one high section");
    let leg = sail_leg(&g.terrain(), [30.5, FLOAT_Y, 0.5], &FAR_EAST, [0.0; 3], MovementProfile::Optimal).expect("partial leg");
    assert!(!leg.route.complete && leg.exit.is_none(), "{leg:?}");
}

#[test]
fn a_bank_nearer_the_goal_than_the_unknown_is_landed_on() {
    let g = river(2, 47);
    let goal = Goal::Block([30, 1, 8]);
    let p = search(&g.terrain(), ORIGIN, &goal, &carried());
    assert!(p.nodes.iter().all(|n| n.entry != Entry::Afloat), "{:?}", kinds(&p));
    let leg = sail_leg(&g.terrain(), [10.5, FLOAT_Y, 0.5], &goal, [0.0; 3], MovementProfile::Optimal).expect("leg");
    assert!(leg.route.complete && leg.exit.is_some(), "{leg:?}");
}

#[test]
fn afloat_the_leg_sails_on_then_lands_once_the_river_ends_in_sight() {
    for profile in [MovementProfile::Optimal, MovementProfile::Human] {
        let g = river(2, 47);
        let on = sail_leg(&g.terrain(), [10.5, FLOAT_Y, 0.5], &FAR_EAST, [0.0; 3], profile).expect("partial leg");
        let end = on.route.points.last().expect("points");
        assert!(!on.route.complete && on.exit.is_none() && end[0] >= 40.0, "{profile:?}: {on:?}");
        // More chunks loaded: the river ends at x 70, under the goal's line.
        let g = river(4, 70);
        let land = sail_leg(&g.terrain(), [end[0], FLOAT_Y, end[1]], &FAR_EAST, [0.0; 3], profile).expect("landing leg");
        assert!(land.route.complete && land.target[0] >= 70, "{profile:?}: {land:?}");
    }
}
