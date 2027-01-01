//! Leaps off blocks the path placed: a gap too wide to jump is bridged part of the way and leapt for the rest.

use super::alter::blocks;
use super::grid::{Grid, search};
use super::search::{ORIGIN, opts};
use super::sim::{assert_at, run_with};
use crate::pathfind::{Goal, MoveKind, MovementProfile, Path, SearchOpts, Step};

/// A lane to x = 0 and on from past a gap `gap` cells wide.
fn gapped(gap: i32) -> Grid {
    let g = Grid::new();
    g.fill([-8, 0, -1], [0, 0, 1], "stone").fill([gap + 1, 0, -1], [gap + 6, 0, 1], "stone");
    g
}

pub fn building(profile: MovementProfile, n: u32) -> SearchOpts {
    // A debug build spends the usual time budget's macro share before the widest gap's leap is found.
    let budget = std::time::Duration::from_secs(30);
    SearchOpts { allow_bridge: true, kit: blocks(n), parkour: true, macros: true, profile, budget, ..opts(true) }
}

pub fn placed(p: &Path) -> usize {
    p.nodes.iter().flat_map(|n| n.work.steps().collect::<Vec<_>>()).filter(|s| matches!(s, Step::Place { .. })).count()
}

pub fn leaps(p: &Path) -> usize {
    p.nodes.iter().filter(|n| n.kind == MoveKind::Parkour).count()
}

/// Five cells is past any jump: with blocks, some are bridged and the rest leapt, for fewer blocks than the gap.
#[test]
fn bridges_part_of_a_gap_too_wide_and_leaps_the_rest() {
    for profile in [MovementProfile::Optimal, MovementProfile::Human] {
        for gap in [5, 6, 8] {
            let (g, o) = (gapped(gap), building(profile, 16));
            let p = search(&g.terrain(), ORIGIN, &Goal::Block([gap + 3, 1, 0]), &o);
            eprintln!("{profile:?} gap {gap}: cost {:.1}, {} placed, {} leaps, {:?}", p.cost, placed(&p), leaps(&p), p.macro_stats);
            assert!(p.complete && leaps(&p) == 1 && (1..gap as usize - 1).contains(&placed(&p)), "{profile:?} gap {gap}: {:?}", p.nodes);
            let r = run_with(&g, ORIGIN, Goal::Block([gap + 3, 1, 0]), 900, &o);
            assert_at(&r, [gap as f32 + 3.5, 1.0, 0.5], 0.3);
        }
    }
}

/// With no blocks the gap stays uncrossed, and with one block only where one is enough.
#[test]
fn places_no_more_blocks_than_it_carries() {
    let g = gapped(5);
    assert!(!search(&g.terrain(), ORIGIN, &Goal::Block([8, 1, 0]), &building(MovementProfile::Optimal, 0)).complete);
    let one = search(&g.terrain(), ORIGIN, &Goal::Block([8, 1, 0]), &building(MovementProfile::Optimal, 1));
    assert!(!one.complete || placed(&one) == 1, "{:?}", one.nodes);
}
