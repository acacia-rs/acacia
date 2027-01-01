//! Building to cut corners: off the axes from one pad to another, and across a pit a walkway goes round.

use super::build_leaps::{building, leaps, placed};
use super::grid::{Grid, search};
use super::search::ORIGIN;
use super::sim::{assert_at, run_with};
use crate::pathfind::{Goal, MovementProfile, Path, SearchOpts};

/// Two pads, the far one's near corner `(dx, dz)` cells from the near one's.
fn pads(dx: i32, dz: i32) -> Grid {
    let g = Grid::new();
    g.fill([-6, 0, -6], [0, 0, 0], "stone").fill([dx, 0, dz], [dx + 5, 0, dz + 5], "stone");
    g
}

fn at(goal: [i32; 3]) -> [f32; 3] {
    [goal[0] as f32 + 0.5, goal[1] as f32, goal[2] as f32 + 0.5]
}

fn most_placed_at_once(p: &Path) -> u32 {
    p.nodes.iter().map(|n| n.work.places()).max().unwrap_or(0)
}

/// Pads past a jump off each other's corners: a block or two, then a leap off the axes.
#[test]
fn leaps_off_the_axes_from_placed_blocks() {
    for profile in [MovementProfile::Optimal, MovementProfile::Human] {
        for (dx, dz, most) in [(4, 4, 2), (5, 4, 3), (6, 3, 3)] {
            let (g, o, goal) = (pads(dx, dz), building(profile, 16), [dx + 1, 1, dz + 1]);
            let p = search(&g.terrain(), ORIGIN, &Goal::Block(goal), &o);
            eprintln!("{profile:?} pads {dx},{dz}: cost {:.1}, {} placed, {} leaps, {:?}", p.cost, placed(&p), leaps(&p), p.macro_stats);
            // The nearest is at the limit of a jump: `Optimal` adjusts its stride and needs no block.
            let blocks = if profile == MovementProfile::Optimal && dx == 4 { 0..=0 } else { 1..=most };
            assert!(p.complete && leaps(&p) == 1 && blocks.contains(&placed(&p)),"{profile:?} pads {dx},{dz}: {:?}", p.nodes);
            assert_at(&run_with(&g, ORIGIN, Goal::Block(goal), 900, &o), at(goal), 0.3);
        }
    }
}

/// With no leaps, a diagonal is bridged corner to corner: two blocks a stop.
#[test]
fn bridges_a_diagonal_two_blocks_a_stop() {
    let (g, goal) = (pads(5, 5), [5, 1, 5]);
    let o = SearchOpts { parkour: false, macros: false, ..building(MovementProfile::Optimal, 16) };
    let p = search(&g.terrain(), ORIGIN, &Goal::Block(goal), &o);
    assert!(p.complete && placed(&p) == 8 && p.nodes.len() == 5 && most_placed_at_once(&p) == 2, "{:?}", p.nodes);
    assert_at(&run_with(&g, ORIGIN, Goal::Block(goal), 900, &o), at(goal), 0.3);
    let one = SearchOpts { kit: super::alter::blocks(7), ..o };
    assert!(!search(&pads(5, 5).terrain(), ORIGIN, &Goal::Block(goal), &one).complete, "eight blocks are needed");
}

/// Two walkways seven cells apart, joined `n` cells along: a long way round is built across, a short one walked.
#[test]
fn builds_across_a_pit_only_where_walking_round_is_longer() {
    for (n, builds) in [(2, false), (24, true)] {
        let g = Grid::new();
        g.fill([-2, 0, -2], [n + 2, 0, 0], "stone").fill([-2, 0, 8], [n + 2, 0, 10], "stone").fill([n, 0, 0], [n + 2, 0, 8], "stone");
        let (o, goal) = (building(MovementProfile::Optimal, 32), [0, 1, 9]);
        let p = search(&g.terrain(), ORIGIN, &Goal::Block(goal), &o);
        eprintln!("walkways joined at {n}: cost {:.1}, {} placed, {} leaps", p.cost, placed(&p), leaps(&p));
        assert!(p.complete && (placed(&p) > 0) == builds, "joined at {n}: {:?}", p.nodes);
        assert_at(&run_with(&g, ORIGIN, Goal::Block(goal), 900, &o), at(goal), 0.3);
    }
}
